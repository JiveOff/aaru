//! Sends the account to Teyvat.me while the game is connected, if the player turned it on: once
//! per login, then what changes if they want that too. What goes and when is in
//! `aaru_core::leyline` and `aaru_core::teyvat`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use aaru_core::leyline::{Part, Shared};
use aaru_core::secret;
use aaru_core::teyvat::{Answer, Destination, Key, Message, Refusal, Site, Sync};
use aaru_core::teyvat_map::{self, Failure, Token};
use aaru_core::ticks::Pasted;
use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::engine::{Model, Status, lock};
use crate::settings;
use crate::view::ENGLISH_NAMES;

const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The game sends an account in many messages: it goes once they stop, in milliseconds.
const QUIET: i64 = 5_000;
/// Someone who gathers all the time never leaves it quiet.
const LONGEST_QUIET: i64 = 30_000;
/// How the system calls the key, see `secret`.
const KEY: &str = "teyvat.me";

/// What the player chose. Not the key: people share their settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sending {
    pub on: bool,
    /// Also what changes, as it does.
    pub live: bool,
    /// Those that go. A part added by a later version stays off until it is chosen.
    pub parts: Vec<Part>,
}

impl Default for Sending {
    fn default() -> Self {
        let mut parts = Part::ALL.to_vec();
        // The only one with words written by the player.
        parts.retain(|part| *part != Part::Profile);
        Self {
            on: false,
            live: false,
            parts,
        }
    }
}

#[derive(Debug, Default)]
pub enum State {
    #[default]
    Nothing,
    /// The site knows the key.
    Accepted,
    Sending,
    Sent(DateTime<Local>),
    /// The site does not know the key, or no longer.
    KeyRefused,
    /// Aaru tries again by itself.
    Later(String),
    Tomorrow,
    /// The key is for another account than the one being played.
    OtherAccount,
    Failed(String),
}

#[derive(Default)]
pub struct Sender {
    chosen: Sending,
    key: Option<Key>,
    /// Changes with what is sent or where: the site then gets everything again.
    generation: u64,
    /// Port of a site on this computer in place of the real one, in debug builds. It also
    /// takes a recording.
    local: Option<u16>,
    /// The player wants it to go now.
    asked: bool,
    pub state: State,
    /// Where it last went.
    pub destination: Option<Destination>,
}

impl Sender {
    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    fn restart(&mut self) {
        self.generation += 1;
        self.asked = false;
        self.state = State::Nothing;
    }
}

/// `local`: see `Sender::local`.
fn site(key: Key, local: Option<u16>) -> Site {
    #[cfg(debug_assertions)]
    if let Some(port) = local {
        return Site::local(key, port);
    }
    #[cfg(not(debug_assertions))]
    let _ = local;
    Site::new(key)
}

/// Whether there is an account to send: the one being played, never a saved one nor a
/// recording.
pub fn is_ready(model: &Model) -> bool {
    let real = model.persistent && model.status != Status::Replay;
    model.teyvat.chosen.on
        && model.teyvat.key.is_some()
        && (real || model.teyvat.local.is_some())
        && model.linked()
        && model.account.connected()
        && model.uid.is_some()
        && !model.roster.characters.is_empty()
}

pub fn apply(model: &Mutex<Model>, sending: &Sending) {
    let mut model = lock(model);
    let sender = &mut model.teyvat;
    let before = std::mem::replace(&mut sender.chosen, sending.clone());
    if (before.on, before.parts) != (sending.on, sending.parts.clone()) {
        sender.restart();
    }
    model.touch();
}

/// Keeps the key, or forgets it, then asks the site whether it knows it.
pub fn set_key(model: &Arc<Mutex<Model>>, key: Option<Key>) -> Result<()> {
    let folder = settings::file("").context("user folder not found")?;
    match &key {
        Some(key) => secret::write(KEY, &folder, key.reveal())?,
        None => secret::delete(KEY, &folder)?,
    }
    let (generation, local) = {
        let mut model = lock(model);
        let sender = &mut model.teyvat;
        sender.key.clone_from(&key);
        sender.destination = None;
        sender.restart();
        let started = (sender.generation, sender.local);
        model.touch();
        started
    };
    if let Some(key) = key {
        let model = model.clone();
        thread::spawn(move || {
            let state = match site(key, local).owner() {
                Ok(_) => State::Accepted,
                Err(Refusal::Key) => State::KeyRefused,
                // The account itself will tell.
                Err(_) => return,
            };
            let mut model = lock(&model);
            let sender = &mut model.teyvat;
            if sender.generation == generation && matches!(sender.state, State::Nothing) {
                sender.state = state;
                model.touch();
            }
        });
    }
    Ok(())
}

