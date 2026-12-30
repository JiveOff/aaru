//! Names of characters, enemies and gear, from `data/<language>/names.toml`.

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::ids::by_id;
use crate::lang::Lang;
use crate::wishes;

#[derive(Default, Deserialize)]
pub struct Names {
    #[serde(rename = "characters", deserialize_with = "by_id")]
    avatars: HashMap<u64, String>,
    #[serde(rename = "enemies", deserialize_with = "by_id")]
    monsters: HashMap<u64, String>,
    #[serde(deserialize_with = "by_id")]
    weapons: HashMap<u64, String>,
    #[serde(deserialize_with = "by_id")]
    sets: HashMap<u64, String>,
    #[serde(deserialize_with = "by_id")]
    materials: HashMap<u64, String>,
    #[serde(skip)]
    lang: Lang,
}

impl Names {
    pub fn load(lang: Lang) -> Result<Self> {
        let text = match lang {
            Lang::English => include_str!("../../../data/en/names.toml"),
            Lang::French => include_str!("../../../data/fr/names.toml"),
        };
        let names: Self =
            toml::from_str(text).with_context(|| format!("data/{}/names.toml", lang.code()))?;
        Ok(Self { lang, ..names })
    }

    pub fn avatar(&self, id: u64) -> String {
        let name = self.avatars.get(&id).cloned();
        name.unwrap_or_else(|| match self.lang {
            Lang::English => format!("Character {id}"),
            Lang::French => format!("Personnage {id}"),
        })
    }

    pub fn weapon(&self, id: u64) -> String {
        self.weapons
            .get(&id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }

    /// Character or weapon, as found in the wish history.
    pub fn item(&self, id: u64) -> String {
        if wishes::is_character(id) {
            self.avatar(id)
        } else {
            self.weapon(id)
        }
    }

    /// Every character and weapon.
    pub fn items(&self) -> impl Iterator<Item = (u64, &str)> {
        let all = self.avatars.iter().chain(&self.weapons);
        all.map(|(id, name)| (*id, name.as_str()))
    }

    /// Artifact set.
    pub fn set(&self, id: u64) -> String {
        self.sets
            .get(&id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }

    /// Anything in the bag but weapons and artifacts.
    pub fn material(&self, id: u64) -> Option<&str> {
        self.materials.get(&id).map(String::as_str)
    }

    pub fn materials(&self) -> impl Iterator<Item = (u64, &str)> {
        let all = self.materials.iter();
        all.map(|(id, name)| (*id, name.as_str()))
    }

    pub fn monsters(&self) -> impl Iterator<Item = (u64, &str)> {
        let all = self.monsters.iter();
        all.map(|(id, name)| (*id, name.as_str()))
    }

    pub fn monster(&self, id: u64) -> String {
        let name = self.monsters.get(&id).cloned();
        name.unwrap_or_else(|| match self.lang {
            Lang::English => format!("Enemy {id}"),
            Lang::French => format!("Ennemi {id}"),
        })
    }
}
