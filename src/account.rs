//! Profil du joueur et avancement de ses succès.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::protocol::*;
use crate::tree::{Message, Value};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub profile: Option<Profile>,
    pub achievements: HashMap<u64, Progress>,
    /// Points par zone, voir `exploration`.
    #[serde(default)]
    pub exploration: HashMap<u64, u64>,
    /// Joueur connecté, pour ignorer le profil des autres. Jamais écrit sur le disque.
    #[serde(skip)]
    uid: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub nickname: String,
    /// Niveau d'aventure.
    pub rank: u64,
    pub signature: String,
    /// Fond choisi en jeu (« namecard »).
    pub card: u64,
    pub picture: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub done: bool,
    /// Date de réussite, en secondes Unix.
    pub at: Option<i64>,
    pub current: u64,
}

impl Account {
    /// Vrai si quelque chose a changé.
    pub fn command(&mut self, id: u16, message: &[u8]) -> bool {
        if ![
            AVATARS,
            PROFILE,
            ACHIEVEMENTS,
            ACHIEVEMENTS_UPDATE,
            EXPLORATION,
        ]
        .contains(&id)
        {
            return false;
        }
        if id == AVATARS {
            // Nouvelle connexion : le prochain profil est celui du joueur.
            self.uid = None;
            return false;
        }
        let Some(message) = Message::new(message) else {
            return false;
        };
        match id {
            PROFILE => self.profile(message),
            EXPLORATION => {
                let areas = message.ints(EXPLORATION_AREAS);
                let points = message.ints(EXPLORATION_POINTS);
                if areas.len() != points.len() {
                    return false;
                }
                let mut changed = false;
                for (area, points) in areas.into_iter().zip(points) {
                    changed |= self.exploration.insert(area, points) != Some(points);
                }
                changed
            }
            ACHIEVEMENTS => {
                let all: HashMap<_, _> = entries(message, ACHIEVEMENTS_ENTRY).collect();
                if all.is_empty() {
                    return false;
                }
                self.achievements = all;
                true
            }
            _ => {
                let before = self.achievements.len();
                let mut changed = false;
                for (id, progress) in entries(message, ACHIEVEMENTS_UPDATE_ENTRY) {
                    changed |= self.achievements.insert(id, progress) != Some(progress);
                }
                changed || self.achievements.len() != before
            }
        }
    }

    /// Vrai une fois le profil de la session en cours reçu.
    pub fn connected(&self) -> bool {
        self.uid.is_some()
    }

    /// À appeler quand le jeu est fermé.
    pub fn disconnect(&mut self) {
        self.uid = None;
    }

    pub fn done(&self, achievement: u64) -> bool {
        self.achievements.get(&achievement).is_some_and(|p| p.done)
    }

    /// Texte à coller sur stardb.gg/import.
    pub fn stardb(&self) -> String {
        let done = self.achievements.iter().filter(|(_, p)| p.done);
        let mut ids: Vec<u64> = done.map(|(id, _)| *id).collect();
        ids.sort_unstable();
        serde_json::json!({ "gi_achievements": ids }).to_string()
    }

    fn profile(&mut self, message: Message) -> bool {
        let Some(detail) = message.message(PROFILE_DETAIL) else {
            return false;
        };
        let (Some(uid), Some(nickname)) = (detail.int(PROFILE_UID), text(detail, PROFILE_NICKNAME))
        else {
            return false;
        };
        if self.uid.is_some_and(|own| own != uid) {
            return false;
        }
        let first = self.uid.replace(uid).is_none();
        let picture = detail.message(PROFILE_PICTURE);
        let profile = Profile {
            nickname,
            rank: detail.int(PROFILE_RANK).unwrap_or_default(),
            signature: text(detail, PROFILE_SIGNATURE).unwrap_or_default(),
            card: detail.int(PROFILE_CARD).unwrap_or_default(),
            picture: picture
                .and_then(|p| p.int(PROFILE_PICTURE_ID))
                .unwrap_or_default(),
        };
        let changed = self.profile.as_ref() != Some(&profile);
        self.profile = Some(profile);
        first || changed
    }
}

fn entries(message: Message, field: u32) -> impl Iterator<Item = (u64, Progress)> {
    message.messages(field).filter_map(|entry| {
        let progress = Progress {
            done: entry.int(ACHIEVEMENT_STATUS).is_some_and(|s| s >= 2),
            at: entry
                .int(ACHIEVEMENT_DATE)
                .and_then(|at| i64::try_from(at).ok()),
            current: entry.int(ACHIEVEMENT_PROGRESS).unwrap_or_default(),
        };
        Some((entry.int(ACHIEVEMENT_ID)?, progress))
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
        let detail = [
            int(PROFILE_UID, uid),
            bytes(PROFILE_NICKNAME, name.as_bytes()),
            int(PROFILE_CARD, 210294),
            bytes(PROFILE_PICTURE, &int(PROFILE_PICTURE_ID, 7101)),
        ];
        bytes(PROFILE_DETAIL, &detail.concat())
    }

    #[test]
    fn keeps_the_players_own_profile() {
        let mut account = Account::default();
        assert!(account.command(PROFILE, &profile(1, "Lumine")));
        assert!(!account.command(PROFILE, &profile(2, "Paimon")));
        let shown = account.profile.clone().unwrap();
        assert_eq!((shown.nickname.as_str(), shown.card), ("Lumine", 210294));
        assert_eq!(shown.picture, 7101);
        // Un autre compte se connecte.
        account.command(AVATARS, &[]);
        assert!(!account.connected());
        assert!(account.command(PROFILE, &profile(2, "Paimon")));
        // L'identifiant du joueur ne quitte pas la mémoire.
        assert!(!serde_json::to_string(&account).unwrap().contains("uid"));
    }

    #[test]
    fn follows_achievements_and_exports_the_finished_ones() {
        let entry = |id, status, current| {
            [
                int(ACHIEVEMENT_ID, id),
                int(ACHIEVEMENT_STATUS, status),
                int(ACHIEVEMENT_PROGRESS, current),
            ]
            .concat()
        };
        let all = [entry(80002, 3, 5), entry(80001, 1, 4)].map(|e| bytes(ACHIEVEMENTS_ENTRY, &e));
        let mut account = Account::default();
        assert!(account.command(ACHIEVEMENTS, &all.concat()));
        assert_eq!(account.stardb(), r#"{"gi_achievements":[80002]}"#);
        let update = bytes(ACHIEVEMENTS_UPDATE_ENTRY, &entry(80001, 2, 5));
        assert!(account.command(ACHIEVEMENTS_UPDATE, &update));
        assert!(!account.command(ACHIEVEMENTS_UPDATE, &update));
        assert_eq!(account.stardb(), r#"{"gi_achievements":[80001,80002]}"#);
    }
}
