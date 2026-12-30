//! The player's profile and achievement progress.

pub mod achievements;
pub mod exploration;
pub mod gear;
pub mod materials;
mod packets;
pub mod planner;
pub mod quests;
pub mod roster;
pub mod sessions;
#[cfg(test)]
mod tests;
pub mod upcoming;
pub mod wiki;

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::account::exploration::AREAS;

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
}
