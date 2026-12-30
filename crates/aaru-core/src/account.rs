//! The player's profile and achievement progress.

pub mod achievements;
pub mod exploration;
pub mod gear;
pub mod materials;
pub mod planner;
pub mod quests;
pub mod roster;
pub mod sessions;
pub mod upcoming;
pub mod wiki;

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::account::exploration::AREAS;
use crate::protocol::tree::{Message, Value};
use crate::protocol::{self, Command};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub profile: Option<Profile>,
    pub achievements: HashMap<u64, Progress>,
    /// Points per area, see `exploration`.
    #[serde(default)]
    pub exploration: HashMap<u64, u64>,
    /// By scene, the teleport points unlocked, see `routes::Gate`.
    #[serde(default)]
    pub unlocked: HashMap<u64, BTreeSet<u64>>,
    /// Finished quests. The game forgets some of them: seen on two, in two days.
    #[serde(default)]
    pub quests: BTreeSet<u64>,
    /// Those received and not finished.
    #[serde(default)]
    pub open_quests: BTreeSet<u64>,
    /// The steps to do now.
    #[serde(default)]
    pub quest_steps: BTreeSet<u64>,
    /// The logged-in player, to ignore other players' profiles. Not in the file:
    /// its folder is named after it.
    #[serde(skip)]
    uid: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub nickname: String,
    /// Adventure Rank.
    pub rank: u64,
    pub signature: String,
    /// Background chosen in game (the namecard).
    pub card: u64,
    pub picture: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub done: bool,
    /// Whether its reward has been claimed. `None` in the files written before
    /// 0.1.2, until the game sends the whole list again.
    #[serde(default)]
    pub rewarded: Option<bool>,
    /// Completion date, in Unix seconds.
    pub at: Option<i64>,
    pub current: u64,
}

/// Where an account plays. The game's own word is "server".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Realm {
    America,
    Europe,
    Asia,
    /// Taiwan, Hong Kong and Macao.
    TwHkMo,
    China,
}

impl Realm {
    /// Told by how the UID starts. `None` for a start not known yet.
    pub fn of(uid: u64) -> Option<Self> {
        let uid = uid.to_string();
        // Asia ran out of numbers of nine digits: these have ten.
        if uid.len() == 10 {
            return uid.starts_with("18").then_some(Self::Asia);
        }
        match uid.as_bytes()[0] {
            _ if uid.len() != 9 => None,
            b'6' => Some(Self::America),
            b'7' => Some(Self::Europe),
            b'8' => Some(Self::Asia),
            b'9' => Some(Self::TwHkMo),
            b'1' | b'2' | b'3' | b'5' => Some(Self::China),
            _ => None,
        }
    }
}

