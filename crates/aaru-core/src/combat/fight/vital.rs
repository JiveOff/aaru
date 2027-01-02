//! HP, energy and Bond of Life.

use serde::{Deserialize, Serialize};

use super::EntityId;
use super::hit::{Element, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Gauge {
    Hp,
    Energy,
    /// What Skirk and Mavuika use instead of energy, see `Special`.
    Special,
    /// Bond of Life, in HP. Without a maximum, and only in `Fight::bonds`.
    Bond,
}

/// What a character's burst uses instead of energy. Its maximum is in `Vital`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Special {
    /// As in the fight format.
    pub key: &'static str,
    /// The burst can be used from this amount, and takes everything.
    pub needed: u32,
}

impl Special {
    /// From the game's data, where no other character has one in 7.3
    /// (`SPECIAL_ENERGY_*` in `AvatarSkillExcelConfigData`).
    pub fn of(avatar: u64) -> Option<Self> {
        let (key, needed) = match avatar {
            10_000_106 => ("fighting_spirit", 100),
            10_000_114 => ("serpents_subtlety", 50),
            _ => return None,
        };
        Some(Self { key, needed })
    }
}

/// HP or energy of a character, HP of an enemy, each time it changes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vital {
    pub at: i64,
    pub entity: EntityId,
    pub gauge: Gauge,
    pub value: f32,
    pub max: Option<f32>,
    /// What was really gained or lost, when the game says it. Zero for energy that a full
    /// character could not take: the value is then the same as before.
    #[serde(default)]
    pub change: Option<f32>,
    #[serde(default)]
    pub cause: Option<Cause>,
    /// Whose particle it was, a character or an enemy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maker: Option<EntityId>,
}

/// A shield of the team.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shield {
    pub at: i64,
    pub end: Option<i64>,
    pub source: Source,
    /// The only character it protects, or `None` if it is whoever is on the field.
    pub target: Option<EntityId>,
    /// Hash of the effect that puts it.
    pub ability: u64,
}

/// A particle or an orb, from the moment it is there to pick up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Particle {
    pub at: i64,
    pub what: Cause,
    /// Who made it, or the enemy that dropped it.
    pub source: Source,
    pub maker: Option<EntityId>,
    /// Hash of the effect that made it.
    pub ability: Option<u64>,
    pub taken: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    Burst,
    /// Energy given by a talent, without a particle.
    Talent,
    /// `None`: without an element.
    Particle(Option<Element>),
    /// Worth three particles.
    Orb(Option<Element>),
    /// HP given by an effect, whose is in `Fight::heals`, or by food.
    Healing,
    Drain,
    Fall,
    Statue,
    /// A Bond of Life that is all paid.
    Paid,
}

impl Cause {
    /// The game's numbers for what is picked up, the same in every version.
    pub(in crate::combat) fn item(id: u64) -> Option<Self> {
        let element = |rank| {
            Some(match rank {
                0 => Some(Element::Pyro),
                1 => Some(Element::Hydro),
                2 => Some(Element::Dendro),
                3 => Some(Element::Electro),
                4 => Some(Element::Anemo),
                5 => Some(Element::Cryo),
                6 => Some(Element::Geo),
                7 => None,
                _ => return None,
            })
        };
        match id {
            2001..=2008 => element(id - 2001).map(Self::Orb),
            2017..=2024 => element(id - 2017).map(Self::Particle),
            _ => None,
        }
    }
}