/// With the rest of the player's data, when Aaru is removed.
pub fn forget_key(folder: &Path) -> Result<()> {
    secret::delete(KEY, folder)
}

pub fn send_now(model: &Mutex<Model>) {
    lock(model).teyvat.asked = true;
}

/// The points marked on the site's map, to be added to those of this account. `named`: also
/// asks the official map which ones are chests and oculi.
pub fn ask_marks(token: &Token, uid: u64, named: bool) -> Result<Pasted, Failure> {
    #[cfg(debug_assertions)]
    let asked = match std::env::var("AARU_TEYVAT_PORT").map(|port| port.parse()) {
        Ok(Ok(port)) => teyvat_map::ask_locally(port, token, uid),
        _ => teyvat_map::ask(token, uid),
    };
    #[cfg(not(debug_assertions))]
    let asked = teyvat_map::ask(token, uid);
    let mut points = asked?;
    if named {
        let maps: Vec<_> = points.maps().collect();
        for map in maps {
            // Without it, they count among the other points.
            if let Ok(labels) = map.ask_labels() {
                points.name(map, &labels);
            }
        }
    }
    Ok(points)
}

/// Sends what there is to send, until `stop` becomes true.
pub fn spawn(model: Arc<Mutex<Model>>, stop: Arc<AtomicBool>) {
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("AARU_TEYVAT_PORT") {
        lock(&model).teyvat.local = port.parse().ok();
    }
    thread::spawn(move || {
        let key = settings::file("").and_then(|folder| secret::read(KEY, &folder));
        if let Some(key) = key.as_deref().and_then(Key::new) {
            let mut model = lock(&model);
            model.teyvat.key.get_or_insert(key);
            model.touch();
        }
        let mut watch = Watch::default();
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(LOOK_EVERY);
            watch.look(&model);
        }
    });
}

/// Which login of which account, and how it is sent.
type Login = (u64, Option<i64>, Option<u64>);

#[derive(Default)]
struct Watch {
    login: Option<(Login, Sync)>,
    /// The key was found to be right for this account.
    checked: bool,
    /// `Model::account_version` when last looked at.
    seen: u64,
    /// The same, when the site had it all.
    compared: Option<u64>,
    /// When the account first changed since the last message, and last did.
    changed: Option<(i64, i64)>,
}

