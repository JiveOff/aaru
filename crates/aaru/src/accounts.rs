//! One folder per account, named after its UID, and which one is on display.
//!
//! Beside them is the data saved before accounts were told apart, until the
//! account it belongs to logs in. `folders` says where all this is, and what
//! the accounts share.

mod files;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::{fs, io, thread};

use aaru_core::account::roster::Roster;
use aaru_core::account::sessions::Sessions;
use aaru_core::account::{Account, roster};
use aaru_core::combat::history;
use aaru_core::combat::marks::Marks;
use aaru_core::map::Map;
use aaru_core::map::camps::Camps;
use aaru_core::map::found::Found;
use aaru_core::map::harvest::Harvest;
use aaru_core::map::passed::Passed;
use aaru_core::map::ticks::Ticks;
use aaru_core::map::unfinished::Shelf;
use aaru_core::map::wanderer::Wanderer;
use aaru_core::map::world::World;
use aaru_core::protocol::Command;
use aaru_core::wishes::History;
use aaru_core::wishes::gifts::{self, Gifts};
use aaru_core::{protocol, wishes};
use chrono::Local;

pub use self::files::{
    Files, Holding, Saved, delete_old_fights, file, finish_deleting, first_launch, holding,
    note_alert, saved_ledger, saved_wishes, write,
};
use self::files::{
    adopt, folder, list, read, saved_fights, saved_gifts, saved_marks, saved_sessions, set_aside,
};
use crate::alerts::Said;
use crate::engine::{Engine, KEPT_HISTORY, Model, Status};
use crate::folders;
use crate::ledger::Outcome;
use crate::wishes::Outcome as WishOutcome;

pub const ROSTER: &str = "characters.json";

pub const ACCOUNT: &str = "account.json";

pub const HISTORY: &str = "history.jsonl";

pub const GOALS: &str = "goals.json";

pub const MARKS: &str = "marks.json";

pub const WISHES: &str = "wishes.json";

/// Where the characters that no wish gave come from, as the player said.
pub const GIFTS: &str = "gifts.json";

pub const LEDGER: &str = "ledger.json";

/// Those the player has been near, taken or not.
pub const CHESTS: &str = "chests.json";

pub const CHALLENGES: &str = "challenges.json";

/// What they gathered, until it grows back.
pub const HARVEST: &str = "gathered.json";

/// The enemies beaten, until they come back.
pub const CAMPS: &str = "camps.json";

/// Where the Unusual Hilichurl was, or was not.
pub const WANDERER: &str = "wanderer.json";

/// The routes left before the end.
pub const UNFINISHED: &str = "routes.json";

pub const TICKS: &str = "ticks.json";

pub const FOUND: &str = "found.json";

/// Where the game would have sent the Mora chests left.
pub const PASSED: &str = "passed.json";

pub const TRAIL: &str = "trail.jsonl";

/// The deadlines that a notification told.
pub const ALERTS: &str = "alerts.json";

pub const SESSIONS: &str = "sessions.json";

/// A folder: the fights with all their details.
pub const FIGHTS: &str = "fights";

/// Everything kept about an account. A new file must be added here.
pub(crate) const ALL: [&str; 21] = [
    ROSTER, ACCOUNT, HISTORY, GOALS, MARKS, WISHES, LEDGER, CHESTS, CHALLENGES, HARVEST, TICKS,
    FOUND, PASSED, TRAIL, SESSIONS, FIGHTS, ALERTS, UNFINISHED, GIFTS, CAMPS, WANDERER,
];

/// The game sends everything at once when a player logs in, in no known order.
const LOGIN_MS: i64 = 15_000;

/// What the game sent just before the character list, which tells that a player
/// has logged in.
#[derive(Default)]
pub struct Login {
    /// A player has logged in since the game started.
    pub done: bool,
    early: Vec<(i64, u16, Vec<u8>)>,
}

impl Model {
    /// Shows the last account used, until the game connects.
    pub fn start(&mut self) {
        self.refresh_saved();
        if let Some(uid) = self.saved.first().map(|saved| saved.uid) {
            self.restore(uid);
        }
    }

    pub fn refresh_saved(&mut self) {
        self.saved = folder().map(|f| list(&f)).unwrap_or_default();
        self.touch();
    }

