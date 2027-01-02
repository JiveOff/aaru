//! What Aaru knows at a given time.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;
#[cfg(any(windows, target_os = "linux"))]
use std::time::Instant;

use aaru_core::account::Account;
use aaru_core::account::planner::{Goal, Prices};
use aaru_core::account::roster::Roster;
use aaru_core::account::sessions::Sessions;
use aaru_core::capture::client::Newer;
use aaru_core::capture::decoder::Direction;
use aaru_core::capture::{client, report};
use aaru_core::combat::endgame::{Endgame, Stygian};
use aaru_core::combat::history::Summary;
use aaru_core::combat::marks::Marks;
use aaru_core::combat::{Combat, Count, Fight, history};
use aaru_core::lang::Lang;
use aaru_core::local::discord::Link;
use aaru_core::map::camps::Camps;
use aaru_core::map::found::Found;
use aaru_core::map::guide::{Guide, Now, Source};
use aaru_core::map::harvest::Harvest;
use aaru_core::map::passed::Passed;
use aaru_core::map::ticks::Ticks;
use aaru_core::map::tracker::{Shown, Tracker};
use aaru_core::map::trail::Trail;
use aaru_core::map::unfinished::Shelf;
use aaru_core::map::wanderer::Wanderer;
use aaru_core::map::world::{Enemy, Gather, World};
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use aaru_core::wishes::gifts::Gifts;
use aaru_core::wishes::ledger::Ledger;
use aaru_core::wishes::web_key::Page;
use aaru_core::wishes::{self, History};
use anyhow::Result;

use crate::accounts::{Files, Login, Saved};
use crate::listing::Listing;
use crate::presence::Presence;
use crate::settings::Settings;
use crate::stages::Stages;
use crate::teyvat::Sender;
use crate::tools::Running;
use crate::wishes::Outcome;
use crate::{accounts, ledger};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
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
    pub camps: bool,
    pub wanderer: bool,
    pub unfinished: bool,
    pub passed: bool,
    pub fights: Vec<Fight>,
}

pub struct Model {
    pub status: Status,
    pub combat: Combat,
    pub roster: Roster,
    pub account: Account,
    pub world: World,
    /// What they gathered, until it grows back.
    pub harvest: Harvest,
    /// The enemies they beat, until they come back.
    pub camps: Camps,
    /// The Unusual Hilichurl.
    pub wanderer: Wanderer,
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
    pub found: Found,
    /// Where the game would have sent them the Mora chests left, unless `trails` is off.
    pub passed: Passed,
    pub guide: Option<Guide>,
    /// The routes that they left before the end.
    pub unfinished: Shelf,
    pub goals: Vec<Goal>,
    /// Of the upcoming characters, once their page is known.
    pub prices: Prices,
    /// Start of the play session, in Unix seconds.
    pub since: Option<i64>,
    /// The account all of this belongs to. `None` before anything is known, or
    /// for data saved when Aaru did not tell accounts apart.
    pub uid: Option<u64>,
    pub saved: Vec<Saved>,
    pub login: Login,
    /// Finished fights, oldest to newest, past sessions included, even those the
    /// player deleted: see `kept`.
    pub history: Vec<Summary>,
    pub marks: Marks,
    /// Those of past sessions that still had their details when the account was loaded.
    pub detailed: BTreeSet<i64>,
    /// Saved on each change, even when replaying: it does not come from the
    /// capture.
    pub wishes: History,
    /// What they said of the characters that no wish gave.
    pub gifts: Gifts,
    pub wish_outcome: Outcome,
    pub ledger: Arc<Ledger>,
    pub ledger_outcome: ledger::Outcome,
    /// `Settings::read_pages`.
    pub read_pages: bool,
    /// `Settings::stage_names`.
    pub stage_names: bool,
    pub stages: Stages,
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
    pub(super) version_read: bool,
    /// The game's largest messages can no longer be read: see [`Decoded::Incomplete`].
    ///
    /// [`Decoded::Incomplete`]: aaru_core::capture::decoder::Decoded::Incomplete
    pub(super) incomplete: bool,
    pub discord: bool,
    pub link: Link,
    pub presence: Presence,
    /// `Settings::count`.
    pub count: Count,
    /// `Settings::listing`.
    pub listing: Listing,
    pub names: Names,
    pub tools: Running,
    pub teyvat: Sender,
    /// Changes with the characters, the bag and the rest of the account.
    pub account_version: u64,
    /// Changes whenever there is something new to display.
    pub version: u64,
    pub(crate) tracker: Tracker,
    pub(crate) lang: Lang,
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
            camps: Camps::default(),
            wanderer: Wanderer::default(),
            trail: Trail::default(),
            trails: settings.trails,
            sessions: Sessions::default(),
            keeps_sessions: settings.sessions,
            ticks: Ticks::default(),
            found: Found::default(),
            passed: Passed::default(),
            guide: None,
            unfinished: Shelf::default(),
            goals: Vec::new(),
            prices: Prices::new(),
            since: None,
            history: Vec::new(),
            marks: Marks::default(),
            detailed: BTreeSet::new(),
            wishes: History::default(),
            gifts: Gifts::default(),
            uid: None,
            saved: Vec::new(),
            login: Login::default(),
            wish_outcome: Outcome::default(),
            ledger: Arc::default(),
            ledger_outcome: ledger::Outcome::default(),
            read_pages: settings.read_pages,
            stage_names: settings.stage_names,
            stages: Stages::default(),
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
    pub(super) fn read_version(&mut self, message: &[u8]) {
        if !self.version_read
            && let Some(version) = client::version(message)
        {
            self.version_read = true;
            report::note("Game", format!("{}.{}", version.0, version.1));
            self.set_newer(client::newer(version));
        }
    }