impl Account {
    /// True if anything changed.
    pub fn command(&mut self, id: u16, message: &[u8]) -> bool {
        let p = protocol::current();
        let Some(
            command @ (Command::Avatars
            | Command::Profile
            | Command::NewPicture
            | Command::NewCard
            | Command::NewSignature
            | Command::Achievements
            | Command::AchievementsUpdate
            | Command::Exploration
            | Command::Unlocked
            | Command::NewlyUnlocked
            | Command::Quests
            | Command::QuestUpdate
            | Command::QuestSteps
            | Command::QuestStepUpdate),
        ) = p.identify(id)
        else {
            return false;
        };
        if command == Command::Avatars {
            // New login: the next profile is the player's.
            self.uid = None;
            return false;
        }
        let Some(message) = Message::new(message) else {
            return false;
        };
        match command {
            Command::Profile => self.profile(message),
            Command::NewPicture | Command::NewCard | Command::NewSignature => {
                self.edit(command, message)
            }
            Command::Exploration => {
                let areas = message.ints(p.exploration.areas);
                let points = message.ints(p.exploration.points);
                if areas.len() != points.len() {
                    return false;
                }
                let mut changed = false;
                for (area, points) in areas.into_iter().zip(points) {
                    changed |= self.exploration.insert(area, points) != Some(points);
                }
                changed
            }
            Command::Unlocked | Command::NewlyUnlocked => {
                let p = match command {
                    Command::Unlocked => &p.unlocked,
                    _ => &p.newly_unlocked,
                };
                let points = message.ints(p.points);
                let Some(scene) = message.int(p.scene).filter(|_| !points.is_empty()) else {
                    return false;
                };
                // A point never locks again.
                let known = self.unlocked.entry(scene).or_default();
                let before = known.len();
                known.extend(points);
                known.len() != before
            }
            Command::Quests | Command::QuestUpdate => self.read_quests(command, message),
            Command::QuestSteps | Command::QuestStepUpdate => {
                self.read_quest_steps(command, message)
            }
            Command::Achievements => {
                let all: HashMap<_, _> = entries(message, p.achievements.entry).collect();
                if all.is_empty() {
                    return false;
                }
                self.achievements = all;
                true
            }
            _ => {
                let before = self.achievements.len();
                let mut changed = false;
                for (id, progress) in entries(message, p.achievements_update.entry) {
                    changed |= self.achievements.insert(id, progress) != Some(progress);
                }
                changed || self.achievements.len() != before
            }
        }
    }

    /// The quests received, and those finished.
    fn read_quests(&mut self, command: Command, message: Message) -> bool {
        let p = protocol::current();
        let entry = match command {
            Command::Quests => p.quests.entry,
            _ => p.quest_update.entry,
        };
        let quests = message.messages(entry);
        let before = (self.quests.len(), self.open_quests.clone());
        if command == Command::Quests {
            self.open_quests.clear();
        }
        for quest in quests {
            let Some(id) = quest.int(p.quest.id) else {
                continue;
            };
            if quest.int(p.quest.finished) == Some(1) {
                self.quests.insert(id);
            } else {
                self.open_quests.insert(id);
            }
        }
        self.open_quests.retain(|id| !self.quests.contains(id));
        before != (self.quests.len(), self.open_quests.clone())
    }

    /// The steps of the quests that are not finished.
    fn read_quest_steps(&mut self, command: Command, message: Message) -> bool {
        let p = protocol::current();
        const TO_DO: u64 = 2;
        let before = self.quest_steps.clone();
        let entry = match command {
            Command::QuestSteps => {
                self.quest_steps.clear();
                p.quest_steps.entry
            }
            _ => p.quest_step_update.entry,
        };
        for step in message.messages(entry) {
            let Some(id) = step.int(p.quest_step.id) else {
                continue;
            };
            if step.int(p.quest_step.state) == Some(TO_DO) {
                self.quest_steps.insert(id);
            } else {
                self.quest_steps.remove(&id);
            }
        }
        before != self.quest_steps
    }

    /// The teleport points unlocked there. `None` before the game has said any.
    pub fn unlocked(&self, scene: u64) -> Option<&BTreeSet<u64>> {
        static NONE: BTreeSet<u64> = BTreeSet::new();
        // The game does not mention a world where there is none.
        let known = !self.unlocked.is_empty();
        known.then(|| self.unlocked.get(&scene).unwrap_or(&NONE))
    }

    /// How much of an area is explored, from 0 to 1. `None` before the game has said
    /// it, or for an area without a progress of its own.
    pub fn explored(&self, area: u64) -> Option<f64> {
        if self.exploration.is_empty() {
            return None;
        }
        let area = AREAS.iter().find(|a| a.id == area)?;
        Some(area.ratio(self.points(area.id)))
    }

    /// Exploration points earned in an area.
    pub fn points(&self, area: u64) -> u64 {
        self.exploration.get(&area).copied().unwrap_or_default()
    }

    /// The player who has just logged in is known without their profile.
    pub fn recognize(&mut self, uid: u64) {
        self.uid = Some(uid);
    }

