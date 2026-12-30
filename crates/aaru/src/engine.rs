//! Capture, fights and Discord presence, off the UI thread.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
#[cfg(any(windows, target_os = "linux"))]
use std::time::{Duration, Instant};

use aaru_core::account::Account;
use aaru_core::account::planner::{Goal, Prices};
use aaru_core::account::roster::Roster;
use aaru_core::account::sessions::Sessions;
use aaru_core::capture::client::{self, Newer};
use aaru_core::capture::decoder::Direction;
use aaru_core::capture::replay::{self, Entry};
use aaru_core::capture::report;
use aaru_core::combat::endgame::{Endgame, Stygian};
use aaru_core::combat::history::{self, Summary};
use aaru_core::combat::marks::Marks;
use aaru_core::combat::{Combat, Count, Fight};
use aaru_core::export::teyvat::Key;
use aaru_core::lang::Lang;
use aaru_core::local::discord::Link;
use aaru_core::map::found::Found;
use aaru_core::map::guide::{Guide, Now};
use aaru_core::map::harvest::Harvest;
use aaru_core::map::passed::Passed;
use aaru_core::map::ticks::Ticks;
use aaru_core::map::tracker::{Shown, Tracker};
use aaru_core::map::trail::Trail;
use aaru_core::map::world::{Gather, World};
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use aaru_core::protocol;
use aaru_core::wishes::History;
use aaru_core::wishes::ledger::Ledger;
use aaru_core::wishes::web_key::Page;
use anyhow::Result;

use crate::accounts::{self, Files, Login, Saved};
use crate::assets;
use crate::ledger;
use crate::listing::Listing;
use crate::presence::Presence;
use crate::settings::{self, Settings};
use crate::teyvat::{self, Sender, Sending};
use crate::tools::{self, Running, Tools};
use crate::wishes::Outcome;

/// The game sends changes in bursts, and each save rewrites a whole file.
#[cfg(any(windows, target_os = "linux"))]
const SAVE_EVERY: Duration = Duration::from_secs(5);
pub const KEPT_HISTORY: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    /// Capture ready, game closed.
    Waiting,
    /// The game is open, but not connected: on its login screen.
    Opened,
    /// The game is logging in, nothing decrypted yet.
    Connecting,
    Playing,
    /// The game had logged in before the capture.
    LoginMissed,
    KeyLost,
    /// Playing, but a part of the game's data is missing until the next login.
    Incomplete,
    Replay,
    Failed(String),
}

#[derive(Default)]
pub struct Unsaved {
    pub roster: bool,
    pub account: bool,
    pub chests: bool,
    pub harvest: bool,
    pub passed: bool,
    /// Finished fights, whole.
    pub fights: Vec<Fight>,
}

