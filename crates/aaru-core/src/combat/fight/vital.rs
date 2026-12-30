//! HP and energy.

use serde::{Deserialize, Serialize};

use super::EntityId;
use super::hit::Element;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Gauge {
    Hp,
    Energy,
    /// What Skirk and Mavuika use instead of energy, see `Special`.
    Special,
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
    /// After the change.
    pub value: f32,
    pub max: Option<f32>,
    /// What was really gained or lost, when the game says it. Zero for energy that a full
    /// character could not take: the value is then the same as before.
    #[serde(default)]
    pub change: Option<f32>,
    #[serde(default)]
    pub cause: Option<Cause>,
}

/// Why HP or energy changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    /// Energy spent.
    Burst,
    /// Energy given by a talent, without a particle.
    Talent,
    /// `None`: without an element.
    Particle(Option<Element>),
    /// Worth three particles.
    Orb(Option<Element>),
    /// HP given by an effect, whose is in `Fight::heals`, or by food.
    Healing,
    /// HP taken by an effect of the team, such as Furina's.
    Drain,
    /// HP lost by falling.
    Fall,
    /// HP given by a Statue of The Seven.
    Statue,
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
