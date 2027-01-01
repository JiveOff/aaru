//! The stats of a character before any buff, from its level and what it wears.

use std::collections::HashMap;

use crate::file::{Build, Character, Weapon};
use crate::gear::before_rounding;
use crate::tables::{Stats, Tables};

/// What everyone has.
const CRIT_DAMAGE: f64 = 0.5;
/// Some characters have that much more of their base stats, in the Stygian Onslaught and in a
/// few other places. Only their highest HP tells it.
const BOOST: f64 = 0.2;

pub(super) struct Sheet<'a> {
    pub character: &'a Character,
    pub weapon: &'a Weapon,
    stats: Stats,
    worn: HashMap<&'a str, usize>,
    /// The boost is only what fits best: the file does not tell it.
    pub supposed: bool,
}

impl<'a> Sheet<'a> {
    /// `None` if something is missing or unknown.
    pub fn new(build: &'a Build, key: &str, tables: &Tables) -> Option<Self> {
        let character = build.characters.iter().find(|c| c.key == key)?;
        let weapon = build.weapons.iter().find(|w| w.location == key)?;
        let mut sheet = Self {
            character,
            weapon,
            stats: Stats::from([("critDMG_".into(), CRIT_DAMAGE), ("enerRech_".into(), 1.0)]),
            worn: HashMap::new(),
            supposed: false,
        };
        let kind = tables.characters.get(key)?;
        sheet.add_all(&tables.character_stats(kind, character.level)?);
        sheet.add_all(kind.ascensions.get(character.ascension as usize)?);
        for talent in kind.talents.values().filter(|t| t.is_open(character)) {
            sheet.add_all(&talent.stats);
        }
        let kind = tables.weapons.get(&weapon.key)?;
        sheet.add_all(&tables.weapon_stats(kind, weapon.level)?);
        sheet.add_all(kind.ascensions.get(weapon.ascension as usize)?);
        if !kind.refinements.is_empty() {
            let index = (weapon.refinement as usize).checked_sub(1)?;
            sheet.add_all(kind.refinements.get(index)?);
        }
        for artifact in build.artifacts.iter().filter(|a| a.location == key) {
            let stat = artifact.main_stat_key.as_str();
            sheet.add(
                stat,
                tables.main_stat(artifact.rarity, stat, artifact.level)?,
            );
            for sub in &artifact.substats {
                // GOOD writes 12.3 for 12.3%.
                let unit = if sub.key.ends_with('_') { 0.01 } else { 1.0 };
                sheet.add(&sub.key, before_rounding(sub, artifact.rarity) * unit);
            }
            *sheet.worn.entry(&artifact.set_key).or_default() += 1;
        }
        for (set, pieces) in sheet.worn.clone() {
            if pieces >= 2 {
                sheet.add_all(tables.sets.get(set)?);
            }
        }
        Some(sheet)
    }

    fn add(&mut self, stat: &str, value: f64) {
        *self.stats.entry(stat.into()).or_default() += value;
    }

    fn add_all(&mut self, stats: &Stats) {
        for (stat, value) in stats {
            self.add(stat, *value);
        }
    }

    /// By `1.0` to boost the base stats, `-1.0` to go back.
    pub fn boost(&mut self, by: f64) {
        for stat in ["atk_", "hp_", "def_"] {
            self.add(stat, by * BOOST);
        }
    }

    pub fn get(&self, stat: &str) -> f64 {
        self.stats.get(stat).copied().unwrap_or_default()
    }

    pub fn wears(&self, set: &str, pieces: usize) -> bool {
        self.worn.get(set).is_some_and(|worn| *worn >= pieces)
    }
}