pub struct Model {
    pub status: Status,
    pub combat: Combat,
    pub roster: Roster,
    pub account: Account,
    /// Around the player, and the chests they have been near.
    pub world: World,
    /// What they gathered, until it grows back.
    pub harvest: Harvest,
    /// Where the player went, unless `trails` is off.
    pub trail: Trail,
    /// `Settings::trails`.
    pub trails: bool,
    /// When the account was played, unless `keeps_sessions` is off.
    pub sessions: Sessions,
    /// `Settings::sessions`.
    pub keeps_sessions: bool,
    /// What they ticked on the official map, once they pasted it.
    pub ticks: Ticks,
    /// What they marked as found, one point at a time.
    pub found: Found,
    /// Where the game would have sent them the Mora chests left, unless `trails` is off.
    pub passed: Passed,
    /// The farming route that the player follows. Never saved.
    pub guide: Option<Guide>,
    /// What to raise, by priority.
    pub goals: Vec<Goal>,
    /// Of the upcoming characters, once their page is known.
    pub prices: Prices,
    /// Start of the play session, in Unix seconds.
    pub since: Option<i64>,
    /// The account all of this belongs to. `None` before anything is known, or
    /// for data saved when Aaru did not tell accounts apart.
    pub uid: Option<u64>,
    /// Accounts with saved data, latest first.
    pub saved: Vec<Saved>,
    pub login: Login,
    /// Finished fights, oldest to newest, past sessions included, even those the
    /// player deleted: see `kept`.
    pub history: Vec<Summary>,
    pub marks: Marks,
    /// Saved on each change, even when replaying: it does not come from the
    /// capture.
    pub wishes: History,
    pub wish_outcome: Outcome,
    pub ledger: Arc<Ledger>,
    pub ledger_outcome: ledger::Outcome,
    /// `Settings::read_pages`.
    pub read_pages: bool,
    /// When the pages opened in game were last read.
    pub pages_read: Vec<(Page, Instant)>,
    /// False when replaying: nothing is written to disk.
    pub persistent: bool,
    /// Changed since the last save.
    pub unsaved: Unsaved,
    pub place: Option<Shown>,
    /// The game is more recent than what Aaru knows.
    pub newer: Option<Newer>,
    /// Its version was read since it logged in.
    version_read: bool,
    /// The game's largest messages can no longer be read: see [`Decoded::Incomplete`].
    ///
    /// [`Decoded::Incomplete`]: aaru_core::capture::decoder::Decoded::Incomplete
    incomplete: bool,
    pub discord: bool,
    /// The connection to Discord.
    pub link: Link,
    /// What Discord shows.
    pub presence: Presence,
    /// `Settings::count`.
    pub count: Count,
    /// `Settings::listing`.
    pub listing: Listing,
    pub names: Names,
    /// The WebSocket for other tools.
    pub tools: Running,
    /// What goes to Teyvat.me.
    pub teyvat: Sender,
    /// Changes with the characters, the bag and the rest of the account.
    pub account_version: u64,
    /// Changes whenever there is something new to display.
    pub version: u64,
    tracker: Tracker,
    lang: Lang,
}

impl Model {
    pub fn new(settings: &Settings) -> Result<Self> {
        Ok(Self {
            status: Status::Starting,
            combat: Combat::default(),
            roster: Roster::default(),
            account: Account::default(),
            world: World::default(),
            harvest: Harvest::default(),
            trail: Trail::default(),
            trails: settings.trails,
            sessions: Sessions::default(),
            keeps_sessions: settings.sessions,
            ticks: Ticks::default(),
            found: Found::default(),
            passed: Passed::default(),
            guide: None,
            goals: Vec::new(),
            prices: Prices::new(),
            since: None,
            history: Vec::new(),
            marks: Marks::default(),
            wishes: History::default(),
            uid: None,
            saved: Vec::new(),
            login: Login::default(),
            wish_outcome: Outcome::default(),
            ledger: Arc::default(),
            ledger_outcome: ledger::Outcome::default(),
            read_pages: settings.read_pages,
            pages_read: Vec::new(),
            persistent: false,
            unsaved: Unsaved::default(),
            place: None,
            newer: None,
            version_read: false,
            incomplete: false,
            discord: settings.discord,
            link: Link::default(),
            presence: settings.presence.clone(),
            count: settings.count(),
            listing: settings.listing.clone(),
            tools: Running::default(),
            teyvat: Sender::default(),
            account_version: 0,
            names: Names::load(settings.language)?,
            lang: settings.language,
            version: 0,
            tracker: Tracker::new(Zones::project(settings.language)?),
        })
    }

    /// A command sent by the game, until its version is known.
    fn read_version(&mut self, message: &[u8]) {
        if !self.version_read
            && let Some(version) = client::version(message)
        {
            self.version_read = true;
            report::note("Game", format!("{}.{}", version.0, version.1));
            self.set_newer(client::newer(version));
        }
    }

    fn set_newer(&mut self, newer: Option<Newer>) {
        if self.newer != newer {
            self.newer = newer;
            self.touch();
        }
    }

