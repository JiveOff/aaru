//! Spiral Abyss, Imaginarium Theater, Stygian Onslaught and Miliastra Wonderland,
//! from `data/endgame.json`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::lang::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Endgame {
    Abyss {
        floor: u8,
        chamber: u8,
    },
    Theater,
    /// `None` in the waiting room, until the boss appears.
    Stygian(Option<Stygian>),
    /// Lobby or stage: the players' own stages, such as the DPS tests.
    Wonderland,
}

/// Folder of the modes' emblems.
pub const MODES: &str = "modes";

impl Endgame {
    /// Name of its emblem in `MODES`, for the modes that have no other picture.
    pub fn emblem(&self) -> Option<&'static str> {
        match self {
            Self::Abyss { .. } => Some("abyss"),
            Self::Theater => Some("theater"),
            Self::Stygian(_) | Self::Wonderland => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stygian {
    /// From 1 to 6.
    pub difficulty: Option<u8>,
    /// From 1 to 3.
    pub battle: Option<u8>,
    /// Key in `Table::bosses`.
    pub boss: u64,
}

#[derive(Deserialize)]
pub struct Table {
    /// Scene -> floor and chamber.
    abyss: HashMap<u64, (u8, u8)>,
    theater: Vec<u64>,
    stygian: Vec<u64>,
    levels: Vec<u64>,
    seasons: Vec<Season>,
    bosses: HashMap<u64, Boss>,
}

#[derive(Deserialize)]
struct Season {
    start: String,
    /// In battle order; 0: unknown.
    bosses: Vec<u64>,
}

#[derive(Deserialize)]
struct Boss {
    icon: String,
    monsters: Vec<u64>,
}

/// Today's date, as in `Season::start`.
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/endgame.json")).expect("data/endgame.json")
});

impl Table {
    pub fn scene(&self, scene: u64) -> Option<Endgame> {
        if let Some(&(floor, chamber)) = self.abyss.get(&scene) {
            Some(Endgame::Abyss { floor, chamber })
        } else if self.theater.contains(&scene) {
            Some(Endgame::Theater)
        } else {
            self.stygian
                .contains(&scene)
                .then_some(Endgame::Stygian(None))
        }
    }

    /// `today`: YYYY-MM-DD. `None` if this monster is not a Stygian boss.
    pub fn stygian(&self, monster: u64, level: Option<u64>, today: &str) -> Option<Stygian> {
        let (&boss, _) = self
            .bosses
            .iter()
            .find(|(_, boss)| boss.monsters.contains(&monster))?;
        let rank = |i: usize| u8::try_from(i + 1).ok();
        // A boss returns from one season to another, not always in the same slot.
        let battle = self
            .seasons
            .iter()
            .rev()
            .filter(|season| season.start.as_str() <= today)
            .find_map(|season| season.bosses.iter().position(|b| *b == boss));
        let difficulty = self.levels.iter().position(|l| Some(*l) == level);
        Some(Stygian {
            difficulty: difficulty.and_then(rank),
            battle: battle.and_then(rank),
            boss,
        })
    }

    fn season(&self, today: &str) -> Option<&Season> {
        let mut seasons = self.seasons.iter().rev();
        seasons.find(|season| season.start.as_str() <= today)
    }

    /// Number and boss of each battle in the current season.
    pub fn battles(&self, today: &str) -> Vec<(u8, u64)> {
        let bosses = self.season(today).map_or(&[][..], |s| &s.bosses);
        (1..)
            .zip(bosses.iter().copied())
            .filter(|(_, boss)| *boss != 0)
            .collect()
    }

    pub fn monsters(&self, boss: u64) -> &[u64] {
        self.bosses.get(&boss).map_or(&[], |b| &b.monsters)
    }

    pub fn image(&self, boss: u64) -> Option<String> {
        let icon = &self.bosses.get(&boss)?.icon;
        Some(format!("https://gi.yatta.moe/assets/UI/monster/{icon}.png"))
    }
}

#[derive(Deserialize)]
pub struct Texts {
    abyss: String,
    theater: String,
    stygian: String,
    wonderland: String,
    pub lobby: String,
    chamber: String,
    battle: String,
    difficulties: Vec<String>,
    seasons: HashMap<String, String>,
    bosses: HashMap<u64, String>,
}

