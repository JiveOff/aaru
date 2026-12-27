//! Capture, fights and Discord presence, off the UI thread.

use std::borrow::Cow;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
#[cfg(windows)]
use std::time::{Duration, Instant};

use aaru_core::account::Account;
use aaru_core::combat::{Combat, FIGHT_GAP_MS, Fight};
use aaru_core::endgame::{Endgame, Stygian};
use aaru_core::history::{self, Summary};
use aaru_core::lang::Lang;
use aaru_core::names::Names;
use aaru_core::protocol;
use aaru_core::replay::{self, Entry};
use aaru_core::roster::Roster;
use aaru_core::tracker::{Shown, Tracker};
use aaru_core::zones::Zones;
use anyhow::Result;
use serde::de::DeserializeOwned;

use crate::presence::Presence;
use crate::settings::{self, Settings};

/// The game sends changes in bursts, and each save rewrites a whole file.
#[cfg(windows)]
const SAVE_EVERY: Duration = Duration::from_secs(5);
const KEPT_HISTORY: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    /// Capture ready, game closed.
    Waiting,
    /// The game is open, but not connected yet.
    Opened,
    /// The game is logging in, nothing decrypted yet.
    Connecting,
    Playing,
    /// The game had logged in before the capture.
    LoginMissed,
    KeyLost,
    Replay,
    Failed(String),
}

#[derive(Default)]
struct Unsaved {
    roster: bool,
    account: bool,
}

pub struct Model {
    pub status: Status,
    pub combat: Combat,
    pub roster: Roster,
    pub account: Account,
    /// Start of the play session, in Unix seconds.
    pub since: Option<i64>,
    /// Finished fights, oldest to newest, past sessions included.
    pub history: Vec<Summary>,
    /// False when replaying: nothing is written to disk.
    persistent: bool,
    /// Changed since the last save.
    unsaved: Unsaved,
    pub place: Option<Shown>,
    pub discord: bool,
    /// What Discord shows.
    pub presence: Presence,
    pub names: Names,
    /// Changes whenever there is something new to display.
    pub version: u64,
    tracker: Tracker,
    lang: Lang,
}

impl Model {
    fn new(settings: &Settings) -> Result<Self> {
        Ok(Self {
            status: Status::Starting,
            combat: Combat::default(),
            roster: Roster::default(),
            account: Account::default(),
            since: None,
            history: Vec::new(),
            persistent: false,
            unsaved: Unsaved::default(),
            place: None,
            discord: settings.discord,
            presence: settings.presence.clone(),
            names: Names::load(settings.language)?,
            lang: settings.language,
            version: 0,
            tracker: Tracker::new(Zones::project(settings.language)?),
        })
    }

    /// Restores characters and fights from previous sessions.
    fn restore(&mut self) {
        self.persistent = true;
        if let Some(path) = settings::file("history.jsonl") {
            self.history = history::load(&path, KEPT_HISTORY);
        }
        self.roster = read("characters.json");
        self.account = read("account.json");
    }

    fn account_command(&mut self, id: u16, message: &[u8]) {
        if self.account.command(id, message) {
            self.touch();
            self.unsaved.account = true;
        }
    }

    /// The current fight, as long as hits keep coming.
    pub fn live_fight(&self, now: i64) -> Option<&Fight> {
        let fight = self.combat.fights.back()?;
        let recent = now - fight.last_at()? <= FIGHT_GAP_MS;
        (self.status == Status::Playing && recent).then_some(fight)
    }

    /// Number of attempts at the same place and best DPS.
    pub fn record(&self, at: Endgame) -> Option<(usize, f64)> {
        let here = || self.history.iter().filter(|f| f.endgame == Some(at));
        let best = here().map(Summary::dps).max_by(f64::total_cmp)?;
        Some((here().count(), best))
    }

    /// Against a Stygian boss: the best fight, at the highest difficulty
    /// faced, and the number of attempts.
    pub fn best_against(&self, boss: u64) -> Option<(Stygian, f64, usize)> {
        let fights = self.history.iter().filter_map(|f| match f.endgame {
            Some(Endgame::Stygian(Some(at))) if at.boss == boss => Some((at, f.dps())),
            _ => None,
        });
        let tries = fights.clone().count();
        let (at, dps) = fights.max_by(|a, b| {
            let difficulty = a.0.difficulty.cmp(&b.0.difficulty);
            difficulty.then(a.1.total_cmp(&b.1))
        })?;
        Some((at, dps, tries))
    }

