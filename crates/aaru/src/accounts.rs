//! One folder per account, named after its UID, and which one is on display.
//!
//! `Aaru\` itself holds what all accounts share: settings and packet numbers.
//! It also holds the data saved before accounts were told apart, until the
//! account it belongs to logs in.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use aaru_core::account::roster::{self, Roster};
use aaru_core::account::sessions::Sessions;
use aaru_core::account::{Account, Profile};
use aaru_core::combat::Fight;
use aaru_core::combat::fight_store;
use aaru_core::combat::history;
use aaru_core::combat::marks::Marks;
use aaru_core::map::Map;
use aaru_core::map::found::Found;
use aaru_core::map::harvest::Harvest;
use aaru_core::map::passed::Passed;
use aaru_core::map::ticks::Ticks;
use aaru_core::map::world::World;
use aaru_core::protocol::{self, Command};
use aaru_core::wishes::ledger::Ledger;
use aaru_core::wishes::wish_files;
use aaru_core::wishes::{self, History};
use chrono::Local;
use serde::de::DeserializeOwned;

use crate::engine::{Engine, KEPT_HISTORY, Model, Status};
use crate::ledger::Outcome;
use crate::settings;

pub const ROSTER: &str = "characters.json";
pub const ACCOUNT: &str = "account.json";
pub const HISTORY: &str = "history.jsonl";
/// What the player wants to raise, in order.
pub const GOALS: &str = "goals.json";
/// Fights pinned or deleted.
pub const MARKS: &str = "marks.json";
pub const WISHES: &str = "wishes.json";
/// What they earned and spent.
pub const LEDGER: &str = "ledger.json";
/// Those the player has been near, taken or not.
pub const CHESTS: &str = "chests.json";
pub const CHALLENGES: &str = "challenges.json";
/// What they gathered, until it grows back.
pub const HARVEST: &str = "gathered.json";
/// What they ticked on the official map.
pub const TICKS: &str = "ticks.json";
/// What they marked as found in Aaru.
pub const FOUND: &str = "found.json";
/// Where the game would have sent the Mora chests left.
pub const PASSED: &str = "passed.json";
/// Where the player went.
pub const TRAIL: &str = "trail.jsonl";
/// When it was played.
pub const SESSIONS: &str = "sessions.json";
/// A folder: the fights with all their details.
pub const FIGHTS: &str = "fights";

/// The game sends everything at once when a player logs in, in no known order.
const LOGIN_MS: i64 = 15_000;

/// An account with saved data.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    /// `None` for the data saved before accounts were told apart.
    pub uid: Option<u64>,
    pub profile: Option<Profile>,
    used: SystemTime,
}

/// What the game sent just before the character list, which tells that a player
/// has logged in.
#[derive(Default)]
pub struct Login {
    /// A player has logged in since the game started.
    pub done: bool,
    early: Vec<(i64, u16, Vec<u8>)>,
}

/// A file of this account; see `Saved::uid`.
pub fn file(uid: Option<u64>, name: &str) -> Option<PathBuf> {
    settings::file(&within(uid, name))
}

fn within(uid: Option<u64>, name: &str) -> String {
    uid.map_or_else(|| name.to_owned(), |uid| format!("{uid}/{name}"))
}

