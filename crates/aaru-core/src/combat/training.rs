//! Practising a rotation: which button comes next, and what went wrong.

mod progress;
mod rotation;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

pub use self::progress::{Past, Progress, Verdict, Wait};
use self::rotation::ROTATIONS;
pub use self::rotation::{AVAILABLE, Rotation, Step, by_id, person, playable};
use crate::combat::{Combat, Fight};

/// Later than this, in milliseconds, is worth a remark.
pub const LATE_MS: i64 = 1000;

pub fn all() -> &'static [Rotation] {
    &ROTATIONS
}

/// A training started by the player: nothing done outside it counts.
#[derive(Clone, Copy, Debug)]
pub struct Session {
    pub rotation: &'static Rotation,
    /// Unix milliseconds. No end while it lasts.
    pub start: i64,
    pub end: Option<i64>,
}

impl Session {
    pub fn new(rotation: &'static Rotation, now: i64) -> Self {
        Self {
            rotation,
            start: now,
            end: None,
        }
    }

    fn covers(&self, at: i64) -> bool {
        at >= self.start && self.end.is_none_or(|end| at <= end)
    }

    /// The part of a fight that belongs to it.
    fn part<'a>(&self, fight: Cow<'a, Fight>) -> Option<Cow<'a, Fight>> {
        let casts = &fight.casts;
        if casts.iter().all(|c| self.covers(c.at)) && fight.hits.iter().all(|h| self.covers(h.at)) {
            return (!casts.is_empty()).then_some(fight);
        }
        if !casts.iter().any(|c| self.covers(c.at)) {
            return None;
        }
        let mut fight = fight.into_owned();
        fight.casts.retain(|c| self.covers(c.at));
        fight.hits.retain(|h| self.covers(h.at));
        Some(Cow::Owned(fight))
    }

    /// What the player is doing now. Nothing once it is stopped.
    pub fn attempt<'a>(&self, combat: &'a Combat, now: i64) -> Option<Cow<'a, Fight>> {
        let attempt = combat.attempt(now).filter(|_| self.end.is_none());
        attempt.and_then(|fight| self.part(fight))
    }

    /// The last fight that is over, with the rotation's team.
    pub fn last<'a>(&self, combat: &'a Combat) -> Option<Cow<'a, Fight>> {
        let ours = combat.finished().filter(|f| self.rotation.is_for(&f.team));
        ours.map(Cow::Borrowed)
            .filter_map(|fight| self.part(fight))
            .find(|f| !f.hits.is_empty())
    }
}
