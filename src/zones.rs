//! Noms des zones, lus dans `data/<langue>/zones.toml`.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

use crate::lang::Lang;

/// Affiché quand la zone n'est pas dans la table.
pub const UNKNOWN_REGION: &str = "Teyvat";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zones {
    #[serde(skip)]
    pub lang: Lang,
    /// Affiché en donjon.
    donjon: String,
    scenes: HashMap<String, String>,
    zones: HashMap<String, Zone>,
    sous_zones: HashMap<String, String>,
    images: HashMap<String, String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub region: String,
    pub nom: String,
}

impl Zones {
    /// La table du projet, incluse dans le programme.
    pub fn project(lang: Lang) -> Result<Self> {
        let zones: Self = toml::from_str(match lang {
            Lang::English => include_str!("../data/en/zones.toml"),
            Lang::French => include_str!("../data/fr/zones.toml"),
        })?;
        Ok(Self { lang, ..zones })
    }

    pub fn dungeon(&self) -> &str {
        &self.donjon
    }

    /// Nom fixe d'une scène (Sérénithéière), qui passe avant la zone.
    pub fn scene(&self, scene_id: u64) -> Option<&str> {
        self.scenes.get(&scene_id.to_string()).map(String::as_str)
    }

    /// `area_id` reçu avec `area_type` = 1.
    pub fn zone(&self, area_id: u64) -> Option<&Zone> {
        self.zones.get(&area_id.to_string())
    }

    /// Lien https de l'image d'une région, ou son nom dans l'application Discord.
    pub fn image(&self, region: &str) -> Option<&str> {
        self.images.get(region).map(String::as_str)
    }

    /// `area_id` reçu avec `area_type` = 2.
    pub fn subzone(&self, area_id: u64) -> Option<&str> {
        self.sous_zones
            .get(&area_id.to_string())
            .map(String::as_str)
    }
}

/// Note un ID absent de la table, pour compléter `data/<langue>/zones.toml` plus tard.
pub fn log_unknown(path: &Path, what: &str) -> std::io::Result<()> {
    use std::io::Write;

    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    writeln!(file, "{now} {what}")
}