fn read<T: DeserializeOwned + Default>(path: Option<PathBuf>) -> T {
    path.and_then(|path| fs::read(path).ok())
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

/// What is left to save, to be written without holding the model.
#[derive(Default)]
pub struct Files {
    pub files: Vec<(PathBuf, Vec<u8>)>,
    /// The account's folder of fights, and those to add.
    pub fights: Option<(PathBuf, Vec<Fight>)>,
}

/// Failing is not serious: the game sends the files again, and the totals of the
/// fights are saved separately.
pub fn write(files: Files) {
    for (path, json) in files.files {
        let _ = path.parent().map(fs::create_dir_all);
        let _ = fs::write(path, json);
    }
    if let Some((folder, fights)) = files.fights {
        for fight in fights {
            let _ = fight_store::save(&folder, &fight);
        }
    }
}

/// Deletes the details of the fights older than this many days, for every account;
/// 0 keeps them all. Those of the fights the player deleted go after a while, those
/// of the pinned ones never. The totals stay.
pub fn delete_old_fights(days: u32) {
    if let Some(folder) = folder() {
        delete_outdated(&folder, days, Local::now().timestamp_millis());
    }
}

fn delete_outdated(folder: &Path, days: u32, now: i64) {
    for saved in list(folder) {
        // Without knowing which fights are pinned, better keep them all.
        let Ok(marks) = Marks::load(&folder.join(within(saved.uid, MARKS))) else {
            continue;
        };
        let fights = folder.join(within(saved.uid, FIGHTS));
        fight_store::delete_if(&fights, |at| marks.is_outdated(at, days, now));
    }
}

fn saved_sessions(uid: Option<u64>) -> Sessions {
    file(uid, SESSIONS).map_or_else(Sessions::default, |path| Sessions::load(&path))
}

fn saved_marks(uid: Option<u64>) -> Marks {
    let marks = file(uid, MARKS).and_then(|path| Marks::load(&path).ok());
    marks.unwrap_or_default()
}

pub fn saved_wishes(uid: u64) -> io::Result<History> {
    let path = file(Some(uid), WISHES);
    let mut history = path.map_or_else(|| Ok(History::default()), |path| History::load(&path))?;
    wish_files::identify(&mut history);
    Ok(history)
}

pub fn saved_ledger(uid: u64) -> io::Result<Ledger> {
    file(Some(uid), LEDGER).map_or_else(|| Ok(Ledger::default()), |path| Ledger::load(&path))
}

/// Nothing was ever saved here: neither settings nor an account.
pub fn first_launch() -> bool {
    folder().is_some_and(|folder| nothing_saved(&folder))
}

fn nothing_saved(folder: &Path) -> bool {
    !folder.join(settings::FILE).exists() && list(folder).is_empty()
}

/// Accounts with saved data in this folder, latest first.
fn list(folder: &Path) -> Vec<Saved> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let uids = entries.filter_map(|e| e.file_name().to_str()?.parse::<u64>().ok());
    let mut found: Vec<Saved> = uids
        .map(Some)
        .chain([None])
        .filter_map(|uid| {
            let path = |name: &str| folder.join(within(uid, name));
            let dates = [ROSTER, ACCOUNT, HISTORY, WISHES]
                .iter()
                .filter_map(|name| path(name).metadata().ok()?.modified().ok());
            Some(Saved {
                uid,
                used: dates.max()?,
                profile: read::<Account>(Some(path(ACCOUNT))).profile,
            })
        })
        .collect();
    found.sort_by_key(|saved| std::cmp::Reverse(saved.used));
    found
}

/// Gives the data saved before accounts were told apart to the account it comes
/// from: same nickname, and a character in common. Otherwise it stays where it
/// is.
fn adopt(folder: &Path, uid: u64, nickname: Option<&str>, roster: &Roster) {
    let account: Account = read(Some(folder.join(ACCOUNT)));
    let characters: Roster = read(Some(folder.join(ROSTER)));
    let same = account
        .profile
        .is_some_and(|p| Some(&*p.nickname) == nickname)
        && characters.overlaps(roster);
    let files = [ROSTER, ACCOUNT, HISTORY, MARKS];
    let target = folder.join(uid.to_string());
    if !same || files.iter().any(|name| target.join(name).exists()) {
        return;
    }
    let _ = fs::create_dir_all(&target);
    for name in files {
        let _ = fs::rename(folder.join(name), target.join(name));
    }
}

