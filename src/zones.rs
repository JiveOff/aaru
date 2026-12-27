//! Noms des zones, lus dans `data/zones.toml`.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

/// Affiché quand la zone n'est pas dans la table.
pub const UNKNOWN_REGION: &str = "Teyvat";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zones {
    scenes: HashMap<String, String>,
    zones: HashMap<String, Zone>,
    sous_zones: HashMap<String, String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub region: String,
    pub nom: String,
}

impl Zones {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).with_context(|| path.display().to_string())?;
        toml::from_str(&text).with_context(|| format!("{} est mal formé", path.display()))
    }

    /// Nom fixe d'une scène (Sérénithéière), qui passe avant la zone.
    pub fn scene(&self, scene_id: u64) -> Option<&str> {
        self.scenes.get(&scene_id.to_string()).map(String::as_str)
    }

    /// `area_id` reçu avec `area_type` = 1.
    pub fn zone(&self, area_id: u64) -> Option<&Zone> {
        self.zones.get(&area_id.to_string())
    }

    /// `area_id` reçu avec `area_type` = 2.
    pub fn subzone(&self, area_id: u64) -> Option<&str> {
        self.sous_zones
            .get(&area_id.to_string())
            .map(String::as_str)
    }
}