    pub(super) fn set_newer(&mut self, newer: Option<Newer>) {
        if self.newer != newer {
            self.newer = newer;
            self.touch();
        }
    }

    /// The game was closed.
    #[cfg(any(windows, target_os = "linux"))]
    pub(super) fn leave_game(&mut self) {
        self.archive(0, true);
        self.combat.reset();
        self.tracker.reset();
        self.world.leave();
        self.harvest.leave();
        self.trail.cut();
        self.sessions.cut();
        self.logout();
        self.incomplete = false;
        self.since = None;
        self.place = None;
    }

    /// A command from the game, for everything but the location.
    pub(super) fn command(&mut self, at: i64, dir: Direction, id: u16, message: &[u8]) {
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
                let floor = self.world.floor.unwrap_or_default();
                self.unsaved.passed |= self.passed.add(player.scene, floor, player.at);
                if floor == 0 && self.wanderer.pass(at, player, self.world.enemies()) {
                    self.unsaved.wanderer = true;
                    self.touch();
                }
            }
        }
        if self.combat.command(at, id, message) {
            self.touch();
        }
        self.combat.keep_gear(&self.roster);
    }

    /// A part of the game's data is missing from now on, or no longer.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    pub(super) fn set_incomplete(&mut self, incomplete: bool) {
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
    pub(super) fn set_playing(&mut self) {
        self.set_status(if self.incomplete {
            Status::Incomplete
        } else {
            Status::Playing
        });
    }

    fn lead(&mut self, now: i64) {
        let picked = self.world.take_picked();
        self.keep_harvest(now, &picked);
        let beaten = self.world.take_beaten();
        self.keep_camps(now, &beaten);
        // Others pick and fight too.
        if self.world.shared() {
            return;
        }
        let Some(guide) = &mut self.guide else { return };
        let mut changed = guide.follow(self.world.player);
        for what in picked {
            changed |= guide.picked(now, what);
        }
        let alive: Vec<_> = self.world.enemies().copied().collect();
        changed |= guide.fight(now, &beaten, &alive);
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
            self.keep_route();
            self.touch();
        }
    }

    /// Keeps how far the player is along the route, or nothing once it is over.
    pub fn keep_route(&mut self) {
        let Some(guide) = &self.guide else { return };
        self.unsaved.unfinished |= match guide.unfinished() {
            Some(route) => {
                self.unfinished.keep(route);
                true
            }
            None if guide.now() == Now::Finished => {
                self.unfinished.forget(&guide.source, guide.map.scene)
            }
            None => false,
        };
    }

    pub fn forget_route(&mut self, source: &Source, scene: u64) {
        self.unsaved.unfinished |= self.unfinished.forget(source, scene);
        self.touch();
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

    fn keep_camps(&mut self, now: i64, beaten: &[Enemy]) {
        let risen = self.world.take_risen();
        let Some(scene) = self.world.world() else {
            return;
        };
        let (mut changed, mut moved) = (false, false);
        for enemy in &risen {
            changed |= self.camps.appeared(scene, enemy);
            moved |= self.wanderer.appeared(now, scene, enemy);
        }
        let clock = self.clock(now);
        for enemy in beaten {
            let around = self.world.enemies();
            changed |= self.camps.beat(clock, scene, *enemy, around);
            moved |= self.wanderer.beat(now, scene, enemy);
        }
        self.unsaved.camps |= changed;
        self.unsaved.wanderer |= moved;
        if changed || moved {
            self.touch();
        }
    }

    /// With the hours from UTC of the account's server.
    pub fn clock(&self, now: i64) -> (i64, i32) {
        (now, wishes::timezone(self.uid.unwrap_or(0)))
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
        if unsaved.camps {
            add(accounts::CAMPS, serde_json::to_vec(&self.camps));
        }
        if unsaved.wanderer {
            add(accounts::WANDERER, serde_json::to_vec(&self.wanderer));
        }
        if unsaved.unfinished {
            add(accounts::UNFINISHED, serde_json::to_vec(&self.unfinished));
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

    /// How many listed fights will be too old at `then` for their details to be kept `days`
    /// days, and the first of them.
    pub fn expiring(&self, days: u32, then: i64) -> Option<(usize, i64)> {
        let mut fights = self.kept().filter(|f| {
            self.detailed.contains(&f.at)
                && self.marks.is_outdated(f.at, days, then)
                && !self.is_hidden(f)
        });
        let first = fights.next()?.at;
        Some((1 + fights.count(), first))
    }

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
        self.stages.forget();
        self.locate();
        self.touch();
        Ok(())
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn touch(&mut self) {
        self.version += 1;
    }

    pub(super) fn set_status(&mut self, status: Status) {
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
