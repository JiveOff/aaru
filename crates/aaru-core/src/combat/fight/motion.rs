//! Distances, and time that does not count.

use serde::{Deserialize, Serialize};

/// How far a character is from the nearest enemy.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Distance {
    pub at: i64,
    pub avatar: u64,
    pub meters: f32,
}

/// How a character moves, as the game tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gait {
    Still,
    Walk,
    Run,
    Sprint,
    /// Only its start: another one follows.
    Dash,
    Jump,
    /// In an animation: an attack, a skill, or what they do when left alone.
    Busy,
    /// Falling, swimming, arriving on the field…
    Other,
}

/// The way a character moves from this moment on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Motion {
    pub at: i64,
    pub avatar: u64,
    pub gait: Gait,
}

/// The timer of a DPS test in the Miliastra Wonderland, which starts before the first
/// hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    /// Unix milliseconds.
    pub start: i64,
    /// `None` while it runs.
    pub stop: Option<Stop>,
    /// Last time it was seen running, hits or not.
    #[serde(skip)]
    pub now: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    /// Time counted by the game, in milliseconds.
    pub elapsed: i64,
    /// Last hit the game counted.
    pub last_hit: i64,
}

impl Timer {
    pub(in crate::combat) fn new(start: i64) -> Self {
        Self {
            start,
            stop: None,
            now: None,
        }
    }
}

/// What the figures on display count, as chosen in the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// What the enemies' shields took.
    pub shields: bool,
    /// The game's timer, for the fights that have one.
    pub timer: bool,
}
