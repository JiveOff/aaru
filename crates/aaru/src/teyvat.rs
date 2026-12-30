//! Sends the account to Teyvat.me while the game is connected, if the player turned it on: once
//! per login, then what changes if they want that too. What goes and when is in
//! `aaru_core::export::leyline` and `aaru_core::export::teyvat`.

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use aaru_core::export::leyline::{Part, Shared};
use aaru_core::export::teyvat::{Answer, Destination, Key, Message, Refusal, Site, Sync};
use aaru_core::map::teyvat_map;
use aaru_core::map::teyvat_map::{Failure, Token};
use aaru_core::map::ticks::Pasted;
use aaru_core::online::secret;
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
    match local {
        Some(port) => Site::local(key, port),
        None => Site::new(key),
    }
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
