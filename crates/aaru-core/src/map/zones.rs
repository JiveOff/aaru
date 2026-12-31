//! Zone names, read from `data/<language>/zones.toml`.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

use crate::account::exploration::{AREAS, Area};
use crate::ids::by_id;
use crate::lang::Lang;

/// Shown when the zone is not in the table.
pub const UNKNOWN_REGION: &str = "Teyvat";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zones {
    #[serde(skip)]
    pub lang: Lang,
    dungeon: String,
    #[serde(deserialize_with = "by_id")]
    scenes: HashMap<u64, String>,
    #[serde(deserialize_with = "by_id")]
    zones: HashMap<u64, Zone>,
    #[serde(deserialize_with = "by_id")]
    subzones: HashMap<u64, String>,
    images: HashMap<String, String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub region: String,
    pub name: String,
}

impl Zones {
    pub fn project(lang: Lang) -> Result<Self> {
        let zones: Self = toml::from_str(match lang {
            Lang::English => include_str!("../../../../data/en/zones.toml"),
            Lang::French => include_str!("../../../../data/fr/zones.toml"),
        })?;
        Ok(Self { lang, ..zones })
    }

    pub fn dungeon(&self) -> &str {
        &self.dungeon
    }

    /// Fixed name of a scene (Serenitea Pot), which takes precedence over the zone.
    pub fn scene(&self, scene_id: u64) -> Option<&str> {
        self.scenes.get(&scene_id).map(String::as_str)
    }

    /// `area_id` received with `area_type` = 1.
    pub fn zone(&self, area_id: u64) -> Option<&Zone> {
        self.zones.get(&area_id)
    }

    pub fn nation(&self, zone: &str) -> Option<&str> {
        let zone = self.zones.values().find(|z| same(&z.name, zone));
        zone.map(|z| z.region.as_str())
    }

    /// The one with this name whose exploration the game counts.
    pub fn area(&self, name: &str) -> Option<u64> {
        let named = |area: &&Area| self.zone(area.id).is_some_and(|z| same(&z.name, name));
        AREAS.iter().find(named).map(|area| area.id)
    }

    pub fn areas_of(&self, nation: &str) -> Vec<u64> {
        let inside = |area: &&Area| self.zone(area.id).is_some_and(|z| z.region == nation);
        AREAS.iter().filter(inside).map(|area| area.id).collect()
    }

    /// https link to a region's image, or its name in the Discord application.
    pub fn image(&self, region: &str) -> Option<&str> {
        self.images.get(region).map(String::as_str)
    }

    /// `area_id` received with `area_type` = 2.
    pub fn subzone(&self, area_id: u64) -> Option<&str> {
        self.subzones.get(&area_id).map(String::as_str)
    }
}

/// The official map has other spaces and capitals: "Starfell\u{a0}Valley", "Forêt de Jade".
fn same(ours: &str, theirs: &str) -> bool {
    let words =
        |name: &str| -> Vec<String> { name.split_whitespace().map(str::to_lowercase).collect() };
    words(ours) == words(theirs)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_areas_that_the_official_map_writes_its_own_way() {
        let english = Zones::project(Lang::English).unwrap();
        let french = Zones::project(Lang::French).unwrap();
        assert_eq!(english.area("Starfell\u{a0}Valley"), Some(1));
        assert_eq!(french.area("Forêt de Jade"), Some(6));
        // A place inside an area, which the game does not count apart.
        assert_eq!(english.area("Stone Gate"), None);
        let mondstadt = english.areas_of("Mondstadt");
        assert!(mondstadt.contains(&1) && !mondstadt.contains(&6));
    }
}