fn folder() -> Option<PathBuf> {
    Some(settings::file(ACCOUNT)?.parent()?.to_owned())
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

    /// Replaces everything on display with an account's saved data.
    pub fn restore(&mut self, uid: Option<u64>) {
        self.clear();
        self.uid = uid;
        self.roster = read(file(uid, ROSTER));
        self.account = read(file(uid, ACCOUNT));
        self.world
            .complete(read(file(uid, CHESTS)), read(file(uid, CHALLENGES)));
        let now = Local::now().timestamp_millis();
        self.harvest.complete(read(file(uid, HARVEST)), now);
        self.ticks = read(file(uid, TICKS));
        self.found = read(file(uid, FOUND));
        self.passed = read(file(uid, PASSED));
        self.sessions = saved_sessions(uid);
        self.goals = read(file(uid, GOALS));
        if let Some(path) = file(uid, HISTORY) {
            self.history = history::load(&path, KEPT_HISTORY);
        }
        self.marks = saved_marks(uid);
        self.wishes = uid
            .and_then(|uid| saved_wishes(uid).ok())
            .unwrap_or_default();
        self.ledger = uid
            .and_then(|uid| saved_ledger(uid).ok())
            .unwrap_or_default()
            .into();
    }

    /// Saves what the account on display still has to, then forgets it.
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
        self.unsaved = Default::default();
        self.roster = Roster::default();
        self.account = Account::default();
        self.world.forget();
        self.harvest = Harvest::default();
        self.ticks = Ticks::default();
        self.found = Found::default();
        self.passed = Passed::default();
        self.guide = None;
        self.goals.clear();
        self.wishes = History::default();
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

    /// Adds the wishes the player has just made.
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
            self.trail.forget();
            self.unsaved.passed = false;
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
            self.roster.complete(read(file(Some(uid), ROSTER)));
            self.account.complete(read(file(Some(uid), ACCOUNT)));
            let saved = |name| file(Some(uid), name);
            self.world
                .complete(read(saved(CHESTS)), read(saved(CHALLENGES)));
            let now = Local::now().timestamp_millis();
            self.harvest.complete(read(saved(HARVEST)), now);
            self.ticks = read(saved(TICKS));
            self.found = read(saved(FOUND));
            self.passed.complete(read(saved(PASSED)));
            self.sessions = saved_sessions(Some(uid));
            self.goals = read(file(Some(uid), GOALS));
            if let Some(path) = file(Some(uid), HISTORY) {
                self.history = history::load(&path, KEPT_HISTORY);
            }
            self.marks = saved_marks(Some(uid));
        }
        self.uid = Some(uid);
        self.wishes = saved_wishes(uid).unwrap_or_default();
        self.ledger = saved_ledger(uid).unwrap_or_default().into();
        (self.unsaved.roster, self.unsaved.harvest) = (true, true);
        self.unsaved.account = true;
        self.account_version += 1;
        self.keep(early);
        if marks != Marks::default() {
            self.marks.merge(marks);
            self.save_marks();
        }
    }

    /// Changes what is pinned or deleted, and saves it at once.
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

    /// Marks a point of the official map as found, or takes it back.
    pub fn mark_point(&mut self, map: &Map, point: u64, found: bool) {
        self.found.mark(map, point, found);
        self.save_now(FOUND, serde_json::to_vec(&self.found));
        self.touch();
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

    /// Forgets where the player went, on the disk as well.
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
}

