//! What the game's data says of characters and gear: `data/damage.json`, made by
//! `tools/build_damage.py`. Stats have the names of the GOOD format.

use std::collections::HashMap;

use anyhow::Result;
use serde::Deserialize;

pub(crate) type Stats = HashMap<String, f64>;

#[derive(Debug, Deserialize)]
pub struct Tables {
    /// How each kind of stat grows, by level.
    curves: HashMap<String, Vec<f64>>,
    pub(crate) characters: HashMap<String, Character>,
    talents: HashMap<String, HashMap<String, Vec<Vec<f64>>>>,
    pub(crate) weapons: HashMap<String, Weapon>,
    /// What two pieces give.
    pub(crate) sets: HashMap<String, Stats>,
    /// The main stat of an artifact, by stars, stat and level.
    artifacts: HashMap<u32, HashMap<String, Vec<f64>>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Character {
    pub element: Option<String>,
    attack: f64,
    curve: String,
    pub ascensions: Vec<Stats>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Weapon {
    /// At level 1, with its curve.
    stats: HashMap<String, (f64, String)>,
    pub ascensions: Vec<Stats>,
    /// What it always gives. Empty if that is nothing.
    pub refinements: Vec<Stats>,
}

impl Tables {
    pub fn read(text: &str) -> Result<Self> {
        Ok(serde_json::from_str(text)?)
    }

    fn grown(&self, first: f64, curve: &str, level: u32) -> Option<f64> {
        let index = (level as usize).checked_sub(1)?;
        Some(first * self.curves.get(curve)?.get(index)?)
    }

    pub(crate) fn base_attack(&self, character: &Character, level: u32) -> Option<f64> {
        self.grown(character.attack, &character.curve, level)
    }

    pub(crate) fn weapon_stats(&self, weapon: &Weapon, level: u32) -> Option<Stats> {
        let stats = weapon.stats.iter();
        let stats = stats
            .map(|(stat, (first, curve))| Some((stat.clone(), self.grown(*first, curve, level)?)));
        stats.collect()
    }

    pub(crate) fn main_stat(&self, stars: u32, stat: &str, level: u32) -> Option<f64> {
        let values = self.artifacts.get(&stars)?.get(stat)?;
        values.get(level as usize).copied()
    }

    /// The numbers of a talent at a level, in the game's order.
    pub(crate) fn talent(&self, character: &str, talent: &str, level: u32) -> Option<&[f64]> {
        let index = (level as usize).checked_sub(1)?;
        let levels = self.talents.get(character)?.get(talent)?;
        levels.get(index).map(Vec::as_slice)
    }
}
