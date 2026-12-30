//! A hit: who, with what, how hard.

use serde::{Deserialize, Serialize};

use super::EntityId;
use crate::combat::origins::Origin;
use crate::combat::reactions::Reaction;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// Unix milliseconds.
    pub at: i64,
    pub attacker: EntityId,
    /// The attacker, or whoever placed it.
    pub owner: EntityId,
    pub source: Source,
    /// Dealt by one of the character's summons.
    pub indirect: bool,
    pub target: EntityId,
    pub damage: f32,
    pub crit: bool,
    pub element: Element,
    pub origin: Origin,
    /// Hash of the effect's internal name, see `origins::hash`.
    pub ability: Option<u64>,
    /// Type of the summon or projectile that hit.
    pub gadget: Option<u64>,
    /// The reaction that raised its damage.
    #[serde(default)]
    pub boost: Option<Reaction>,
    /// Cryo or Frozen was already on the target.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_cryo: bool,
    /// Hash of the animation that dealt it, only when a bonus goes by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Avatar {
        entity: EntityId,
        avatar: u64,
        /// False for other players' characters.
        team: bool,
    },
    Monster(u64),
    /// An enemy hurt by its own effect, such as a broken boss shield.
    SelfInflicted,
    /// The environment, and reactions whose owner the game did not tell: it then names
    /// the world or the target itself.
    Unattributed,
}

impl Source {
    pub fn entity(self) -> Option<EntityId> {
        match self {
            Self::Avatar { entity, .. } => Some(entity),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Element {
    Physical,
    Pyro,
    Hydro,
    Dendro,
    Electro,
    Cryo,
    Anemo,
    Geo,
    Other(u64),
}

impl Element {
    pub(in crate::combat) fn new(id: u64) -> Self {
        match id {
            0 => Self::Physical,
            1 => Self::Pyro,
            2 => Self::Hydro,
            3 => Self::Dendro,
            4 => Self::Electro,
            5 => Self::Cryo,
            7 => Self::Anemo,
            8 => Self::Geo,
            other => Self::Other(other),
        }
    }

    /// "pyro", as in the data files, the images and gcsim. `None` without an element.
    pub fn key(self) -> Option<&'static str> {
        Some(match self {
            Self::Pyro => "pyro",
            Self::Hydro => "hydro",
            Self::Dendro => "dendro",
            Self::Electro => "electro",
            Self::Cryo => "cryo",
            Self::Anemo => "anemo",
            Self::Geo => "geo",
            Self::Physical | Self::Other(_) => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Move {
    /// Attack button pressed, whether or not a hit comes out.
    Press,
    /// Hit of an attack string, starting at 1.
    Normal(u8),
    Charged,
    Plunge,
    Skill,
    Burst,
    Dash,
    Jump,
}

/// What the player does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cast {
    pub at: i64,
    pub avatar: u64,
    pub kind: Move,
    /// A burst that costs energy: the press may have done nothing.
    pub paid: bool,
    /// The game's skill ID, for a button pressed.
    pub skill: Option<u64>,
    /// A skill proved to be held. Otherwise it was tapped, or it cannot be told.
    #[serde(default)]
    pub held: bool,
}

/// A reaction triggered on an enemy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Triggered {
    pub at: i64,
    pub source: Source,
    pub target: EntityId,
    pub reaction: Reaction,
}

/// An element put on an enemy, without a reaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub at: i64,
    pub source: Source,
    pub target: EntityId,
    pub element: Element,
}
