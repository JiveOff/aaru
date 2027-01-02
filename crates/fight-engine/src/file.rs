//! What the checks read of a file. Anything else is ignored, as the format asks.

use std::collections::HashMap;

use crate::tables::Formula;
use serde::Deserialize;

pub const VERSION: u32 = 1;
/// Another player's character.
pub const ALLY: &str = "ally";

#[derive(Debug, Deserialize)]
pub struct File {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) mode: Option<Mode>,
    pub(crate) team: Vec<Member>,
    pub(crate) enemies: Vec<Enemy>,
    pub(crate) build: Option<Build>,
    pub(crate) events: Vec<Event>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Mode {
    #[serde(rename = "type")]
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Member {
    #[serde(rename = "ref")]
    pub name: String,
    pub key: Option<String>,
    pub special_energy: Option<Special>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Special {
    pub burst: f64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Enemy {
    #[serde(rename = "ref")]
    pub name: String,
    pub id: Option<u64>,
    pub level: Option<u32>,
    #[serde(default)]
    pub resistances: HashMap<String, f64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Event {
    pub t: i64,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum What {
    Hit(Blow),
    Absorbed(Blow),
    Hp(Level),
    Energy(Level),
    SpecialEnergy(Level),
    Bond(Level),
    Buff(Buff),
    Press {
        by: String,
        #[serde(default)]
        action: String,
        skill: Option<u64>,
    },
    Cooldown(Recharge),
    Move {
        by: String,
        #[serde(default)]
        action: String,
        step: Option<usize>,
    },
    Swap {
        to: String,
    },
    Reaction {
        from: Option<String>,
        to: Option<String>,
        reaction: Option<String>,
    },
    Application {
        from: Option<String>,
        to: String,
        #[serde(default)]
        element: String,
    },
    Heal {
        from: Option<String>,
        /// Whether or not there was room for it.
        amount: f64,
        #[serde(default)]
        food: bool,
    },
    #[serde(other)]
    Other,
}

/// A cooldown that starts, or that something else than time changes.
#[derive(Debug, Deserialize)]
pub(crate) struct Recharge {
    pub of: String,
    pub action: String,
    /// The only one that it is for.
    pub skill: Option<u64>,
    #[serde(default)]
    pub start: bool,
    #[serde(default)]
    pub reset: bool,
    pub seconds: Option<f64>,
    pub share: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Blow {
    pub from: Option<String>,
    pub to: String,
    pub damage: f64,
    pub crit: Option<bool>,
    pub element: Option<String>,
    pub origin: Option<String>,
    #[serde(flatten)]
    pub ability: Ability,
    #[serde(default)]
    pub summon: bool,
    pub gadget: Option<u64>,
    pub reaction: Option<String>,
    #[serde(default)]
    pub on_cryo: bool,
    pub action: Option<String>,
    pub step: Option<usize>,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub(crate) struct Ability {
    ability: Option<String>,
    ability_hash: Option<u64>,
}

impl Ability {
    pub fn numbered(hash: u64) -> Self {
        Self {
            ability: None,
            ability_hash: Some(hash),
        }
    }

    pub fn name(&self) -> Option<&str> {
        self.ability.as_deref()
    }

    /// The same whether the name is known or not.
    pub fn hash(&self) -> Option<u64> {
        self.ability.as_deref().map(hash).or(self.ability_hash)
    }
}

pub(crate) fn hash(name: &str) -> u64 {
    let hash = |hash: u32, byte| hash.wrapping_mul(131).wrapping_add(u32::from(byte));
    u64::from(name.bytes().fold(0, hash))
}

#[derive(Debug, Deserialize)]
pub(crate) struct Level {
    pub of: String,
    pub value: f64,
    pub max: Option<f64>,
    pub change: Option<f64>,
    pub cause: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
pub(crate) struct Buff {
    pub until: Option<i64>,
    pub from: Option<String>,
    pub to: String,
    pub origin: Option<String>,
    pub origin_id: Option<u64>,
    #[serde(flatten)]
    pub ability: Ability,
    pub on_field: Option<bool>,
    /// Not in files: how long an effect for those off the field stays once they are on it.
    #[serde(skip)]
    pub kept: i64,
    /// Nor this: only while in Nightsoul's Blessing.
    #[serde(skip)]
    pub blessed: bool,
    pub hits: Option<usize>,
    #[serde(default)]
    pub on_cryo: bool,
    pub only: Option<String>,
    #[serde(default)]
    pub stats: Vec<Change>,
}

#[derive(Default, Debug, Clone, Deserialize)]
pub(crate) struct Change {
    pub stat: String,
    pub value: Option<f64>,
    #[serde(default)]
    pub attacks: Vec<String>,
    #[serde(default)]
    pub elements: Vec<String>,
    /// Only for the damage that these reactions deal by themselves.
    #[serde(default)]
    pub reactions: Vec<String>,
    /// For an amount that follows a stat of who has the buff. Never from a file.
    #[serde(skip)]
    pub formula: Option<Formula>,
    /// The type of attacks that it is for, if not any. Never from a file.
    #[serde(skip)]
    pub reach: Option<String>,
}

/// A GOOD object.
#[derive(Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub(crate) struct Build {
    pub characters: Vec<Character>,
    pub weapons: Vec<Weapon>,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Character {
    pub key: String,
    pub level: u32,
    pub constellation: u32,
    pub ascension: u32,
    pub talent: Talents,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Talents {
    pub auto: u32,
    pub skill: u32,
    pub burst: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Weapon {
    pub key: String,
    pub level: u32,
    pub ascension: u32,
    pub refinement: u32,
    #[serde(default)]
    pub location: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Artifact {
    #[serde(default)]
    pub set_key: String,
    pub slot_key: String,
    pub level: u32,
    pub rarity: u32,
    pub main_stat_key: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub substats: Vec<Sub>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Sub {
    pub key: String,
    pub value: f64,
}
