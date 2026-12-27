//! Noms des personnages, des ennemis et de l'équipement, depuis `data/<langue>/names.toml`.

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::lang::Lang;

#[derive(Deserialize)]
struct File {
    personnages: HashMap<String, String>,
    ennemis: HashMap<String, String>,
    armes: HashMap<String, String>,
    ensembles: HashMap<String, String>,
}

#[derive(Default)]
pub struct Names {
    avatars: HashMap<u64, String>,
    monsters: HashMap<u64, String>,
    weapons: HashMap<u64, String>,
    sets: HashMap<u64, String>,
    lang: Lang,
}

impl Names {
    pub fn load(lang: Lang) -> Result<Self> {
        let text = match lang {
            Lang::English => include_str!("../data/en/names.toml"),
            Lang::French => include_str!("../data/fr/names.toml"),
        };
        let file: File =
            toml::from_str(text).with_context(|| format!("data/{}/names.toml", lang.code()))?;
        Ok(Self {
            avatars: by_id(file.personnages)?,
            monsters: by_id(file.ennemis)?,
            weapons: by_id(file.armes)?,
            sets: by_id(file.ensembles)?,
            lang,
        })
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

    /// Ensemble d'artefacts.
    pub fn set(&self, id: u64) -> String {
        self.sets
            .get(&id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }

    pub fn monster(&self, id: u64) -> String {
        let name = self.monsters.get(&id).cloned();
        name.unwrap_or_else(|| match self.lang {
            Lang::English => format!("Enemy {id}"),
            Lang::French => format!("Ennemi {id}"),
        })
    }
}

fn by_id(table: HashMap<String, String>) -> Result<HashMap<u64, String>> {
    table
        .into_iter()
        .map(|(id, name)| Ok((id.parse().with_context(|| format!("ID {id}"))?, name)))
        .collect()
}