/// The Wonderland Cosmosphere, the item that opens the Miliastra Wonderland.
pub const WONDERLAND_KEY: u64 = 121234;

pub fn wonderland_image() -> String {
    format!("https://gi.yatta.moe/assets/UI/UI_ItemIcon_{WONDERLAND_KEY}.png")
}

static ENGLISH: LazyLock<Texts> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/en/endgame.json"))
        .expect("data/en/endgame.json")
});
static FRENCH: LazyLock<Texts> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/fr/endgame.json"))
        .expect("data/fr/endgame.json")
});

pub fn texts(lang: Lang) -> &'static Texts {
    match lang {
        Lang::English => &ENGLISH,
        Lang::French => &FRENCH,
    }
}

impl Texts {
    pub fn boss(&self, boss: u64) -> &str {
        self.bosses.get(&boss).map_or("", String::as_str)
    }

    pub fn season(&self, today: &str) -> Option<&str> {
        let start = &TABLE.season(today)?.start;
        self.seasons.get(start).map(String::as_str)
    }

    fn mode(&self, at: &Endgame) -> &str {
        match at {
            Endgame::Abyss { .. } => &self.abyss,
            Endgame::Theater => &self.theater,
            Endgame::Stygian(_) => &self.stygian,
            Endgame::Wonderland => &self.wonderland,
        }
    }

    pub fn difficulty(&self, stygian: &Stygian) -> Option<&str> {
        let index = usize::from(stygian.difficulty?).checked_sub(1)?;
        self.difficulties.get(index).map(String::as_str)
    }

    pub fn battle(&self, number: u8) -> String {
        self.battle.replace("{0}", &number.to_string())
    }

    fn chamber(&self, floor: u8, chamber: u8) -> String {
        self.chamber
            .replace("{0}", &floor.to_string())
            .replace("{1}", &chamber.to_string())
    }

    /// "Stygian Onslaught · Fearless · Battle 1", "Spiral Abyss".
    pub fn title(&self, at: &Endgame) -> String {
        let mut parts = vec![self.mode(at).to_owned()];
        if let Endgame::Stygian(Some(stygian)) = at {
            parts.extend(self.difficulty(stygian).map(str::to_owned));
            parts.extend(stygian.battle.map(|n| self.battle(n)));
        }
        parts.join(" · ")
    }

    pub fn detail(&self, at: &Endgame) -> Option<String> {
        match at {
            Endgame::Abyss { floor, chamber } => Some(self.chamber(*floor, *chamber)),
            Endgame::Theater | Endgame::Stygian(None) | Endgame::Wonderland => None,
            Endgame::Stygian(Some(stygian)) => Some(self.boss(stygian.boss).to_owned()),
        }
    }

    /// For a list row: "Fearless", "Floor 12 Chamber 3".
    pub fn short(&self, at: &Endgame) -> String {
        match at {
            Endgame::Abyss { floor, chamber } => self.chamber(*floor, *chamber),
            Endgame::Stygian(Some(stygian)) => {
                self.difficulty(stygian).unwrap_or(&self.stygian).to_owned()
            }
            _ => self.mode(at).to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battle_follows_the_season() {
        // The Guardian Blade: battle 3 in October, 2 in December.
        let battle = |today| TABLE.stygian(25135207, Some(105), today).unwrap().battle;
        assert_eq!(battle("2026-10-15"), Some(3));
        assert_eq!(battle("2026-12-27"), Some(2));
        let numbers = TABLE.battles("2026-12-27");
        assert_eq!(numbers.iter().map(|b| b.0).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(
            texts(Lang::French).season("2026-12-27"),
            Some("Choc de givre")
        );
        assert_eq!(TABLE.stygian(20011001, Some(105), "2026-12-27"), None);
    }

    #[test]
    fn every_language_names_everything() {
        for lang in Lang::ALL {
            let texts = texts(lang);
            assert_eq!(texts.difficulties.len(), TABLE.levels.len());
            assert!(TABLE.bosses.keys().all(|b| !texts.boss(*b).is_empty()));
        }
        let floor = TABLE.scene(33922).unwrap();
        assert_eq!(
            texts(Lang::French).detail(&floor).unwrap(),
            "Étage 12 - Salle 3"
        );
    }
}