    pub fn restore(&mut self, uid: Option<u64>) {
        self.clear();
        self.uid = uid;
        self.roster = read(file(uid, ROSTER));
        self.account = read(file(uid, ACCOUNT));
        self.world
            .complete(read(file(uid, CHESTS)), read(file(uid, CHALLENGES)));
        let now = Local::now().timestamp_millis();
        self.harvest.complete(read(file(uid, HARVEST)), now);
        let timezone = wishes::timezone(uid.unwrap_or(0));
        self.camps.complete(read(file(uid, CAMPS)), now, timezone);
        self.wanderer.complete(read(file(uid, WANDERER)), now);
        self.ticks = read(file(uid, TICKS));
        self.found = read(file(uid, FOUND));
        self.unfinished = read(file(uid, UNFINISHED));
        self.passed = read(file(uid, PASSED));
        self.sessions = saved_sessions(uid);
        self.goals = read(file(uid, GOALS));
        if let Some(path) = file(uid, HISTORY) {
            self.history = history::load(&path, KEPT_HISTORY);
        }
        self.marks = saved_marks(uid);
        self.detailed = saved_fights(uid);
        self.wishes = uid
            .and_then(|uid| saved_wishes(uid).ok())
            .unwrap_or_default();
        self.gifts = saved_gifts(uid).unwrap_or_default();
        self.ledger = uid
            .and_then(|uid| saved_ledger(uid).ok())
            .unwrap_or_default()
            .into();
    }

    fn clear(&mut self) {
        self.archive(0, true);
        self.trail.cut();
        self.sessions.cut();
        write(self.take_unsaved());
        self.trail.forget();
        self.sessions = Sessions::default();
        self.combat.fights.clear();
        self.history.clear();
        self.marks = Marks::default();
        self.detailed.clear();
        self.unsaved = Default::default();
        self.roster = Roster::default();
        self.account = Account::default();
        self.world.forget();
        self.harvest = Harvest::default();
        self.camps = Camps::default();
        self.wanderer = Wanderer::default();
        self.ticks = Ticks::default();
        self.found = Found::default();
        self.passed = Passed::default();
        self.guide = None;
        self.unfinished = Shelf::default();
        self.goals.clear();
        self.wishes = History::default();
        self.gifts = Gifts::default();
        self.ledger = Arc::default();
        self.ledger_outcome = Outcome::default();
        self.uid = None;
        self.touch();
    }

    /// Everything about the player. Until one logs in, the account on display is
    /// left alone: it may be another one's.
    pub fn account_command(&mut self, at: i64, id: u16, message: &[u8]) {
        // A login straight into the Wonderland comes in batches.
        for (id, message) in protocol::current().open(id, message) {
            self.single_command(at, id, message);
        }
    }

    fn single_command(&mut self, at: i64, id: u16, message: &[u8]) {
        let command = protocol::current().identify(id);
        if command == Some(Command::Avatars) {
            self.log_in(at, id, message);
            return;
        }
        let early = match command {
            Some(
                Command::Items
                | Command::Achievements
                | Command::AchievementsUpdate
                | Command::Exploration
                | Command::Unlocked
                | Command::NewlyUnlocked,
            ) => true,
            // Later on, it may be another player's.
            Some(Command::Profile) => !self.login.done,
            None => roster::has_wallet(id, message),
            _ => false,
        };
        if early {
            self.login.early.retain(|(then, ..)| at - then <= LOGIN_MS);
            self.login.early.push((at, id, message.to_vec()));
        }
        if self.login.done {
            self.apply(at, id, message);
            self.wish(at, id, message);
            self.receive(at, id, message);
        }
    }

