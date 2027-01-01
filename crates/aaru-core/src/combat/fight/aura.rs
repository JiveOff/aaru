//! What is left of the elements on the enemies.

use serde::{Deserialize, Serialize};

use super::EntityId;

/// An element, or what a reaction leaves, that an enemy keeps for a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Aura {
    Pyro,
    Hydro,
    Cryo,
    Electro,
    Dendro,
    Quicken,
    Frozen,
    Burning,
    /// The Dendro that a Burning enemy uses up.
    BurningFuel,
}

impl Aura {
    pub fn key(self) -> &'static str {
        match self {
            Self::Pyro => "pyro",
            Self::Hydro => "hydro",
            Self::Cryo => "cryo",
            Self::Electro => "electro",
            Self::Dendro => "dendro",
            Self::Quicken => "quicken",
            Self::Frozen => "frozen",
            Self::Burning => "burning",
            Self::BurningFuel => "burning_fuel",
        }
    }
}

/// How much of an aura there is from now on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuraLevel {
    pub at: i64,
    pub target: EntityId,
    pub aura: Aura,
    /// In U, as players count: 1U of an element leaves 0.8. Zero once it is gone.
    pub left: f32,
    /// What goes away each second, in U.
    pub rate: f32,
}
