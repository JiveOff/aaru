//! Liste des succès du jeu, depuis `data/achievements.json`.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::Result;
use serde::Deserialize;

use crate::lang::Lang;

#[derive(Deserialize)]
pub struct Table {
    /// Catégories, dans l'ordre du jeu.
    pub goals: Vec<Goal>,
    pub achievements: Vec<Achievement>,
}

#[derive(Deserialize)]
pub struct Goal {
    pub id: u64,
}

#[derive(Deserialize)]
pub struct Achievement {
    pub id: u64,
    pub goal: u64,
    /// Nombre à atteindre.
    pub progress: u64,
    pub primogems: u64,
}

pub static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/achievements.json")).expect("data/achievements.json")
});

#[derive(Default, Deserialize)]
pub struct Texts {
    goals: HashMap<u64, String>,
    /// Titre et description.
    achievements: HashMap<u64, (String, String)>,
}

impl Texts {
    pub fn load(lang: Lang) -> Result<Self> {
        Ok(serde_json::from_str(match lang {
            Lang::English => include_str!("../data/en/achievements.json"),
            Lang::French => include_str!("../data/fr/achievements.json"),
        })?)
    }

    pub fn goal(&self, id: u64) -> &str {
        self.goals.get(&id).map_or("", String::as_str)
    }

    pub fn title(&self, id: u64) -> &str {
        self.achievements.get(&id).map_or("", |a| &a.0)
    }

    pub fn description(&self, id: u64) -> &str {
        self.achievements.get(&id).map_or("", |a| &a.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_achievement_has_a_name_and_a_category() {
        for lang in Lang::ALL {
            let texts = Texts::load(lang).unwrap();
            assert!(TABLE.goals.iter().all(|g| !texts.goal(g.id).is_empty()));
            for a in &TABLE.achievements {
                assert!(!texts.title(a.id).is_empty(), "{}", a.id);
                assert!(TABLE.goals.iter().any(|g| g.id == a.goal), "{}", a.id);
            }
        }
    }
}
