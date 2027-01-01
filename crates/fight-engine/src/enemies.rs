//! Every hit takes its damage from the enemy's HP, and nothing else does.

use std::collections::BTreeMap;

use crate::file::{File, What};
use crate::report::{Check, Problem, Topic};

/// The HP left come after the hit, and rarely just before.
const LATE_MS: i64 = 1_000;
const EARLY_MS: i64 = 100;
/// The game can send one amount for several hits. Trying every mix of more would be long.
const MIXED: usize = 10;

#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Open,
    Confirmed,
    /// The enemy had less HP than the damage, or its HP came back meanwhile.
    Excused,
}

struct Hit {
    event: usize,
    t: i64,
    damage: f64,
    fate: Fate,
}

#[derive(Clone, Copy)]
struct Left {
    event: usize,
    t: i64,
    value: f64,
    max: Option<f64>,
}

#[derive(Default)]
struct Enemy {
    hits: Vec<Hit>,
    left: Vec<Left>,
}

pub fn check(file: &File) -> Check {
    let mut check = Check::new(Topic::Damage);
    let mut enemies: BTreeMap<&str, Enemy> = file
        .enemies
        .iter()
        .map(|e| (e.name.as_str(), Enemy::default()))
        .collect();
    for (event, line) in file.events.iter().enumerate() {
        let t = line.t;
        match &line.what {
            What::Hit(blow) => {
                if let Some(enemy) = enemies.get_mut(blow.to.as_str()) {
                    let (damage, fate) = (blow.damage, Fate::Open);
                    enemy.hits.push(Hit {
                        event,
                        t,
                        damage,
                        fate,
                    });
                }
            }
            What::Hp(level) => {
                if let Some(enemy) = enemies.get_mut(level.of.as_str()) {
                    let (value, max) = (level.value, level.max);
                    enemy.left.push(Left {
                        event,
                        t,
                        value,
                        max,
                    });
                }
            }
            _ => {}
        }
    }
    for enemy in enemies.values_mut() {
        enemy.hits.sort_by_key(|hit| hit.t);
        enemy.left.sort_by_key(|left| left.t);
        enemy.follow(&mut check);
        enemy.sum_up(&mut check);
    }
    check
}

impl Enemy {
    fn follow(&mut self, check: &mut Check) {
        for (index, pair) in self.left.windows(2).enumerate() {
            let (before, after) = (pair[0], pair[1]);
            let margin = margin(before.value.max(after.value));
            let lost = before.value - after.value;
            let from = before.t.min(after.t.saturating_sub(LATE_MS));
            let hits = window(&mut self.hits, from, after.t.saturating_add(EARLY_MS));
            // Dummies are given more HP for a test, then lose them.
            let resized = before.max.zip(after.max).is_some_and(|(a, b)| a != b);
            if before.value <= 0.0 || lost < -margin || resized {
                excuse(hits, after.t);
                continue;
            }
            if lost <= margin {
                continue;
            }
            if confirm(hits, lost, margin) {
                continue;
            }
            // As low as it goes: dead, or a dummy whose HP come back.
            let next = self.left[index + 1..]
                .iter()
                .find(|left| (left.value - after.value).abs() > margin);
            let bottom = after.value <= 0.0 || next.is_some_and(|next| next.value > after.value);
            let pending: f64 = hits.iter().filter(|h| h.open()).map(|h| h.damage).sum();
            if bottom && pending + margin >= lost {
                excuse(hits, after.t);
                continue;
            }
            let problem = Problem::LossWithoutDamage { lost };
            check.note(Some((after.event, after.t)), Some(problem));
        }
    }

    fn sum_up(&self, check: &mut Check) {
        let first = self.left.first().map(|left| left.t);
        let last = self.left.last();
        for hit in &self.hits {
            let at = Some((hit.event, hit.t));
            let told = first.is_some_and(|first| first <= hit.t)
                && last.is_some_and(|last| last.t > hit.t && last.value > 0.0);
            match hit.fate {
                Fate::Confirmed => check.note(at, None),
                Fate::Open if told => {
                    check.note(at, Some(Problem::DamageWithoutLoss { damage: hit.damage }))
                }
                _ => check.unchecked += 1,
            }
        }
    }
}

impl Hit {
    fn open(&self) -> bool {
        self.fate != Fate::Confirmed
    }
}

/// The game counts HP in 32-bit floats: the more HP, the less precise.
fn margin(hp: f64) -> f64 {
    0.05 + hp * 3e-7
}

fn window(hits: &mut [Hit], from: i64, to: i64) -> &mut [Hit] {
    let start = hits.partition_point(|hit| hit.t < from);
    let end = hits.partition_point(|hit| hit.t <= to);
    &mut hits[start..end.max(start)]
}

fn excuse(hits: &mut [Hit], until: i64) {
    for hit in hits {
        if hit.t <= until && hit.fate == Fate::Open {
            hit.fate = Fate::Excused;
        }
    }
}

/// Finds the hit that took `lost` HP, or else the fewest hits that took it together.
fn confirm(hits: &mut [Hit], lost: f64, margin: f64) -> bool {
    let mut open: Vec<&mut Hit> = hits.iter_mut().filter(|hit| hit.open()).collect();
    if let Some(hit) = open.iter_mut().find(|h| (h.damage - lost).abs() <= margin) {
        hit.fate = Fate::Confirmed;
        return true;
    }
    open.truncate(MIXED);
    let mixes = (1u32..1 << open.len()).filter(|mix| {
        let damage = open.iter().enumerate();
        let damage = damage.filter(|(i, _)| mix & (1 << i) != 0);
        let sum: f64 = damage.map(|(_, hit)| hit.damage).sum();
        (sum - lost).abs() <= margin
    });
    let Some(mix) = mixes.min_by_key(|mix| mix.count_ones()) else {
        return false;
    };
    for (i, hit) in open.iter_mut().enumerate() {
        if mix & (1 << i) != 0 {
            hit.fate = Fate::Confirmed;
        }
    }
    true
}