impl Watch {
    fn look(&mut self, shared: &Mutex<Model>) {
        let now = Local::now().timestamp_millis();
        let mut model = lock(shared);
        let asked = std::mem::take(&mut model.teyvat.asked);
        if !is_ready(&model) {
            // Cut in the middle of an attempt: nothing is on its way any more.
            if self.login.take().is_some()
                && matches!(model.teyvat.state, State::Sending | State::Later(_))
            {
                model.teyvat.state = State::Nothing;
                model.touch();
            }
            return;
        }
        let login = (model.teyvat.generation, model.since, model.uid);
        if self.login.as_ref().is_none_or(|(known, _)| *known != login) {
            let Ok(sync) = Sync::new() else { return };
            *self = Self {
                login: Some((login, sync)),
                checked: false,
                seen: model.account_version,
                changed: Some((now, now)),
                compared: None,
            };
        }
        let Some((_, sync)) = &mut self.login else {
            return;
        };
        if asked {
            sync.ask();
            self.checked = false;
        }
        if self.seen != model.account_version {
            self.seen = model.account_version;
            let first = self.changed.map_or(now, |(first, _)| first);
            self.changed = Some((first, now));
        }
        let live = model.teyvat.chosen.live;
        let up_to_date = self.compared == Some(self.seen) && !sync.insists();
        if !sync.is_due(now, live) || up_to_date || !(asked || settled(self.changed, now)) {
            return;
        }
        let (Some(uid), Some(key)) = (model.uid, model.teyvat.key.clone()) else {
            return;
        };
        let (roster, account) = (model.roster.clone(), model.account.clone());
        let (parts, local) = (model.teyvat.chosen.parts.clone(), model.teyvat.local);
        drop(model);

        let whole = Shared::new(uid, &roster, &account, &ENGLISH_NAMES, &parts);
        self.changed = None;
        let Some(message) = sync.next(now, live, &whole) else {
            self.compared = Some(self.seen);
            return;
        };
        {
            // Turned off while it was being prepared: nothing must go.
            let mut model = lock(shared);
            if !is_ready(&model) || model.teyvat.generation != login.0 {
                return;
            }
            // The changes are too frequent to tell each time.
            if matches!(message, Message::File(_)) {
                model.teyvat.state = State::Sending;
                model.touch();
            }
        }
        let site = site(key, local);
        let owner = (!self.checked).then(|| site.owner()).transpose();
        let answer = match owner {
            Ok(Some(owner)) if owner.is_another(uid) => {
                sync.stop();
                let mut model = lock(shared);
                if model.teyvat.generation == login.0 {
                    model.teyvat.state = State::OtherAccount;
                    model.touch();
                }
                return;
            }
            Ok(_) => {
                self.checked = true;
                site.send(&message)
            }
            Err(refusal) => Err(refusal),
        };
        sync.answered(Local::now().timestamp_millis(), &answer);
        let mut model = lock(shared);
        if model.teyvat.generation == login.0 {
            model.teyvat.tell(answer);
            model.touch();
        }
    }
}

/// Whether the account has stopped changing, or changes for too long to wait.
fn settled(changed: Option<(i64, i64)>, now: i64) -> bool {
    changed.is_none_or(|(first, last)| now - last >= QUIET || now - first >= LONGEST_QUIET)
}

