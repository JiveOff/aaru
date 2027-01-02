//! The shields of the team: who puts them, and what they stop.

use super::{Combat, EntityId, Hit, Shield, running, unfinished};
use crate::combat::buffs;

/// The game often puts a shield, takes it off and puts it back at once.
const BLINK_MS: i64 = 50;

impl Combat {
    pub(super) fn shield_starts(
        &mut self,
        at: i64,
        place: (EntityId, u64),
        caster: EntityId,
        effect: u64,
        step: u64,
    ) {
        let (target, _) = place;
        let Some(reach) = buffs::shield(effect, step) else {
            return;
        };
        let source = if caster == target {
            self.source(target)
        } else {
            self.origin(caster, target).0
        };
        let shield = Shield {
            at,
            end: None,
            source,
            target: (reach == buffs::Reach::Own).then_some(target),
            ability: effect,
        };
        self.shields.insert(place, shield);
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.shields.push(shield);
        }
    }

    pub(super) fn shield_ends(&mut self, at: i64, place: (EntityId, u64)) {
        let Some(shield) = self.shields.remove(&place) else {
            return;
        };
        let Some(fight) = unfinished(&mut self.fights, self.end) else {
            return;
        };
        if let Some(index) = fight.shields.iter().rposition(|s| *s == shield) {
            if at - shield.at < BLINK_MS {
                fight.shields.remove(index);
            } else {
                fight.shields[index].end = Some(at);
            }
        }
    }

    pub(super) fn is_shielded(&self, target: EntityId) -> bool {
        let covers = |s: &Shield| s.target.is_none_or(|own| own == target);
        self.shields.values().any(covers)
    }

    pub(super) fn blocked(&mut self, hit: Hit) {
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.blocked.push(hit);
        }
    }

    pub(super) fn opening_shields(&self) -> Vec<Shield> {
        let mut shields: Vec<_> = self.shields.iter().collect();
        shields.sort_by_key(|(place, shield)| (shield.at, **place));
        shields.into_iter().map(|(_, shield)| *shield).collect()
    }
}