    fn roster_command(&mut self, at: i64, id: u16, message: &[u8]) {
        if self.roster.command(at, id, message) {
            self.touch();
            self.unsaved.roster = true;
        }
    }

    /// Files to rewrite, to be written once the model is unlocked.
    #[cfg(windows)]
    fn take_unsaved(&mut self) -> Vec<(&'static str, Vec<u8>)> {
        let unsaved = std::mem::take(&mut self.unsaved);
        let files = [
            unsaved
                .roster
                .then(|| ("characters.json", json(&self.roster))),
            unsaved
                .account
                .then(|| ("account.json", json(&self.account))),
        ];
        let files = files.into_iter().flatten();
        files
            .filter_map(|(name, json)| Some((name, json?)))
            .collect()
    }

    /// Finished fights, newest to oldest, starting with the current one.
    pub fn recent(&self) -> impl Iterator<Item = Cow<'_, Summary>> {
        // The current fight is not in the history yet.
        let current = self.combat.fights.back().and_then(Summary::new);
        let current = current.filter(|f| self.history.last().is_none_or(|last| last.at < f.at));
        let past = self.history.iter().rev().map(Cow::Borrowed);
        current.map(Cow::Owned).into_iter().chain(past)
    }

    /// Whether a fight still has its details: only this session's do.
    pub fn has_details(&self, at: i64) -> bool {
        self.combat.fights.iter().any(|f| f.started() == Some(at))
    }

    /// Stores finished fights; `all`: including the current one.
    fn archive(&mut self, now: i64, all: bool) {
        let archived = self.history.last().map_or(i64::MIN, |s| s.at);
        let count = self.combat.fights.len();
        let done: Vec<Summary> = self
            .combat
            .fights
            .iter()
            .enumerate()
            .filter(|(i, fight)| {
                fight.started().is_some_and(|at| at > archived)
                    && (all
                        || i + 1 < count
                        || fight.last_at().is_some_and(|at| now - at > FIGHT_GAP_MS))
            })
            .filter_map(|(_, fight)| Summary::new(fight))
            .collect();
        if done.is_empty() {
            return;
        }
        if self.persistent
            && let Some(path) = settings::file("history.jsonl")
        {
            for summary in &done {
                let _ = history::append(&path, summary);
            }
        }
        self.history.extend(done);
        self.touch();
    }

    pub fn set_language(&mut self, lang: Lang) -> Result<()> {
        self.tracker.set_zones(Zones::project(lang)?);
        self.names = Names::load(lang)?;
        self.lang = lang;
        self.place = self.tracker.shown();
        self.touch();
        Ok(())
    }

    pub fn touch(&mut self) {
        self.version += 1;
    }

    fn set_status(&mut self, status: Status) {
        if self.status != status {
            self.status = status;
            self.touch();
        }
    }
}

fn read<T: DeserializeOwned + Default>(name: &str) -> T {
    settings::file(name)
        .and_then(|path| fs::read(path).ok())
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

/// Losing this copy is harmless: the game sends everything again.
#[cfg(windows)]
fn write(files: Vec<(&str, Vec<u8>)>) {
    for (name, json) in files {
        if let Some(path) = settings::file(name) {
            let _ = path.parent().map(fs::create_dir_all);
            let _ = fs::write(path, json);
        }
    }
}

#[cfg(windows)]
fn json(value: &impl serde::Serialize) -> Option<Vec<u8>> {
    serde_json::to_vec(value).ok()
}

/// The user's own packet numbers, if there are any.
fn load_protocol() -> Result<()> {
    settings::file("protocol.toml").map_or(Ok(()), |path| protocol::load(&path))
}

pub struct Engine {
    model: Arc<Mutex<Model>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    /// Live capture.
    pub fn live(settings: &Settings) -> Result<Self> {
        let mut model = Model::new(settings)?;
        model.restore();
        let model = Arc::new(Mutex::new(model));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (model, stop) = (model.clone(), stop.clone());
            thread::spawn(move || {
                if let Err(e) = load_protocol().and_then(|()| run(&model, &stop)) {
                    lock(&model).set_status(Status::Failed(format!("{e:#}")));
                }
            })
        };
        Ok(Self {
            model,
            stop,
            thread: Mutex::new(Some(thread)),
        })
    }

    /// Shows a recorded capture, without Discord.
    pub fn replay(path: &str, settings: &Settings) -> Result<Self> {
        load_protocol()?;
        let mut model = Model::new(settings)?;
        model.discord = false;
        model.status = Status::Replay;
        replay::read(path, |entry| {
            if let Entry::Command {
                time,
                dir,
                command_id,
                data,
            } = entry
            {
                model.tracker.command(dir, command_id, &data);
                model.combat.endgame = model.tracker.endgame();
                model
                    .combat
                    .command(time.timestamp_millis(), command_id, &data);
                model.roster_command(time.timestamp_millis(), command_id, &data);
                model.account_command(command_id, &data);
            }
        })?;
        model.archive(i64::MAX, true);
        model.place = model.tracker.shown();
        Ok(Self {
            model: Arc::new(Mutex::new(model)),
            stop: Arc::default(),
            thread: Mutex::new(None),
        })
    }

    pub fn model(&self) -> MutexGuard<'_, Model> {
        lock(&self.model)
    }

    /// Stops the capture and clears the Discord activity.
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