impl Engine {
    pub fn open_account(&self, uid: Option<u64>) {
        let mut model = self.model();
        if model.can_choose() && model.uid != uid {
            model.restore(uid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aaru_core::account::planner::Goal;
    use aaru_core::combat::endgame::Endgame;
    use aaru_core::combat::history::Summary;
    use aaru_core::combat::marks::DAY_MS;

    use crate::settings::Settings;

    /// A protobuf writer, just enough for these tests.
    fn int(field: u32, mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        let mut key = u64::from(field) << 3;
        for v in [&mut key, &mut value] {
            while *v > 0x7f {
                out.push(*v as u8 | 0x80);
                *v >>= 7;
            }
            out.push(*v as u8);
        }
        out
    }

    fn bytes(field: u32, content: &[u8]) -> Vec<u8> {
        let mut out = int(field, content.len() as u64);
        let key = (u64::from(field) << 3 | 2) as u8;
        // Only the wire type differs; it is in the low bits of the first byte.
        out[0] = key & 0x7f | out[0] & 0x80;
        out.extend(content);
        out
    }

    fn profile(uid: u64, name: &str) -> (u16, Vec<u8>) {
        let p = protocol::current();
        let detail = [
            int(p.profile.uid, uid),
            bytes(p.profile.nickname, name.as_bytes()),
        ];
        (p.profile.command, bytes(p.profile.detail, &detail.concat()))
    }

    fn achievement(id: u64) -> (u16, Vec<u8>) {
        let p = protocol::current();
        let entry = [int(p.achievement.id, id), int(p.achievement.status, 3)];
        let entry = bytes(p.achievements.entry, &entry.concat());
        (p.achievements.command, entry)
    }

    fn fight(at: i64) -> Summary {
        serde_json::from_value(serde_json::json!({
            "at": at, "seconds": 1.0, "total": 1.0, "enemies": [], "characters": [],
        }))
        .unwrap()
    }

    #[test]
    fn the_first_launch_is_the_one_without_any_data() {
        let user = std::env::temp_dir().join(format!("aaru-first-{}", std::process::id()));
        let _ = fs::remove_dir_all(&user);
        assert!(nothing_saved(&user));
        // The images are there from the first minute, and are not the player's.
        fs::create_dir_all(user.join("images")).unwrap();
        assert!(nothing_saved(&user));
        // Data from before the settings, or before accounts were told apart.
        for name in [settings::FILE, "123/characters.json", HISTORY] {
            let path = user.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            assert!(!nothing_saved(&user), "{name}");
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir_all(&user).unwrap();
    }

    fn model() -> Model {
        Model::new(&Settings::default()).unwrap()
    }

    /// As `log_in` leaves things for a player it does not know.
    fn logged_in() -> Model {
        let mut model = model();
        model.login.done = true;
        model
    }

    #[test]
    fn sessions_wait_for_the_player_and_leave_with_the_account() {
        let mut model = model();
        // Still the last account used.
        model.uid = Some(1);
        model.play(1_000);
        assert!(model.sessions.list().is_empty());
        model.login.done = true;
        model.play(1_000);
        model.keeps_sessions = false;
        model.play(1_010);
        assert_eq!(model.sessions.list().len(), 1);
        assert_eq!(model.sessions.list()[0].to, 1_000);
        model.clear();
        assert!(model.sessions.list().is_empty());
    }

    #[test]
    fn the_points_ticked_leave_with_the_account() {
        let mut model = model();
        model.uid = Some(1);
        let list = r#"{"retcode":0,"data":{"list":[{"point_id":5,"map_id":2,"label_id":17}]}}"#;
        let pasted = aaru_core::map::ticks::read(list).unwrap();
        model.tick(|ticks| ticks.add(pasted, 10));
        assert!(!model.ticks.is_empty());
        let teyvat = &aaru_core::map::MAPS[0];
        model.mark_point(teyvat, 6, true);
        assert!(model.has_point(teyvat, 5) && model.has_point(teyvat, 6));
        model.clear();
        assert!(!model.has_point(teyvat, 5) && !model.has_point(teyvat, 6));
    }

    #[test]
    fn nothing_changes_the_account_on_display_before_a_login() {
        let mut model = model();
        model.uid = Some(1);
        for (id, message) in [achievement(80001), profile(2, "Paimon")] {
            model.account_command(0, id, &message);
        }
        assert_eq!(model.uid, Some(1));
        assert!(model.account.profile.is_none() && model.account.achievements.is_empty());
        assert_eq!(model.login.early.len(), 2);
        // Too old to belong to the next login.
        let (id, message) = achievement(80002);
        model.account_command(LOGIN_MS + 1, id, &message);
        assert_eq!(model.login.early.len(), 1);
    }

    #[test]
    fn the_profile_tells_whose_data_it_is() {
        let mut model = logged_in();
        model.keep(vec![fight(5)]);
        for (id, message) in [achievement(80001), profile(2, "Paimon")] {
            model.account_command(0, id, &message);
        }
        assert_eq!(model.uid, Some(2));
        assert!(model.account.done(80001));
        assert_eq!(model.history, [fight(5)]);
        // Someone else's profile, in co-op.
        let (id, message) = profile(3, "Lumine");
        model.account_command(0, id, &message);
        assert_eq!(model.uid, Some(2));
    }

    #[test]
    fn a_batch_is_read_like_the_commands_it_holds() {
        let p = protocol::current();
        let item = |(id, message): (u16, Vec<u8>)| {
            let id = int(p.union.id, id.into());
            bytes(p.union.item, &[bytes(p.union.body, &message), id].concat())
        };
        let batch = [item(achievement(80001)), item(profile(2, "Paimon"))].concat();
        let mut model = logged_in();
        model.account_command(0, p.union.command, &batch);
        assert_eq!(model.uid, Some(2));
        assert!(model.account.done(80001));
    }

    #[test]
    fn wishes_appear_as_they_are_made() {
        let p = protocol::current();
        let item = bytes(p.wish.item, &int(p.wish.id, 1074));
        let message = [int(p.wish.banner, 301), bytes(p.wish.entry, &item)].concat();
        let mut model = logged_in();
        let (id, profile) = profile(700_000_001, "Paimon");
        model.account_command(0, id, &profile);
        model.account_command(0, p.wish.command, &message);
        assert_eq!(model.wishes.wishes.len(), 1);
        assert_eq!(model.wishes.wishes[0].item, 10000074);
        assert_eq!(model.wishes.timezone, 1);
    }

    /// Nothing is written here: the account is only given at the end.
    #[test]
    fn a_whole_fight_waits_for_its_account() {
        let mut model = model();
        model.persistent = true;
        let mut fight: Fight = serde_json::from_value(serde_json::json!({
            "hits": [{
                "at": 5, "attacker": 1, "owner": 1, "source": "Unattributed", "indirect": false,
                "target": 2, "damage": 1.0, "crit": false, "element": "Pyro", "origin": "other",
            }],
        }))
        .unwrap();
        model.combat.fights.push_back(fight.clone());
        model.archive(0, true);
        // It resumed.
        fight.hits.push(fight.hits[0].clone());
        model.combat.fights[0] = fight.clone();
        model.archive(0, true);
        assert!(model.take_unsaved().fights.is_none());
        model.uid = Some(2);
        let (folder, fights) = model.take_unsaved().fights.unwrap();
        assert!(folder.ends_with("2/fights"));
        assert_eq!(fights, [fight]);
        assert_eq!(model.summary(5).unwrap().total, 2.0);
    }

    #[test]
    fn clearing_leaves_nothing_of_the_previous_account() {
        let mut model = logged_in();
        for (id, message) in [achievement(80001), profile(2, "Paimon")] {
            model.account_command(0, id, &message);
        }
        model.keep(vec![fight(5)]);
        let goal = Goal {
            avatar: 10000002,
            level: 90,
            depot: 201,
            talents: [1; 3],
            weapon: None,
        };
        model.set_goal(goal);
        model.clear();
        assert_eq!(model.uid, None);
        assert!(model.goals.is_empty());
        assert!(model.history.is_empty() && !model.account.done(80001));
        let left = model.take_unsaved();
        assert!(left.files.is_empty() && left.fights.is_none());
    }

    #[test]
    fn a_deleted_fight_no_longer_counts_but_can_come_back() {
        let mut model = logged_in();
        let at = Endgame::Theater;
        let fights = [(1, 5.0), (2, 9.0)].map(|(time, total)| Summary {
            total,
            endgame: Some(at),
            ..fight(time)
        });
        model.keep(fights.to_vec());
        assert_eq!(model.record(at), Some((2, 9.0)));
        model.mark(|marks| {
            marks.deleted.insert(2, 0);
        });
        assert_eq!(model.record(at), Some((1, 5.0)));
        assert_eq!(model.recent().map(|f| f.at).collect::<Vec<_>>(), [1]);
        assert_eq!(model.summary(2).unwrap().total, 9.0);
        // Pinned or deleted before the profile arrived.
        let (id, message) = profile(2, "Paimon");
        model.account_command(0, id, &message);
        assert!(model.marks.is_deleted(2));
        model.mark(|marks| {
            marks.deleted.remove(&2);
        });
        assert_eq!(model.record(at), Some((2, 9.0)));
    }

    #[test]
    fn cleaning_spares_pinned_fights() {
        let folder = std::env::temp_dir().join(format!("cleaning-{}", std::process::id()));
        let account = folder.join("1");
        let now = 100 * DAY_MS;
        let saved = |at: i64| account.join(FIGHTS).join(format!("{at}.json.gz"));
        fs::create_dir_all(account.join(FIGHTS)).unwrap();
        fs::write(account.join(HISTORY), "").unwrap();
        for at in [1, 2, 3, now] {
            fs::write(saved(at), "").unwrap();
        }
        // Unreadable: nothing is deleted.
        fs::write(account.join(MARKS), "{").unwrap();
        delete_outdated(&folder, 30, now);
        assert!(saved(1).exists());
        let marks = Marks {
            pinned: [1].into(),
            deleted: [(3, now)].into(),
        };
        marks.save(&account.join(MARKS)).unwrap();
        delete_outdated(&folder, 30, now);
        let left = [1, 2, 3, now].map(|at| saved(at).exists());
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(left, [true, false, true, true]);
    }

    #[test]
    fn older_data_goes_to_its_own_account_only() {
        let folder = std::env::temp_dir().join(format!("accounts-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let account = r#"{"profile":{"nickname":"Lumine","rank":60,"signature":"","card":1,
            "picture":2},"achievements":{}}"#;
        let roster = |guid: u64| {
            format!(
                r#"{{"characters":[{{"avatar":10000002,"guid":{guid},"level":90,"ascension":6,
                "constellations":0,"friendship":10,"depot":201,"talents":[1,1,1],"stats":{{}},
                "equipped":[]}}],"items":{{}}}}"#
            )
        };
        fs::write(folder.join(ACCOUNT), account).unwrap();
        fs::write(folder.join(ROSTER), roster(7)).unwrap();
        fs::write(folder.join(HISTORY), "").unwrap();
        fs::create_dir_all(folder.join("logs")).unwrap();
        let mine: Roster = serde_json::from_str(&roster(7)).unwrap();
        let other: Roster = serde_json::from_str(&roster(8)).unwrap();

        adopt(&folder, 1, Some("Lumine"), &other);
        adopt(&folder, 1, Some("Paimon"), &mine);
        let found = list(&folder);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].uid, None);

        adopt(&folder, 1, Some("Lumine"), &mine);
        let found = list(&folder);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].uid, Some(1));
        assert_eq!(found[0].profile.as_ref().unwrap().nickname, "Lumine");
        assert!(folder.join("1").join(HISTORY).exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