    /// A command from the game, for everything but the location.
    fn command(&mut self, at: i64, dir: Direction, id: u16, message: &[u8]) {
        self.account_command(at, id, message);
        // The team and the place would be those of before.
        if self.incomplete {
            return;
        }
        let before = self.world.player;
        // Where the player goes does not count: only the map shows it, and looks itself.
        if self.world.command(at, dir, id, message) {
            self.unsaved.chests = true;
            self.touch();
        }
        self.lead(at);
        if self.trails && self.world.player != before {
            let session = self.since.unwrap_or_default();
            self.trail.follow(at, session, self.world.player);
            if let Some(player) = self.world.settled() {
                self.unsaved.passed |= self.passed.add(player.scene, player.at);
            }
        }
        if self.combat.command(at, id, message) {
            self.touch();
        }
        self.combat.keep_gear(&self.roster);
    }

    /// A part of the game's data is missing from now on, or no longer.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    fn set_incomplete(&mut self, incomplete: bool) {
        if incomplete && !self.incomplete {
            self.archive(0, true);
            self.combat.reset();
            self.tracker.reset();
            self.world.leave();
            self.trail.cut();
            self.place = None;
        }
        self.incomplete = incomplete;
        self.touch();
    }

    /// The game is sending what happens in it.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    fn set_playing(&mut self) {
        self.set_status(if self.incomplete {
            Status::Incomplete
        } else {
            Status::Playing
        });
    }

    /// Follows the player along their route.
    fn lead(&mut self, now: i64) {
        let picked = self.world.take_picked();
        self.keep_harvest(now, &picked);
        let Some(guide) = &mut self.guide else { return };
        let mut changed = guide.follow(self.world.player);
        for what in picked {
            changed |= guide.picked(now, what);
        }
        let items = guide.items();
        if !items.is_empty() {
            let grown = self.world.gathers();
            let grown = grown.filter(|gather| items.contains(&gather.item));
            let grown = grown.map(|gather| (gather.item, guide.map.place(gather.at)));
            let grown: Vec<_> = grown.collect();
            changed |= guide.look_around(now, &grown, |item| self.harvest.is_announced(item));
            for item in items {
                changed |= guide.count(now, item, self.roster.count_of(item));
            }
        }
        if guide.now() == Now::Finished {
            guide.over.get_or_insert(now);
        } else {
            guide.over = None;
        }
        if changed {
            self.touch();
        }
    }

    /// Even without a route: the next one will leave out what has not grown back.
    fn keep_harvest(&mut self, now: i64, picked: &[Gather]) {
        let appeared = self.world.take_appeared();
        let vanished = self.world.take_vanished();
        let mut changed = false;
        if let Some(scene) = self.world.world() {
            for what in picked {
                changed |= self.harvest.picked(now, scene, *what);
            }
            for what in appeared {
                changed |= self.harvest.appeared(scene, what);
            }
            for what in vanished {
                self.harvest.vanished(now, self.world.player, what);
            }
        }
        if changed {
            self.unsaved.harvest = true;
            self.touch();
        }
    }

    /// Whether the game is telling what happens in it, or a recording is. Otherwise, only
    /// saved data can be shown.
    pub fn linked(&self) -> bool {
        match self.status {
            Status::Playing | Status::Replay => true,
            // It has only gone quiet: the session is not over yet.
            Status::Opened => self.since.is_some(),
            _ => false,
        }
    }

    /// The current fight, until it is over.
    pub fn live_fight(&self) -> Option<&Fight> {
        let fight = self.combat.fights.back()?;
        fight.last_at()?;
        (self.status == Status::Playing && !self.combat.over()).then_some(fight)
    }

    /// Finished fights without the deleted ones, oldest to newest. Nor those against
    /// harmless animals only, unless they are pinned.
    pub fn kept(&self) -> impl DoubleEndedIterator<Item = &Summary> + Clone {
        let fights = self.history.iter();
        fights.filter(|f| {
            !self.marks.is_deleted(f.at) && (!f.only_animals() || self.marks.pinned.contains(&f.at))
        })
    }

    /// Number of attempts at the same place and best DPS.
    pub fn record(&self, at: Endgame) -> Option<(usize, f64)> {
        let here = || self.kept().filter(|f| f.endgame == Some(at));
        let best = here()
            .map(|f| f.tally(self.count).dps())
            .max_by(f64::total_cmp)?;
        Some((here().count(), best))
    }

    /// Against a Stygian boss: the best fight, at the highest difficulty
    /// faced, and the number of attempts.
    pub fn best_against(&self, boss: u64) -> Option<(Stygian, f64, usize)> {
        let fights = self.kept().filter_map(|f| match f.endgame {
            Some(Endgame::Stygian(Some(at))) if at.boss == boss => {
                Some((at, f.tally(self.count).dps()))
            }
            _ => None,
        });
        let tries = fights.clone().count();
        let (at, dps) = fights.max_by(|a, b| {
            let difficulty = a.0.difficulty.cmp(&b.0.difficulty);
            difficulty.then(a.1.total_cmp(&b.1))
        })?;
        Some((at, dps, tries))
    }

    /// Files to rewrite, to be written once the model is unlocked. Nothing until
    /// the account is known.
    pub fn take_unsaved(&mut self) -> Files {
        let Some(uid) = self.uid.filter(|_| self.persistent) else {
            return Files::default();
        };
        let unsaved = std::mem::take(&mut self.unsaved);
        let mut files = Vec::new();
        let mut add = |name, json: serde_json::Result<Vec<u8>>| {
            files.extend(accounts::file(Some(uid), name).zip(json.ok()));
        };
        if unsaved.roster {
            add(accounts::ROSTER, serde_json::to_vec(&self.roster));
        }
        if unsaved.account {
            add(accounts::ACCOUNT, serde_json::to_vec(&self.account));
        }
        if unsaved.chests {
            add(accounts::CHESTS, serde_json::to_vec(&self.world.chests));
            let challenges = serde_json::to_vec(&self.world.challenges);
            add(accounts::CHALLENGES, challenges);
        }
        if unsaved.harvest {
            add(accounts::HARVEST, serde_json::to_vec(&self.harvest));
        }
        if unsaved.passed {
            add(accounts::PASSED, serde_json::to_vec(&self.passed));
        }
        // Added to its file at once: erased, it must not come back.
        if let Some(path) = accounts::file(Some(uid), accounts::TRAIL) {
            let _ = self.trail.save(&path);
        }
        if let Some(path) = accounts::file(Some(uid), accounts::SESSIONS) {
            let _ = self.sessions.save(&path);
        }
        let folder = accounts::file(Some(uid), accounts::FIGHTS);
        Files {
            files,
            fights: folder.map(|folder| (folder, unsaved.fights)),
        }
    }

    /// Finished fights, newest to oldest, starting with the current one.
    pub fn recent(&self) -> impl Iterator<Item = Cow<'_, Summary>> {
        // The current fight is not in the history yet, or not up to date there if
        // it resumed.
        let current = self.combat.fights.back().and_then(Summary::new);
        let current = current.filter(|f| self.history.last().is_none_or(|last| last.at <= f.at));
        let current = current.filter(|f| !self.marks.is_deleted(f.at));
        let at = current.as_ref().map(|f| f.at);
        let past = self.kept().rev().filter(move |f| Some(f.at) != at);
        let past = past.map(Cow::Borrowed);
        current.map(Cow::Owned).into_iter().chain(past)
    }

    /// The same without those that the player's settings hide. A fight going on is never
    /// hidden: its length is not known yet.
    pub fn listed(&self) -> impl Iterator<Item = Cow<'_, Summary>> {
        self.recent().filter(|fight| !self.is_hidden(fight))
    }

    pub fn is_hidden(&self, fight: &Summary) -> bool {
        let seconds = fight.tally(self.count).seconds;
        !self.listing.holds(fight, seconds)
            && !self.marks.pinned.contains(&fight.at)
            && self.live_fight().and_then(Fight::started) != Some(fight.at)
    }

    /// The totals of a fight.
    pub fn summary(&self, at: i64) -> Option<Cow<'_, Summary>> {
        // The current fight may have resumed since it was archived.
        let current = self.combat.fights.back();
        if let Some(fight) = current.filter(|f| f.started() == Some(at)) {
            return Summary::new(fight).map(Cow::Owned);
        }
        let mut past = self.history.iter().rev();
        past.find(|f| f.at == at).map(Cow::Borrowed)
    }

    /// A fight still in memory. The older ones are on disk, see `fight_store`.
    pub fn fight(&self, at: i64) -> Option<&Fight> {
        self.combat.fights.iter().find(|f| f.started() == Some(at))
    }

    /// Stores finished fights; `all`: including the current one.
    pub fn archive(&mut self, now: i64, all: bool) {
        self.combat.settle(now);
        if self.combat.timing() && self.count.timer {
            self.touch();
        }
        let last = self.history.last();
        let archived = last.map_or(i64::MIN, |s| s.at);
        let count = self.combat.fights.len();
        let done: Vec<(Summary, &Fight)> = self
            .combat
            .fights
            .iter()
            .enumerate()
            .filter(|(i, fight)| {
                fight.started().is_some_and(|at| at >= archived)
                    && (all || i + 1 < count || self.combat.over())
            })
            .filter_map(|(_, fight)| Some((Summary::new(fight)?, fight)))
            // Unless it resumed, the last one is already there.
            .filter(|(summary, _)| Some(summary) != last)
            .collect();
        if done.is_empty() {
            return;
        }
        if self.persistent {
            for (_, fight) in &done {
                let waiting = &mut self.unsaved.fights;
                waiting.retain(|f| f.started() != fight.started());
                waiting.push((*fight).clone());
            }
        }
        let done = done.into_iter().map(|(summary, _)| summary).collect();
        self.keep(done);
    }

    /// Adds fights to the history. They are written later if the account is not
    /// known yet, see `attach`.
    pub fn keep(&mut self, fights: Vec<Summary>) {
        if self.persistent
            && self.uid.is_some()
            && let Some(path) = accounts::file(self.uid, accounts::HISTORY)
        {
            for summary in &fights {
                let _ = history::append(&path, summary);
            }
        }
        for fight in fights {
            // It went on after being deleted: it is not the one the player deleted.
            if self.marks.is_deleted(fight.at) {
                self.mark(|marks| {
                    marks.deleted.remove(&fight.at);
                });
            }
            if self.history.last().is_some_and(|last| last.at == fight.at) {
                self.history.pop();
            }
            self.history.push(fight);
        }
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

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn touch(&mut self) {
        self.version += 1;
    }

    fn set_status(&mut self, status: Status) {
        if self.status != status {
            if let Status::Failed(error) = &status {
                report::follow("Went through", "Failed");
                report::note("Error", error);
            } else {
                report::follow("Went through", &format!("{status:?}"));
            }
            self.status = status;
            self.touch();
        }
    }
}

