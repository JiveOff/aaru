//! Zone names, read from `data/<language>/zones.toml`.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

use crate::lang::Lang;

/// Shown when the zone is not in the table.
pub const UNKNOWN_REGION: &str = "Teyvat";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zones {
    #[serde(skip)]
    pub lang: Lang,
    /// Shown in a domain.
    dungeon: String,
    scenes: HashMap<String, String>,
    zones: HashMap<String, Zone>,
    subzones: HashMap<String, String>,
    images: HashMap<String, String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub region: String,
    pub name: String,
}

impl Zones {
    /// The project's table, embedded in the program.
    pub fn project(lang: Lang) -> Result<Self> {
        let zones: Self = toml::from_str(match lang {
            Lang::English => include_str!("../data/en/zones.toml"),
            Lang::French => include_str!("../data/fr/zones.toml"),
        })?;
        Ok(Self { lang, ..zones })
    }

    pub fn dungeon(&self) -> &str {
        &self.dungeon
    }

    /// Fixed name of a scene (Serenitea Pot), which takes precedence over the zone.
    pub fn scene(&self, scene_id: u64) -> Option<&str> {
        self.scenes.get(&scene_id.to_string()).map(String::as_str)
    }

    /// `area_id` received with `area_type` = 1.
    pub fn zone(&self, area_id: u64) -> Option<&Zone> {
        self.zones.get(&area_id.to_string())
    }

    /// https link to a region's image, or its name in the Discord application.
    pub fn image(&self, region: &str) -> Option<&str> {
        self.images.get(region).map(String::as_str)
    }

    /// `area_id` received with `area_type` = 2.
    pub fn subzone(&self, area_id: u64) -> Option<&str> {
        self.subzones.get(&area_id.to_string()).map(String::as_str)
    }
}

/// Logs an ID missing from the table, to complete `data/<language>/zones.toml` later.
pub fn log_unknown(path: &Path, what: &str) -> std::io::Result<()> {
    use std::io::Write;

    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    writeln!(file, "{now} {what}")
}