    /// The game sent something, at this time in Unix seconds.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    pub fn play(&mut self, now: i64) {
        // Before the profile, the account on display may be another one's.
        let known = self.login.done && self.uid.is_some();
        if known && self.keeps_sessions && self.sessions.follow(now) {
            self.touch();
        }
    }

    fn wish(&mut self, at: i64, id: u16, message: &[u8]) {
        let Some(uid) = self.uid else {
            return;
        };
        let made = wishes::made(at, id, message, uid);
        if made.is_empty() {
            return;
        }
        if self.persistent && self.wishes.wishes.is_empty() {
            // The file may have been locked when the account was loaded.
            let Ok(saved) = saved_wishes(uid) else {
                return;
            };
            self.wishes = saved;
        }
        if self.wishes.wishes.is_empty() {
            self.wishes.timezone = wishes::timezone(uid);
        }
        self.wishes.add_live(made);
        // If this fails, the next reading brings them back.
        if self.persistent
            && let Some(path) = file(Some(uid), WISHES)
        {
            let _ = self.wishes.save(&path);
        }
        self.touch();
    }

    /// Notes where a character or a constellation that no wish gave has just come from.
    fn receive(&mut self, at: i64, id: u16, message: &[u8]) {
        let new = self.gifts.unknown(gifts::received(at, id, message));
        if self.uid.is_none() || new.is_empty() {
            return;
        }
        // If this fails, the player can still say it.
        let _ = self.tell_gifts(|gifts| new.into_iter().for_each(|gift| gifts.add(gift)));
    }

    fn log_in(&mut self, at: i64, id: u16, message: &[u8]) {
        let mut roster = Roster::default();
        if !roster.command(at, id, message) {
            return;
        }
        // The same player again, after a disconnection: everything stays.
        let known = self.uid.filter(|uid| roster.is_of(*uid));
        if known.is_none() {
            self.clear();
        }
        self.login.done = true;
        self.apply(at, id, message);
        // The next profile may be that of someone else in the Wonderland's lobby.
        if let Some(uid) = known {
            self.account.recognize(uid);
        }
        for (then, id, message) in std::mem::take(&mut self.login.early) {
            if at - then <= LOGIN_MS {
                self.apply(at, id, &message);
            }
        }
    }

    fn apply(&mut self, at: i64, id: u16, message: &[u8]) {
        if self.roster.command(at, id, message) {
            self.unsaved.roster = true;
            self.account_version += 1;
            let (player, bag) = (self.world.player, self.roster.materials());
            self.unsaved.harvest |= self.harvest.count(at, player, bag);
            self.touch();
        }
        if self.account.command(id, message) {
            self.unsaved.account = true;
            self.account_version += 1;
            self.touch();
        }
        if let Some(uid) = self.account.uid().filter(|uid| self.uid != Some(*uid)) {
            self.attach(uid);
        }
    }

    /// The player is now known: adds what was saved about them.
    fn attach(&mut self, uid: u64) {
        // `log_in` did not recognize another player: nothing must be mixed.
        if self.uid.is_some() {
            let (roster, account) = (self.roster.clone(), self.account.clone());
            (self.unsaved.roster, self.unsaved.account) = (false, false);
            (self.unsaved.chests, self.unsaved.harvest) = (false, false);
            (self.unsaved.camps, self.unsaved.wanderer) = (false, false);
            self.trail.forget();
            (self.unsaved.passed, self.unsaved.unfinished) = (false, false);
            self.clear();
            (self.roster, self.account) = (roster, account);
        }
        // Finished before the profile arrived.
        let early = std::mem::take(&mut self.history);
        let marks = std::mem::take(&mut self.marks);
        if self.persistent {
            let nickname = self.account.profile.as_ref().map(|p| p.nickname.as_str());
            if let Some(folder) = folder() {
                adopt(&folder, uid, nickname, &self.roster);
            }
            folders::links::add(uid);
            self.roster.complete(read(file(Some(uid), ROSTER)));
            self.account.complete(read(file(Some(uid), ACCOUNT)));
            let saved = |name| file(Some(uid), name);
            self.world
                .complete(read(saved(CHESTS)), read(saved(CHALLENGES)));
            let now = Local::now().timestamp_millis();
            self.harvest.complete(read(saved(HARVEST)), now);
            let timezone = wishes::timezone(uid);
            self.camps.complete(read(saved(CAMPS)), now, timezone);
            self.wanderer.complete(read(saved(WANDERER)), now);
            self.ticks = read(saved(TICKS));
            self.found = read(saved(FOUND));
            self.unfinished = read(saved(UNFINISHED));
            self.passed.complete(read(saved(PASSED)));
            self.sessions = saved_sessions(Some(uid));
            self.goals = read(file(Some(uid), GOALS));
            if let Some(path) = file(Some(uid), HISTORY) {
                self.history = history::load(&path, KEPT_HISTORY);
            }
            self.marks = saved_marks(Some(uid));
            self.detailed = saved_fights(Some(uid));
        }
        self.uid = Some(uid);
        self.wishes = saved_wishes(uid).unwrap_or_default();
        self.gifts = saved_gifts(Some(uid)).unwrap_or_default();
        self.ledger = saved_ledger(uid).unwrap_or_default().into();
        (self.unsaved.roster, self.unsaved.harvest) = (true, true);
        (self.unsaved.camps, self.unsaved.wanderer) = (true, true);
        self.unsaved.account = true;
        self.account_version += 1;
        self.keep(early);
        if marks != Marks::default() {
            self.marks.merge(marks);
            self.save_marks();
        }
    }

    pub fn mark(&mut self, change: impl FnOnce(&mut Marks)) {
        change(&mut self.marks);
        self.save_marks();
        self.touch();
    }

    /// A player who has just logged in is not known yet: `attach` saves later.
    fn save_marks(&self) {
        let known = self.uid.is_some() || !self.login.done;
        if self.persistent
            && known
            && let Some(path) = file(self.uid, MARKS)
        {
            let _ = self.marks.save(&path);
        }
    }

    /// Changes what is ticked on the official map, and saves it at once.
    pub fn tick(&mut self, change: impl FnOnce(&mut Ticks)) {
        change(&mut self.ticks);
        self.save_now(TICKS, serde_json::to_vec(&self.ticks));
        self.touch();
    }

    pub fn mark_point(&mut self, map: &Map, point: u64, found: bool) {
        self.found.mark(map, point, found);
        self.save_now(FOUND, serde_json::to_vec(&self.found));
        self.touch();
    }

    /// Changes what the player said of their characters. Read again first: the file may have been
    /// locked when the account was loaded, and nothing else could give it back.
    pub fn tell_gifts(&mut self, change: impl FnOnce(&mut Gifts)) -> io::Result<()> {
        let path = file(self.uid, GIFTS).filter(|_| self.persistent && self.uid.is_some());
        if path.is_some() {
            self.gifts = saved_gifts(self.uid)?;
        }
        let mut gifts = self.gifts.clone();
        change(&mut gifts);
        if let Some(path) = path {
            gifts.save(&path)?;
        }
        self.gifts = gifts;
        self.touch();
        Ok(())
    }

    pub fn alerts_said(&self) -> Said {
        read(file(self.uid, ALERTS))
    }

    fn save_now(&self, name: &str, json: serde_json::Result<Vec<u8>>) {
        if self.persistent
            && self.uid.is_some()
            && let Some(path) = file(self.uid, name)
            && let Ok(json) = json
        {
            write(Files {
                files: vec![(path, json)],
                fights: None,
            });
        }
    }

    /// Whether the player says that they have this point, here or on the official map.
    pub fn has_point(&self, map: &Map, point: u64) -> bool {
        self.ticks.has(map, point) || self.found.has(map, point)
    }

    /// The same as `mark_point`, for a chest or a challenge that the game has shown.
    pub fn mark_seen(&mut self, change: impl FnOnce(&mut World)) {
        change(&mut self.world);
        self.unsaved.chests = true;
        self.touch();
    }

    pub fn erase_trail(&mut self) -> io::Result<()> {
        for name in [TRAIL, PASSED].into_iter().filter(|_| self.persistent) {
            if let Some(path) = file(self.uid, name)
                && let Err(e) = fs::remove_file(path)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(e);
            }
        }
        self.trail.forget();
        self.passed = Passed::default();
        self.unsaved.passed = false;
        self.wanderer.forget_passed();
        self.unsaved.wanderer = true;
        self.touch();
        Ok(())
    }

    /// Forgets when the game was played, on the disk as well.
    pub fn erase_sessions(&mut self) -> io::Result<()> {
        if self.persistent
            && let Some(path) = file(self.uid, SESSIONS)
            && let Err(e) = fs::remove_file(path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
        self.sessions = Sessions::default();
        self.touch();
        Ok(())
    }

    /// The game was closed. Its last account stays on display.
    pub fn logout(&mut self) {
        self.account.disconnect();
        self.login = Login::default();
        write(self.take_unsaved());
        self.refresh_saved();
    }

    /// Whether another account can be shown: not while the game is providing
    /// one.
    pub fn can_choose(&self) -> bool {
        !self.login.done && self.status != Status::Replay
    }

    /// Whether the game is providing this account.
    pub fn is_playing(&self, uid: Option<u64>) -> bool {
        self.login.done && self.uid == uid
    }

    /// Not the account being played, nor any before the game tells which one it is, nor
    /// while a history is being read: they would be written again at once.
    pub fn can_delete(&self, uid: Option<u64>) -> bool {
        let known = !self.login.done || self.uid.is_some();
        let reading =
            self.is_reading_ledger() || matches!(self.wish_outcome, WishOutcome::Reading(_));
        self.persistent
            && self.status != Status::Replay
            && known
            && !self.is_playing(uid)
            && !reading
    }

    /// Deletes everything Aaru kept about this account. If it was on display, the last one
    /// used among the others replaces it.
    pub fn delete_account(&mut self, uid: Option<u64>) -> io::Result<()> {
        if !self.can_delete(uid) {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        let shown = self.uid == uid;
        if shown {
            // Writes what was left to save: later, it would bring the folder back.
            self.clear();
        }
        let aside = folder()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
            .and_then(|folder| set_aside(&folder, uid));
        self.refresh_saved();
        if shown {
            let next = self.saved.first().and_then(|saved| saved.uid);
            self.restore(if aside.is_ok() { next } else { uid });
        }
        let aside = aside?;
        folders::links::refresh_used();
        // There may be thousands of fights.
        thread::spawn(move || fs::remove_dir_all(aside));
        Ok(())
    }
}

impl Engine {
    pub fn open_account(&self, uid: Option<u64>) {
        let mut model = self.model();
        if model.can_choose() && model.uid != uid {
            model.restore(uid);
        }
    }
}