/// The user's own packet numbers, if there are any.
fn load_protocol() -> Result<()> {
    settings::file("protocol.toml").map_or(Ok(()), |path| protocol::load(&path))
}

pub struct Engine {
    model: Arc<Mutex<Model>>,
    stop: Arc<AtomicBool>,
    /// Stops the download of the images.
    stop_images: Mutex<Arc<AtomicBool>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    /// Live capture.
    pub fn live(settings: &Settings) -> Result<Self> {
        let mut model = Model::new(settings)?;
        model.persistent = true;
        accounts::delete_old_fights(settings.keep_fights);
        model.start();
        let model = Arc::new(Mutex::new(model));
        let stop = Arc::new(AtomicBool::new(false));
        serve(&model, &stop, settings);
        let thread = {
            let (model, stop) = (model.clone(), stop.clone());
            thread::spawn(move || {
                if let Err(e) = load_protocol().and_then(|()| run(&model, &stop)) {
                    eprintln!("{e:#}");
                    lock(&model).set_status(Status::Failed(format!("{e:#}")));
                }
            })
        };
        Ok(Self {
            model,
            stop,
            stop_images: Mutex::default(),
            thread: Mutex::new(Some(thread)),
        }
        .with_images(settings))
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
                if dir == Direction::Sent {
                    model.read_version(&data);
                }
                model.tracker.command(dir, command_id, &data);
                model.combat.endgame = model.tracker.endgame();
                model.command(time.timestamp_millis(), dir, command_id, &data);
            }
        })?;
        model.archive(i64::MAX, true);
        model.place = model.tracker.shown();
        let model = Arc::new(Mutex::new(model));
        let stop = Arc::default();
        serve(&model, &stop, settings);
        Ok(Self {
            model,
            stop,
            stop_images: Mutex::default(),
            thread: Mutex::new(None),
        }
        .with_images(settings))
    }

    pub fn shared(&self) -> &Mutex<Model> {
        &self.model
    }

    pub fn model(&self) -> MutexGuard<'_, Model> {
        lock(&self.model)
    }

    fn with_images(self, settings: &Settings) -> Self {
        self.set_images(settings.images);
        self
    }

    /// Starts or stops downloading the images shown.
    pub fn set_images(&self, on: bool) {
        let mut stop = self
            .stop_images
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        stop.store(true, Ordering::Relaxed);
        if on {
            *stop = Arc::default();
            assets::download(&self.model, &stop);
        }
    }

    pub fn set_tools(&self, tools: &Tools) {
        tools::apply(&self.model, tools);
    }

    pub fn set_teyvat(&self, sending: &Sending) {
        teyvat::apply(&self.model, sending);
    }

    pub fn set_teyvat_key(&self, key: Option<Key>) -> Result<()> {
        teyvat::set_key(&self.model, key)
    }

    pub fn send_to_teyvat(&self) {
        teyvat::send_now(&self.model);
    }

    /// Stops the capture and clears the Discord activity.
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.set_images(false);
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

