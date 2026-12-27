//! Capture, fights and Discord presence, off the UI thread.

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use aaru_core::account::Account;
use aaru_core::combat::{Combat, Fight};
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
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::presence::Presence;
use crate::settings::{self, Settings};

/// After this long without a hit, a fight is over.
const FIGHT_OVER_MS: i64 = 10_000;
const KEPT_HISTORY: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    /// Capture ready, game closed.
    Waiting,
    /// Packets are arriving, nothing decrypted yet.
    Connecting,
    Playing,
    KeyLost,
    Replay,
    Failed(String),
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
            if self.persistent {
                write("account.json", &self.account);
            }
        }
    }

    /// The current fight, as long as hits keep coming.
    pub fn live_fight(&self, now: i64) -> Option<&Fight> {
        let fight = self.combat.fights.back()?;
        let recent = now - fight.last_at()? <= FIGHT_OVER_MS;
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
        if !self.roster.command(at, id, message) {
            return;
        }
        self.touch();
        if self.persistent {
            write("characters.json", &self.roster);
        }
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
                        || fight.last_at().is_some_and(|at| now - at > FIGHT_OVER_MS))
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
fn write(name: &str, value: &impl Serialize) {
    if let Some(path) = settings::file(name)
        && let Ok(json) = serde_json::to_vec(value)
    {
        let _ = path.parent().map(fs::create_dir_all);
        let _ = fs::write(path, json);
    }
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
    let result = live::run(stop, |event| {
        let mut model = lock(model);
        match event {
            Event::Ready => model.set_status(Status::Waiting),
            Event::Packet { since, decoded } => {
                session = Some(since);
                model.since = session;
                if model.status == Status::Waiting {
                    model.set_status(Status::Connecting);
                }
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
    });
    lock(model).archive(0, true);
    drop(updates);
    let _ = discord_thread.join();
    result
}