fn lock(model: &Mutex<Model>) -> MutexGuard<'_, Model> {
    model.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(not(windows))]
fn run(_: &Mutex<Model>, _: &AtomicBool) -> Result<()> {
    anyhow::bail!("capturing only works on Windows")
}

#[cfg(windows)]
fn run(model: &Mutex<Model>, stop: &AtomicBool) -> Result<()> {
    use aaru_core::decoder::Decoded;
    use aaru_core::discord;
    use aaru_core::live::{self, Event};
    use aaru_core::zones;
    use chrono::Local;

    use crate::presence::Card;
    use crate::text::Text;

    let (updates, discord_thread) = discord::spawn();
    let mut session = None;
    let mut sent: discord::Update = None;
    let mut saved = Instant::now();
    let result = live::run(stop, |event| {
        let closed = matches!(event, Event::Closed);
        let mut model = lock(model);
        match event {
            Event::Ready => model.set_status(Status::Waiting),
            Event::Opened => model.set_status(Status::Opened),
            Event::Packet { since, decoded } => {
                session = Some(since);
                model.since = session;
                let at = Local::now().timestamp_millis();
                for decoded in decoded {
                    match decoded {
                        Decoded::Command {
                            dir, id, message, ..
                        } => {
                            model.set_status(Status::Playing);
                            model.tracker.command(dir, id, &message);
                            model.combat.endgame = model.tracker.endgame();
                            model.roster_command(at, id, &message);
                            model.account_command(id, &message);
                            if model.combat.command(at, id, &message) {
                                model.touch();
                            }
                        }
                        Decoded::KeyError(_) => model.set_status(Status::KeyLost),
                        Decoded::LoginMissed => model.set_status(Status::LoginMissed),
                        Decoded::Connection("handshake_requested")
                            if model.status != Status::Playing =>
                        {
                            model.set_status(Status::Connecting);
                        }
                        Decoded::Connection(_) => {}
                    }
                }
                let place = model.tracker.shown();
                if place != model.place {
                    model.place = place;
                    model.touch();
                }
                for what in model.tracker.take_unknown() {
                    if let Some(path) = settings::file("unknown.log") {
                        let _ = zones::log_unknown(&path, &what);
                    }
                }
            }
            Event::Closed => {
                session = None;
                model.archive(0, true);
                model.combat.reset();
                model.tracker.reset();
                model.account.disconnect();
                model.since = None;
                model.place = None;
                model.set_status(Status::Waiting);
            }
            Event::Tick => {}
        }
        model.archive(Local::now().timestamp_millis(), false);

        let wanted = (model.discord && model.place.is_some())
            .then_some(session)
            .flatten()
            .map(|since| {
                let card = Card::new(&model, Text::of(model.lang));
                card.status(model.presence.time.then_some(since))
            });
        if wanted != sent {
            let _ = updates.send(wanted.clone());
            sent = wanted;
        }

        if closed || saved.elapsed() >= SAVE_EVERY {
            saved = Instant::now();
            let files = model.take_unsaved();
            drop(model);
            write(files);
        }
    });
    let files = {
        let mut model = lock(model);
        model.archive(0, true);
        model.take_unsaved()
    };
    write(files);
    drop(updates);
    let _ = discord_thread.join();
    result
}
