//! What the game's data says of characters and gear: `data/damage.json`, made by
//! `tools/build_damage.py`. Stats have the names of the GOOD format.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use serde::Deserialize;

use crate::file::Change;

pub(crate) type Stats = HashMap<String, f64>;
/// In reverse Polish notation.
pub(crate) type Formula = Vec<Token>;

#[derive(Debug, Deserialize)]
pub struct Tables {
    /// How each kind of stat grows, by level.
    curves: HashMap<String, Vec<f64>>,
    pub(crate) characters: HashMap<String, Character>,
    /// By the hash of their name.
    pub(crate) abilities: HashMap<u64, Effect>,
    /// What projectiles and summons do, by their number.
    pub(crate) gadgets: HashMap<u64, Vec<u64>>,
    /// The stats that effects give as a share of another: some formulas leave them out.
    #[serde(default)]
    pub(crate) extra: HashMap<u64, Vec<String>>,
    /// The effects on a resistance that the hit that brings them has too.
    #[serde(default)]
    pub(crate) at_once: Vec<u64>,
    /// Effects whose bonus to any damage is one of the stats that some attacks keep.
    #[serde(default)]
    pub(crate) damage_stats: HashSet<u64>,
    /// Effects for a number of hits that each holder counts for themselves.
    #[serde(default)]
    pub(crate) counted_alone: HashSet<u64>,
    /// Which attacks the bonuses of an effect are for, by stat: one of these. Only when a file
    /// does not tell it all.
    #[serde(default)]
    pub(crate) limits: HashMap<u64, HashMap<String, Vec<Limit>>>,
    pub(crate) weapons: HashMap<String, Weapon>,
    /// What two pieces give.
    pub(crate) sets: HashMap<String, Stats>,
    /// The effects that sets give for good, by number of pieces.
    #[serde(default)]
    pub(crate) set_effects: HashMap<String, HashMap<usize, Always>>,
    /// The damage of reactions, by level of the character.
    #[serde(default)]
    pub(crate) reaction_levels: Vec<f64>,
    /// What the blessing of a place deals: how many times the amount of `enemy_levels` for the
    /// level of the enemy.
    #[serde(default)]
    pub(crate) places: HashMap<u64, Vec<f64>>,
    #[serde(default)]
    pub(crate) enemy_levels: Vec<f64>,
    #[serde(default)]
    pub(crate) cooldowns: Cooldowns,
    /// The main stat of an artifact, by stars, stat and level.
    artifacts: HashMap<u32, HashMap<String, Vec<f64>>>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Cooldowns {
    pub talents: HashMap<u64, Cooldown>,
    /// Who can shorten those of the whole team, by kind of talent.
    pub anyone: HashMap<String, Vec<(String, u32)>>,
    /// The weapons and the sets that shorten the skill of who wears them.
    #[serde(default)]
    pub gear: HashSet<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Cooldown {
    /// `skill` or `burst`.
    pub kind: String,
    pub seconds: f64,
    #[serde(default = "one")]
    pub charges: u32,
    /// What shortens every cooldown does not count.
    #[serde(default)]
    pub fixed: bool,
    /// Who can shorten it, with the constellation that it takes.
    #[serde(default)]
    pub shortened: Vec<(String, u32)>,
}

fn one() -> u32 {
    1
}

/// At level 1, with its curve.
type Growth = HashMap<String, (f64, String)>;

#[derive(Debug, Deserialize)]
pub(crate) struct Character {
    pub element: Option<String>,
    stats: Growth,
    pub ascensions: Vec<Stats>,
    /// `auto`, `skill`, `burst`, `other`, then `a1`... and `c1`...
    pub talents: HashMap<String, Talent>,
    /// The talents that constellations raise.
    pub raised: HashMap<u32, String>,
    /// What their effects raise in some of their own attacks only.
    #[serde(default)]
    pub own: Vec<Raised>,
    /// Attacks made by the animation: the packets name no ability, or one that makes none.
    #[serde(default)]
    pub animated: Vec<Attack>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Raised {
    pub ability: u64,
    /// `damage`, `crit_damage` or `ignored_def`.
    pub stat: String,
    pub formula: Formula,
    /// The attacks: with one of these tags, made by one of these events, of that type.
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub events: Vec<String>,
    pub reach: Option<String>,
    /// As in `Attack`.
    #[serde(default)]
    pub needs: Vec<String>,
    /// Only for an enemy with more of its HP than this share (`true`), or less.
    pub health: Option<(bool, Formula)>,
    /// A parameter, how it compares, and with what.
    #[serde(default)]
    pub tests: Vec<(String, String, Formula)>,
    /// Nothing else is asked for.
    #[serde(default)]
    pub certain: bool,
    /// An object has it, for what it deals itself.
    #[serde(default)]
    pub alone: bool,
    /// A file has an event when its amount changes.
    #[serde(default)]
    pub told: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Talent {
    /// The numbers of each level, in the game's order.
    pub levels: Vec<Vec<f64>>,
    #[serde(default)]
    pub ascension: u32,
    #[serde(default)]
    pub constellation: u32,
    /// A quest gives it, and the file does not tell if it is done.
    #[serde(default)]
    pub quest: bool,
    /// What it adds for good to the character's own stats.
    #[serde(default)]
    pub stats: Stats,
    /// What it adds to the base of the team's Lunar and Stellar damage, by reaction.
    #[serde(default)]
    pub base: HashMap<String, Base>,
    /// What a passive talent always gives.
    pub always: Option<Always>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Base {
    /// Of its owner, such as `@atk`.
    pub stat: String,
    /// For each point of it.
    pub share: f64,
    pub most: f64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Effect {
    #[serde(default)]
    pub name: Option<String>,
    pub attacks: Vec<Attack>,
    pub params: HashMap<String, Param>,
    /// It also makes attacks that `attacks` does not have.
    #[serde(default)]
    pub left: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Limit {
    /// What a file tells of it.
    #[serde(default)]
    pub attacks: Vec<String>,
    /// The attack has one of them.
    #[serde(default)]
    pub tags: Vec<String>,
    /// The animations that make them. Files leave these out of `attacks`.
    #[serde(default)]
    pub events: Vec<String>,
    pub reach: Option<String>,
    #[serde(default)]
    pub blunt: bool,
    #[serde(default)]
    pub strong: bool,
    /// The attack also has one of them, or none.
    #[serde(default)]
    pub with: Vec<String>,
    #[serde(default)]
    pub without: Vec<String>,
    /// The amount, when it goes by a stat of who gives it: it is read at each hit.
    #[serde(default)]
    pub live: Vec<Token>,
    /// For a number of hits.
    #[serde(default)]
    pub counted: bool,
    /// Its tags are for a whole kind of attack: it can leave one out, not prove that it is for one.
    #[serde(default)]
    pub plain: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Attack {
    /// Of the talent, for buffs limited to some.
    pub kind: Option<String>,
    pub step: Option<usize>,
    /// The talents that it takes, or with a `!` those that replace it.
    #[serde(default)]
    pub needs: Vec<String>,
    /// For a skill or a burst that changes the normal and charged attacks: which one it stands for.
    #[serde(rename = "move")]
    pub stands_for: Option<String>,
    /// The game's names for it. Not known for some of the animated ones.
    #[serde(default)]
    pub tags: Vec<String>,
    /// That of the animation that makes it.
    pub event: Option<String>,
    /// It applies no element.
    #[serde(default)]
    pub weak: bool,
    #[serde(default)]
    pub blunt: bool,
    /// What it deals more with one projectile on the enemy, with two...
    #[serde(default)]
    pub volley: Vec<f64>,
    /// Nothing for the animated ones.
    pub element: Option<String>,
    /// The reaction whose damage it deals.
    pub direct: Option<String>,
    /// Its formula has a stat read before the impact. The bonuses are those of the impact.
    #[serde(default)]
    pub cached: bool,
    /// `melee`, `range`, `none` or `default`: some effects are for one only. Not known for the
    /// animated ones.
    pub reach: Option<String>,
    pub formula: Formula,
    /// Added to the character's own.
    #[serde(default)]
    pub crit_damage: Formula,
    /// The same for the damage bonuses.
    #[serde(default)]
    pub bonus: Formula,
    /// Where the parameters are, when it is not the ability of the attack.
    pub ability: Option<u64>,
    /// Flat damage that effects can add: for each ability, one of its formulas.
    #[serde(default)]
    pub added: Vec<(u64, Vec<Formula>)>,
    /// What effects can add to the reaction bonus of a Lunar or Stellar hit.
    #[serde(default)]
    pub raised: Vec<(u64, Formula)>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Param {
    pub start: Option<f64>,
    /// The character, the talent, and what it does: x (1 + first) + second.
    #[serde(default)]
    pub changes: Vec<(String, String, Option<Formula>, Option<Formula>)>,
    /// What the game can set it to during the fight, with the ability of their parameters.
    /// Nothing for a value that no list has.
    #[serde(default)]
    pub values: Vec<Option<(u64, Formula, Vec<String>)>>,
    /// The same for what grows during the fight: up to where, and by how much each time.
    #[serde(default)]
    pub counted: Vec<(u64, Formula, Vec<String>, Formula)>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum Token {
    Number(f64),
    /// `@atk` is a stat, `%2` the second number of a talent, `+` adds the last two values, and
    /// the rest are parameters.
    Name(String),
}

/// An effect of a weapon or a set that never ends.
#[derive(Debug, Deserialize)]
pub(crate) struct Always {
    pub ability: u64,
    /// By refinement. Without an amount nor a formula, the game sets it during the fight.
    pub levels: Vec<Vec<Worn>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Worn {
    #[serde(flatten)]
    pub change: Change,
    /// For an amount that follows a stat, and its limit.
    pub formula: Option<Formula>,
    pub most: Option<f64>,
    pub reach: Option<String>,
    /// The types of weapons that it needs, if not any.
    #[serde(default)]
    pub holders: Vec<String>,
    /// It depends on the enemy: nothing tells if a hit has it.
    #[serde(default)]
    pub maybe: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Weapon {
    #[serde(default, rename = "type")]
    pub kind: String,
    stats: Growth,
    pub ascensions: Vec<Stats>,
    /// What it always gives. Empty if that is nothing.
    pub refinements: Vec<Stats>,
    pub always: Option<Always>,
    /// What it strikes by itself: for each, the attack at each refinement.
    #[serde(default)]
    pub attacks: Vec<Vec<Attack>>,
}

impl Talent {
    pub fn is_open(&self, character: &crate::file::Character) -> bool {
        self.constellation <= character.constellation && self.ascension <= character.ascension
    }
}

impl Worn {
    pub fn change(&self) -> Change {
        let mut formula = self.formula.clone();
        if let (Some(formula), Some(most)) = (&mut formula, self.most) {
            formula.extend([Token::Number(most), Token::Name("min".into())]);
        }
        Change {
            formula,
            reach: self.reach.clone(),
            ..self.change.clone()
        }
    }
}

impl Tables {
    pub fn read(text: &str) -> Result<Self> {
        Ok(serde_json::from_str(text)?)
    }

    fn grown(&self, stats: &Growth, level: u32) -> Option<Stats> {
        let index = (level as usize).checked_sub(1)?;
        let grown = stats.iter().map(|(stat, (first, curve))| {
            Some((stat.clone(), first * self.curves.get(curve)?.get(index)?))
        });
        grown.collect()
    }

    pub(crate) fn character_stats(&self, character: &Character, level: u32) -> Option<Stats> {
        self.grown(&character.stats, level)
    }

    pub(crate) fn weapon_stats(&self, weapon: &Weapon, level: u32) -> Option<Stats> {
        self.grown(&weapon.stats, level)
    }

    pub(crate) fn main_stat(&self, stars: u32, stat: &str, level: u32) -> Option<f64> {
        let values = self.artifacts.get(&stars)?.get(stat)?;
        values.get(level as usize).copied()
    }
}
