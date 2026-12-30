//! Hits on enemies whose HP are locked, as a boss that changes phase: the server confirms the
//! damage, but no HP follow.

use std::collections::{HashSet, VecDeque};

use super::{Combat, EntityId, Hit, HitKey, Kind, Seen};

/// Longest seen between the HP and the copy of the hit that follows: 16 ms.
const BEFORE_MS: i64 = 20;
/// Seen: 1 ms. The rest is for a bad connection.
const AFTER_MS: i64 = 100;
/// Without an answer after this, a hit on an untouchable enemy counts all the same.
const ANSWER_MS: i64 = 1000;

#[derive(Clone, Debug, Default)]
pub(super) struct Locked {
    /// Enemies whose HP were told at least once since they appeared.
    followed: HashSet<EntityId>,
    /// HP told, that no hit explains yet.
    told: VecDeque<(i64, EntityId)>,
    /// Hits confirmed, that no HP follow yet.
    waiting: VecDeque<(i64, Seen)>,
    /// Enemies whose last answered hit took nothing.
    untouchable: HashSet<EntityId>,
    /// Hits on them, that the server has not answered yet, with what a shield absorbed.
    unsure: VecDeque<(HitKey, Hit, f32)>,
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
        if seen.damage == 0.0 && seen.absorbed == 0.0 {
            locked.untouchable.insert(id);
        } else {
            locked.untouchable.remove(&id);
        }
        if seen.damage == 0.0 {
            return;
        }
        if let Some(told) = locked.told.iter().position(|(_, told)| *told == id) {
            locked.told.remove(told);
        } else if alive && locked.followed.contains(&id) {
            locked.waiting.push_back((at, seen));
        }
    }

    /// Keeps a hit on an untouchable enemy until the server answers: counted, then taken back,
    /// it would make the fight and its DPS blink.
    pub(super) fn put_off(&mut self, key: HitKey, hit: &Hit, absorbed: f32) -> bool {
        let unsure = self.locked.untouchable.contains(&hit.target);
        if unsure {
            let hit = (key, hit.clone(), absorbed);
            self.locked.unsure.push_back(hit);
        }
        unsure
    }

    pub(super) fn answered(&mut self, seen: Seen) {
        let unsure = &mut self.locked.unsure;
        let index = unsure.iter().position(|(key, ..)| *key == seen.key);
        let Some((_, hit, _)) = index.and_then(|index| unsure.remove(index)) else {
            return;
        };
        if seen.damage > 0.0 || seen.absorbed > 0.0 {
            let damage = seen.damage;
            self.count_late(Hit { damage, ..hit }, seen.absorbed);
        }
    }

    pub(super) fn count_unanswered(&mut self, now: i64) {
        while let Some((_, hit, _)) = self.locked.unsure.front()
            && now - hit.at > ANSWER_MS
            && let Some((_, hit, absorbed)) = self.locked.unsure.pop_front()
        {
            self.count_late(hit, absorbed);
        }
    }

    /// More recent hits may already be there.
    fn count_late(&mut self, hit: Hit, absorbed: f32) {
        self.count(hit, absorbed);
        if let Some(fight) = self.fights.back_mut() {
            fight.hits.sort_by_key(|hit| hit.at);
            fight.absorbed.sort_by_key(|hit| hit.at);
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
        self.locked.untouchable.remove(&id);
    }
}
