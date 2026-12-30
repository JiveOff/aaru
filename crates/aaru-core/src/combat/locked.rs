//! Hits on enemies whose HP are locked, as a boss that changes phase: the server confirms the
//! damage, but no HP follow.

use std::collections::{HashSet, VecDeque};

use super::{Combat, EntityId, Kind, Seen};

/// Longest seen between the HP and the copy of the hit that follows: 16 ms.
const BEFORE_MS: i64 = 20;
/// Seen: 1 ms. The rest is for a bad connection.
const AFTER_MS: i64 = 100;

#[derive(Clone, Debug, Default)]
pub(super) struct Locked {
    /// Enemies whose HP were told at least once since they appeared.
    followed: HashSet<EntityId>,
    /// HP told, that no hit explains yet.
    told: VecDeque<(i64, EntityId)>,
    /// Hits confirmed, that no HP follow yet.
    waiting: VecDeque<(i64, Seen)>,
}

impl Combat {
    pub(super) fn hp_told(&mut self, at: i64, id: EntityId) {
        if !matches!(self.kind(id), Some(Kind::Monster(_))) {
            return;
        }
        let locked = &mut self.locked;
        locked.followed.insert(id);
        let hit = locked.waiting.iter().position(|(_, s)| s.key.target == id);
        if hit.and_then(|hit| locked.waiting.remove(hit)).is_none() {
            locked.told.push_back((at, id));
        }
    }

    pub(super) fn hit_confirmed(&mut self, at: i64, seen: Seen) {
        let id = seen.key.target;
        let alive = self.entities.get(&id).and_then(|e| e.hp) > Some(0.0);
        let locked = &mut self.locked;
        locked.told.retain(|(told, _)| at - told <= BEFORE_MS);
        if seen.damage == 0.0 {
            return;
        }
        if let Some(told) = locked.told.iter().position(|(_, told)| *told == id) {
            locked.told.remove(told);
        } else if alive && locked.followed.contains(&id) {
            locked.waiting.push_back((at, seen));
        }
    }

    /// Puts the hits that no HP followed with those of the shields.
    pub(super) fn set_locked_apart(&mut self, now: i64) {
        while let Some((at, seen)) = self.locked.waiting.front().copied()
            && now - at > AFTER_MS
        {
            self.locked.waiting.pop_front();
            for fight in self.fights.iter_mut().rev() {
                if let Some(index) = fight.hits.iter().position(|hit| seen.made(hit)) {
                    let hit = fight.hits.remove(index);
                    fight.absorbed.push(hit);
                    break;
                }
            }
        }
    }

    pub(super) fn forget_hp(&mut self, id: EntityId) {
        self.locked.followed.remove(&id);
    }
}