fn serve(model: &Arc<Mutex<Model>>, stop: &Arc<AtomicBool>, settings: &Settings) {
    tools::apply(model, &settings.tools);
    tools::spawn(model.clone(), stop.clone());
    teyvat::apply(model, &settings.teyvat);
    teyvat::spawn(model.clone(), stop.clone());
}

pub fn lock(model: &Mutex<Model>) -> MutexGuard<'_, Model> {
    model.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn run(_: &Arc<Mutex<Model>>, _: &AtomicBool) -> Result<()> {
    anyhow::bail!("capturing only works on Windows and Linux")
}

#[cfg(any(windows, target_os = "linux"))]
#[expect(clippy::too_many_lines, reason = "older than the limit")]
fn run(model: &Arc<Mutex<Model>>, stop: &AtomicBool) -> Result<()> {
    use aaru_core::capture::decoder::Decoded;
    use aaru_core::capture::live::{self, Event};
    use aaru_core::local::discord::{self, Update};
    use aaru_core::map::zones;
    use chrono::Local;

    use crate::presence::Card;
    use crate::text::Text;

    let (updates, discord_thread) = {
        let model = model.clone();
        discord::spawn(move |link| {
            let mut model = lock(&model);
            report::note("Discord", format!("{link:?}"));
            model.link = link;
            model.touch();
        })
    };
    let mut session = None;
    let mut sent = Update::Off;
    let mut saved = Instant::now();
    let shared = model;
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
                    model.tools.packet(&decoded);
                    match decoded {
                        Decoded::Command {
                            dir, id, message, ..
                        } => {
                            // On the login screen, the server still sends.
                            if dir == Direction::Sent || model.status != Status::Opened {
                                model.set_playing();
                            }
                            if dir == Direction::Sent {
                                model.read_version(&message);
                                model.play(at / 1000);
                            }
                            if !model.incomplete {
                                model.tracker.command(dir, id, &message);
                            }
                            model.combat.endgame = model.tracker.endgame();
                            model.command(at, dir, id, &message);
                            ledger::watch(shared, &mut model, dir, id, &message);
                        }
                        Decoded::KeyError(e) => {
                            if client::is_unknown(&e) {
                                model.set_newer(Some(Newer::Unreadable));
                            }
                            model.set_status(Status::KeyLost);
                        }
                        Decoded::LoginMissed => model.set_status(Status::LoginMissed),
                        Decoded::Incomplete(incomplete) => model.set_incomplete(incomplete),
                        Decoded::Connection("handshake_requested") => {
                            model.version_read = false;
                            if model.status != Status::Playing {
                                model.set_status(Status::Connecting);
                            }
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
                model.world.leave();
                model.harvest.leave();
                model.trail.cut();
                model.sessions.cut();
                model.logout();
                model.incomplete = false;
                model.since = None;
                model.place = None;
                model.set_status(Status::Waiting);
            }
            Event::Tick => {}
        }
        model.archive(Local::now().timestamp_millis(), false);

        let wanted = match session {
            _ if !model.discord => Update::Off,
            Some(since) if model.place.is_some() => {
                let card = Card::new(&model, Text::of(model.lang));
                Update::Show(card.status(model.presence.time.then_some(since)))
            }
            _ => Update::Idle,
        };
        if wanted != sent {
            let _ = updates.send(wanted.clone());
            sent = wanted;
        }

        if closed || saved.elapsed() >= SAVE_EVERY {
            saved = Instant::now();
            let files = model.take_unsaved();
            drop(model);
            accounts::write(files);
        }
    });
    let files = {
        let mut model = lock(model);
        model.archive(0, true);
        model.trail.cut();
        model.sessions.cut();
        model.take_unsaved()
    };
    accounts::write(files);
    drop(updates);
    let _ = discord_thread.join();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::Lengths;

    fn fight(at: i64, seconds: f64, enemies: &[u64]) -> Summary {
        Summary {
            at,
            seconds,
            total: 368.0,
            enemies: enemies.iter().map(|id| (*id, 1)).collect(),
            characters: Vec::new(),
            lent: Vec::new(),
            endgame: None,
            shields: None,
            timed: None,
            timed_shields: None,
        }
    }

    #[test]
    fn old_fights_against_birds_are_hidden() {
        const FINCH: u64 = 28030401;
        const SLIME: u64 = 20011001;
        let mut model = Model::new(&Settings::default()).unwrap();
        model.history = vec![
            fight(1, 1.0, &[FINCH]),
            fight(2, 1.0, &[FINCH, SLIME]),
            fight(3, 1.0, &[FINCH]),
            // Enemies that appeared before Aaru started are unknown.
            fight(4, 1.0, &[]),
        ];
        model.marks.pinned.insert(3);
        let kept: Vec<i64> = model.kept().map(|f| f.at).collect();
        assert_eq!(kept, [2, 3, 4]);
        assert_eq!(model.history.len(), 4);
    }

    #[test]
    fn hidden_fights_are_kept_and_pinned_ones_still_listed() {
        let mut model = Model::new(&Settings::default()).unwrap();
        model.history = vec![fight(1, 4.0, &[]), fight(2, 45.0, &[]), fight(3, 4.0, &[])];
        let listed = |model: &Model| model.listed().map(|f| f.at).collect::<Vec<_>>();
        assert_eq!(listed(&model), [3, 2, 1]);
        model.listing.lengths = Lengths::from(30);
        model.marks.pinned.insert(1);
        assert_eq!(listed(&model), [2, 1]);
        assert_eq!(model.kept().count(), 3);
    }

    #[test]
    fn a_part_that_is_missing_forgets_the_place_until_the_next_login() {
        let mut model = Model::new(&Settings::default()).unwrap();
        model.set_playing();
        assert_eq!(model.status, Status::Playing);
        model.combat.on_field = Some(10000002);
        model.set_incomplete(true);
        model.set_playing();
        assert_eq!(model.status, Status::Incomplete);
        assert_eq!(model.combat.on_field, None);
        assert!(!model.linked());
        model.set_incomplete(false);
        model.set_playing();
        assert_eq!(model.status, Status::Playing);
    }

    #[test]
    fn saved_data_is_not_the_game() {
        let mut model = Model::new(&Settings::default()).unwrap();
        assert!(!model.linked());
        // On the title screen, then playing.
        model.set_status(Status::Opened);
        assert!(!model.linked());
        model.since = Some(0);
        model.set_status(Status::Playing);
        assert!(model.linked());
        // A silence may only be a slow loading screen.
        model.set_status(Status::Opened);
        assert!(model.linked());
        model.since = None;
        model.set_status(Status::Waiting);
        assert!(!model.linked());
    }
}