    /// The logged-in player, once their profile has arrived.
    pub fn uid(&self) -> Option<u64> {
        self.uid
    }

    /// Takes from an earlier copy what the game has not sent again yet.
    pub fn complete(&mut self, saved: Self) {
        if self.achievements.is_empty() {
            self.achievements = saved.achievements;
        }
        for (area, points) in saved.exploration {
            self.exploration.entry(area).or_insert(points);
        }
        for (scene, points) in saved.unlocked {
            self.unlocked.entry(scene).or_default().extend(points);
        }
        self.quests.extend(saved.quests);
        if self.open_quests.is_empty() {
            self.open_quests = saved.open_quests;
        }
        self.open_quests.retain(|id| !self.quests.contains(id));
        if self.quest_steps.is_empty() {
            self.quest_steps = saved.quest_steps;
        }
    }

    /// True once this session's profile has arrived.
    pub fn connected(&self) -> bool {
        self.uid.is_some()
    }

    /// Call when the game is closed.
    pub fn disconnect(&mut self) {
        self.uid = None;
    }

    pub fn done(&self, achievement: u64) -> bool {
        self.achievements.get(&achievement).is_some_and(|p| p.done)
    }

    /// Text to paste into stardb.gg/import.
    pub fn stardb(&self) -> String {
        let done = self.achievements.iter().filter(|(_, p)| p.done);
        let mut ids: Vec<u64> = done.map(|(id, _)| *id).collect();
        ids.sort_unstable();
        serde_json::json!({ "gi_achievements": ids }).to_string()
    }

    /// False while the reward of a finished achievement may have been claimed or not.
    pub fn knows_rewards(&self) -> bool {
        let mut all = self.achievements.values();
        all.all(|p| !p.done || p.rewarded.is_some())
    }

    /// UIAF 1.1 (https://uigf.org), to paste into the tools that read it.
    pub fn uiaf(&self, now: i64) -> String {
        // What the format asks for when the date is not known.
        const UNKNOWN: i64 = 253_402_271_999;
        let started = |p: &Progress| p.done || p.current > 0;
        let mut list: Vec<_> = self.achievements.iter().collect();
        list.retain(|(_, p)| started(p));
        list.sort_unstable_by_key(|(id, _)| **id);
        let entry = |(id, p): (&u64, &Progress)| {
            let (status, at) = match (p.done, p.rewarded) {
                (false, _) => (1, 0),
                (true, Some(true)) => (3, p.at.unwrap_or(UNKNOWN)),
                // Finished, which is true whatever became of the reward.
                (true, _) => (2, p.at.unwrap_or(UNKNOWN)),
            };
            serde_json::json!({
                "id": id,
                "current": p.current,
                "status": status,
                "timestamp": at,
            })
        };
        serde_json::json!({
            "info": {
                "export_app": "Aaru",
                "export_app_version": env!("CARGO_PKG_VERSION"),
                "export_timestamp": now,
                "uiaf_version": "v1.1",
            },
            "list": list.into_iter().map(entry).collect::<Vec<_>>(),
        })
        .to_string()
    }

    fn profile(&mut self, message: Message) -> bool {
        let p = protocol::current();
        let Some(detail) = message.message(p.profile.detail) else {
            return false;
        };
        let (Some(uid), Some(nickname)) =
            (detail.int(p.profile.uid), text(detail, p.profile.nickname))
        else {
            return false;
        };
        if self.uid.is_some_and(|own| own != uid) {
            return false;
        }
        let first = self.uid.replace(uid).is_none();
        let picture = detail.message(p.profile.picture);
        let profile = Profile {
            nickname,
            rank: detail.int(p.profile.rank).unwrap_or_default(),
            signature: text(detail, p.profile.signature).unwrap_or_default(),
            card: detail.int(p.profile.card).unwrap_or_default(),
            picture: picture
                .and_then(|picture| picture.int(p.profile.picture_id))
                .unwrap_or_default(),
        };
        let changed = self.profile.as_ref() != Some(&profile);
        self.profile = Some(profile);
        first || changed
    }

