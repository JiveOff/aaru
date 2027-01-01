//! What the checks read of a file. Anything else is ignored, as the format asks.

use serde::Deserialize;

pub const VERSION: u32 = 1;
/// Another player's character.
pub const ALLY: &str = "ally";

#[derive(Debug, Deserialize)]
pub struct File {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) team: Vec<Member>,
    pub(crate) enemies: Vec<Enemy>,
    pub(crate) build: Option<Build>,
    pub(crate) events: Vec<Event>,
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
    Buff(Buff),
    Press {
        by: String,
    },
    Move {
        by: String,
    },
    Swap {
        to: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Blow {
    pub from: Option<String>,
    pub to: String,
    pub damage: f64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Level {
    pub of: String,
    pub value: f64,
    pub max: Option<f64>,
    pub change: Option<f64>,
    pub cause: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Buff {
    pub until: Option<i64>,
    pub from: Option<String>,
    pub to: String,
    pub origin: Option<String>,
    pub origin_id: Option<u64>,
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
