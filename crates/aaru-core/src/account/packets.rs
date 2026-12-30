//! What the game says of the account.

use std::collections::HashMap;

use super::{Account, Profile, Progress};
use crate::protocol;
use crate::protocol::Command;
use crate::protocol::tree::{Message, Value};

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

    /// The player who has just logged in is known without their profile.
    pub fn recognize(&mut self, uid: u64) {
        self.uid = Some(uid);
    }

    pub(super) fn profile(&mut self, message: Message) -> bool {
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

pub(super) fn entries(message: Message, field: u32) -> impl Iterator<Item = (u64, Progress)> {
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

pub(super) fn text(message: Message, field: u32) -> Option<String> {
    message.fields().find_map(|(f, value)| match value {
        Value::Bytes(bytes) if f == field => Some(std::str::from_utf8(bytes).ok()?.to_owned()),
        _ => None,
    })
}