    /// The player changed one part of their profile.
    fn edit(&mut self, command: Command, message: Message) -> bool {
        let p = protocol::current();
        // Before this session's profile, the one on display may be another account's.
        if self.uid.is_none() {
            return false;
        }
        let Some(profile) = &mut self.profile else {
            return false;
        };
        let before = profile.clone();
        match command {
            Command::NewPicture => {
                let picture = message.message(p.new_picture.picture);
                if let Some(id) = picture.and_then(|picture| picture.int(p.new_picture.id)) {
                    profile.picture = id;
                }
            }
            Command::NewCard => {
                if let Some(id) = message.int(p.new_card.id) {
                    profile.card = id;
                }
            }
            // An empty text is left out of the message.
            _ => profile.signature = text(message, p.new_signature.text).unwrap_or_default(),
        }
        *profile != before
    }
}

fn entries(message: Message, field: u32) -> impl Iterator<Item = (u64, Progress)> {
    let p = protocol::current();
    message.messages(field).filter_map(move |entry| {
        let status = entry.int(p.achievement.status).unwrap_or_default();
        let progress = Progress {
            done: status >= 2,
            rewarded: Some(status >= 3),
            at: entry
                .int(p.achievement.date)
                .and_then(|at| i64::try_from(at).ok()),
            current: entry.int(p.achievement.progress).unwrap_or_default(),
        };
        Some((entry.int(p.achievement.id)?, progress))
    })
}