impl Sender {
    fn tell(&mut self, answer: Result<Answer, Refusal>) {
        self.state = match answer {
            Ok(answer) => {
                if let Answer::Stored(stored) = answer {
                    self.destination = stored.account.or(self.destination.take());
                }
                State::Sent(Local::now())
            }
            Err(Refusal::Key) => State::KeyRefused,
            // The whole file goes next.
            Err(Refusal::Resync) => State::Sending,
            Err(Refusal::Later(why)) => State::Later(why),
            Err(Refusal::Tomorrow) => State::Tomorrow,
            Err(Refusal::Never(why)) => State::Failed(why),
        };
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    use serde_json::json;

    use super::*;
    use crate::settings::Settings;

    const UID: u64 = 700_000_001;

    /// Playing with a made-up character, and a key for a site that is on this computer.
    fn playing(port: u16) -> Model {
        let mut model = Model::new(&Settings::default()).unwrap();
        model.status = Status::Playing;
        model.since = Some(1);
        model.roster = serde_json::from_value(json!({
            "characters": [{
                "avatar": 10_000_087, "guid": UID << 32 | 1, "level": 80, "experience": 0,
                "ascension": 6, "constellations": 0, "friendship": 1, "depot": 8701,
                "talents": [1, 1, 1], "base_talents": [1, 1, 1], "stats": {}, "equipped": [],
            }],
            "items": {}, "stacks": {}, "wallet": {},
        }))
        .unwrap();
        model.account.recognize(UID);
        model.uid = Some(UID);
        model.teyvat.chosen.on = true;
        model.teyvat.key = Key::new("gdt_uk_not-a-real-one");
        model.teyvat.local = Some(port);
        model
    }

    /// Answers each request in turn, and gives their first lines.
    fn answers(listener: TcpListener, answers: &[&str]) -> thread::JoinHandle<Vec<String>> {
        let answers: Vec<String> = answers.iter().map(|&answer| answer.to_owned()).collect();
        thread::spawn(move || {
            let answered = answers.into_iter().map(|answer| {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut size = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(length) = line.to_lowercase().strip_prefix("content-length:") {
                        size = length.trim().parse().unwrap();
                    }
                }
                reader.read_exact(&mut vec![0; size]).unwrap();
                let length = answer.len();
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}"
                )
                .unwrap();
                first.trim().to_owned()
            });
            answered.collect()
        })
    }

    /// Looks as if the account had been quiet for long enough.
    fn look(watch: &mut Watch, model: &Mutex<Model>) {
        watch.look(model);
        if let Some(changed) = &mut watch.changed {
            *changed = (0, 0);
            watch.look(model);
        }
    }

    #[test]
    fn goes_once_per_login() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let model = Mutex::new(playing(listener.local_addr().unwrap().port()));
        let stored = r#"{"account":{"id":12,"name":"Lumine"},"live":{"base":"b"}}"#;
        let site = answers(listener, &[r#"{"uid":null,"scope":"user"}"#, stored]);
        let mut watch = Watch::default();
        look(&mut watch, &model);
        let sent = |model: &Mutex<Model>| {
            let sender = &lock(model).teyvat;
            let name = sender.destination.as_ref().and_then(|to| to.name.clone());
            (matches!(sender.state, State::Sent(_)), name)
        };
        assert_eq!(sent(&model), (true, Some("Lumine".into())));
        // Without the live sync, changes stay here: no one answers any more.
        lock(&model).account_version += 1;
        look(&mut watch, &model);
        assert!(sent(&model).0);
        let asked = site.join().unwrap();
        assert!(asked[0].starts_with("GET /api/genshin-accounts-public/verify-key "));
        assert!(asked[1].starts_with("POST /api/genshin-accounts-public/import-by-key "));
    }

    #[test]
    fn an_account_never_takes_the_place_of_another() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let model = Mutex::new(playing(listener.local_addr().unwrap().port()));
        let site = answers(listener, &[r#"{"uid":"700000002","scope":"account"}"#]);
        let mut watch = Watch::default();
        look(&mut watch, &model);
        // Only the question was asked, and it is not asked again.
        assert_eq!(site.join().unwrap().len(), 1);
        look(&mut watch, &model);
        assert!(matches!(lock(&model).teyvat.state, State::OtherAccount));
    }

    #[test]
    fn stops_with_the_switch() {
        // No one listens there: a request would leave a failure.
        let model = Mutex::new(playing(1));
        let mut watch = Watch::default();
        watch.look(&model);
        apply(&model, &Sending::default());
        look(&mut watch, &model);
        assert!(matches!(lock(&model).teyvat.state, State::Nothing));
    }

    #[test]
    fn nothing_goes_unless_asked_for() {
        let sending = Settings::default().teyvat;
        assert!(!sending.on && !sending.live);
        assert!(!sending.parts.contains(&Part::Profile));
        // Settings from before it existed.
        let old: Settings = toml::from_str("discord = true").unwrap();
        assert_eq!(old.teyvat, sending);
        let kept = toml::to_string(&Settings::default()).unwrap();
        assert_eq!(toml::from_str::<Settings>(&kept).unwrap().teyvat, sending);
    }

    #[test]
    fn a_saved_account_is_never_sent() {
        let mut model = Model::new(&Settings::default()).unwrap();
        model.persistent = true;
        model.uid = Some(700_000_001);
        model.teyvat.chosen.on = true;
        model.teyvat.key = Key::new("gdt_uk_not-a-real-one");
        assert!(!is_ready(&model));
        // The game is there, but has not said who plays yet.
        model.status = Status::Playing;
        assert!(!is_ready(&model));
    }

    #[test]
    fn waits_for_the_whole_account() {
        assert!(!settled(Some((0, 0)), QUIET - 1));
        assert!(settled(Some((0, 0)), QUIET));
        assert!(!settled(Some((0, 20_000)), 21_000));
        assert!(settled(Some((0, 29_999)), LONGEST_QUIET));
    }

    #[test]
    fn a_new_key_starts_over() {
        let mut sender = Sender {
            state: State::Later("503".into()),
            asked: true,
            ..Sender::default()
        };
        sender.restart();
        assert_eq!((sender.generation, sender.asked), (1, false));
        assert!(matches!(sender.state, State::Nothing));
    }
}