fn text(message: Message, field: u32) -> Option<String> {
    message.fields().find_map(|(f, value)| match value {
        Value::Bytes(bytes) if f == field => Some(std::str::from_utf8(bytes).ok()?.to_owned()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(field: u32, mut value: u64) -> Vec<u8> {
        let mut out = vec![(field << 3) as u8];
        while value > 0x7f {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
        out
    }

    fn bytes(field: u32, content: &[u8]) -> Vec<u8> {
        [&[(field << 3 | 2) as u8, content.len() as u8], content].concat()
    }

    fn profile(uid: u64, name: &str) -> Vec<u8> {
        let p = protocol::current();
        let detail = [
            int(p.profile.uid, uid),
            bytes(p.profile.nickname, name.as_bytes()),
            int(p.profile.card, 210294),
            bytes(p.profile.picture, &int(p.profile.picture_id, 7101)),
        ];
        bytes(p.profile.detail, &detail.concat())
    }

    #[test]
    fn the_uid_tells_the_server() {
        for (uid, realm) in [
            (100_000_001, Some(Realm::China)),
            (500_000_001, Some(Realm::China)),
            (600_000_001, Some(Realm::America)),
            (700_000_001, Some(Realm::Europe)),
            (800_000_001, Some(Realm::Asia)),
            (1_800_000_001, Some(Realm::Asia)),
            (900_000_001, Some(Realm::TwHkMo)),
            (400_000_001, None),
            (1_700_000_001, None),
            (7, None),
        ] {
            assert_eq!(Realm::of(uid), realm, "{uid}");
        }
    }

    #[test]
    fn keeps_the_players_own_profile() {
        let p = protocol::current();
        let mut account = Account::default();
        assert!(account.command(p.profile.command, &profile(1, "Lumine")));
        assert!(!account.command(p.profile.command, &profile(2, "Paimon")));
        let shown = account.profile.clone().unwrap();
        assert_eq!((shown.nickname.as_str(), shown.card), ("Lumine", 210294));
        assert_eq!(shown.picture, 7101);
        // Another account logs in.
        account.command(p.avatars.command, &[]);
        assert!(!account.connected());
        assert!(account.command(p.profile.command, &profile(2, "Paimon")));
        assert_eq!(account.uid(), Some(2));
    }

    #[test]
    fn follows_changes_made_in_game() {
        let p = protocol::current();
        let picture = bytes(p.new_picture.picture, &int(p.new_picture.id, 7300));
        let card = int(p.new_card.id, 210301);
        let signature = bytes(p.new_signature.text, b"Ad astra");
        let edits = [
            (p.new_picture.command, picture),
            (p.new_card.command, card),
            (p.new_signature.command, signature),
        ];
        let mut account = Account::default();
        for (id, message) in &edits {
            assert!(!account.command(*id, message));
        }
        account.command(p.profile.command, &profile(1, "Lumine"));
        for (id, message) in &edits {
            assert!(account.command(*id, message));
            assert!(!account.command(*id, message));
        }
        let shown = account.profile.clone().unwrap();
        assert_eq!((shown.picture, shown.card), (7300, 210301));
        assert_eq!(shown.signature, "Ad astra");
        assert_eq!(shown.nickname, "Lumine");
        // The signature is erased.
        assert!(account.command(p.new_signature.command, &[]));
        assert_eq!(account.profile.unwrap().signature, "");
    }

    #[test]
    fn tells_how_much_of_an_area_is_explored() {
        let p = protocol::current();
        let points = |points| {
            [
                bytes(p.exploration.areas, &[1, 2]),
                bytes(p.exploration.points, &[points, 73]),
            ]
            .concat()
        };
        let mut account = Account::default();
        assert_eq!(account.explored(1), None);
        assert!(account.command(p.exploration.command, &points(27)));
        assert_eq!(account.explored(1), Some(0.098));
        assert_eq!(account.explored(2), Some(0.5));
        assert_eq!(account.explored(3), Some(0.0));
        // The Golden Apple Archipelago has no progress.
        assert_eq!(account.explored(100), None);
        // Sent again later on.
        assert!(account.command(p.exploration.command, &points(100)));
        assert_eq!(account.explored(1), Some(0.366));
    }

    #[test]
    fn keeps_the_quests_finished() {
        let p = protocol::current();
        let quest = |id, finished: bool| {
            let done = if finished {
                int(p.quest.finished, 1)
            } else {
                Vec::new()
            };
            [int(p.quest.id, id), done].concat()
        };
        let mut account = Account::default();
        let list = [quest(351, true), quest(360, false)];
        let list = list.map(|quest| bytes(p.quests.entry, &quest)).concat();
        assert!(account.command(p.quests.command, &list));
        assert_eq!(account.quests, [351].into());
        assert_eq!(account.open_quests, [360].into());
        // Received, then finished.
        let update = |finished| bytes(p.quest_update.entry, &quest(360, finished));
        assert!(!account.command(p.quest_update.command, &update(false)));
        assert!(account.command(p.quest_update.command, &update(true)));
        assert!(account.open_quests.is_empty());
        // The next list can leave one out.
        let list = bytes(p.quests.entry, &quest(360, true));
        assert!(!account.command(p.quests.command, &list));
        let mut again = Account::default();
        again.command(p.quests.command, &list);
        again.complete(account);
        assert_eq!(again.quests, [351, 360].into());
    }

    #[test]
    fn follows_the_steps_of_quests() {
        let p = protocol::current();
        let step = |id, state| [int(p.quest_step.id, id), int(p.quest_step.state, state)].concat();
        let mut account = Account::default();
        let list = [step(7320307, 2), step(7320301, 1)];
        let list = list.map(|step| bytes(p.quest_steps.entry, &step)).concat();
        assert!(account.command(p.quest_steps.command, &list));
        assert_eq!(account.quest_steps, [7320307].into());
        for (id, state) in [(7320307, 3), (7320301, 2)] {
            let update = bytes(p.quest_step_update.entry, &step(id, state));
            assert!(account.command(p.quest_step_update.command, &update));
        }
        assert_eq!(account.quest_steps, [7320301].into());
    }

    #[test]
    fn keeps_the_teleport_points_unlocked() {
        let p = protocol::current();
        let points = |p: &protocol::Unlocked, points: &[u8]| {
            [int(p.scene, 3), bytes(p.points, points)].concat()
        };
        let mut account = Account::default();
        assert!(account.command(p.unlocked.command, &points(&p.unlocked, &[7, 4])));
        assert!(!account.command(p.unlocked.command, &points(&p.unlocked, &[7])));
        let new = &p.newly_unlocked;
        assert!(account.command(new.command, &points(new, &[7, 6])));
        assert!(!account.command(new.command, &int(new.scene, 5)));
        let mut again = Account::default();
        again.complete(account);
        assert_eq!(again.unlocked[&3], [4, 6, 7].into());
        assert_eq!(again.unlocked.len(), 1);
        assert!(again.unlocked(5).is_some_and(BTreeSet::is_empty));
        assert!(Account::default().unlocked(3).is_none());
    }

    #[test]
    fn follows_achievements_and_exports_the_finished_ones() {
        let p = protocol::current();
        let entry = |id, status, current| {
            [
                int(p.achievement.id, id),
                int(p.achievement.status, status),
                int(p.achievement.progress, current),
            ]
            .concat()
        };
        let all = [entry(80002, 3, 5), entry(80001, 1, 4)].map(|e| bytes(p.achievements.entry, &e));
        let mut account = Account::default();
        assert!(account.command(p.achievements.command, &all.concat()));
        assert_eq!(account.stardb(), r#"{"gi_achievements":[80002]}"#);
        let update = bytes(p.achievements_update.entry, &entry(80001, 2, 5));
        assert!(account.command(p.achievements_update.command, &update));
        assert!(!account.command(p.achievements_update.command, &update));
        assert_eq!(account.stardb(), r#"{"gi_achievements":[80001,80002]}"#);
    }

    #[test]
    fn exports_the_achievements_in_uiaf() {
        let progress = |status: u8, at, current| Progress {
            done: status >= 2,
            rewarded: Some(status >= 3),
            at,
            current,
        };
        let account = Account {
            achievements: HashMap::from([
                (80004, progress(1, None, 0)),
                (80003, progress(2, None, 1)),
                (80002, progress(3, Some(1_700_000_000), 5)),
                (80001, progress(1, None, 4)),
            ]),
            ..Account::default()
        };
        let file: serde_json::Value = serde_json::from_str(&account.uiaf(1_800_000_000)).unwrap();
        assert_eq!(file["info"]["uiaf_version"], "v1.1");
        assert_eq!(file["info"]["export_timestamp"], 1_800_000_000);
        let expected = serde_json::json!([
            { "id": 80001, "current": 4, "status": 1, "timestamp": 0 },
            { "id": 80002, "current": 5, "status": 3, "timestamp": 1_700_000_000 },
            { "id": 80003, "current": 1, "status": 2, "timestamp": 253_402_271_999_i64 },
        ]);
        assert_eq!(file["list"], expected);
    }

    #[test]
    fn reads_the_progress_saved_before_rewards_were_told_apart() {
        let saved = r#"{"done":true,"at":1700000000,"current":5}"#;
        let progress: Progress = serde_json::from_str(saved).unwrap();
        assert!(progress.done && progress.rewarded.is_none());
        let mut account = Account {
            achievements: HashMap::from([(80001, progress)]),
            ..Account::default()
        };
        assert!(!account.knows_rewards());
        assert!(account.uiaf(0).contains(r#""status":2"#));
        // The whole list arrives.
        let p = protocol::current();
        let entry = [int(p.achievement.id, 80001), int(p.achievement.status, 3)].concat();
        account.command(p.achievements.command, &bytes(p.achievements.entry, &entry));
        assert!(account.knows_rewards());
        assert!(account.uiaf(0).contains(r#""status":3"#));
    }
}
