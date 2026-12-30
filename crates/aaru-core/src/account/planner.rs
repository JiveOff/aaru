//! What is left to raise characters, talents and weapons, given what the bag holds.
//!
//! Prices come from `data/raising.json`. The goals share the bag, in order: what the
//! first one takes is no longer there for the next.

mod bag;
mod price;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use self::bag::{Bag, Cost};
use self::price::{MODEL_GROUP, TABLE, TalentStep, ascension, next_cap};
pub use self::price::{Price, Prices, experience, weapon_cap};
use crate::account::gear;
use crate::account::materials::MORA;
use crate::account::roster::{Character, Roster};

/// Highest level at each ascension.
pub const LEVEL_CAPS: [u32; 7] = [20, 40, 50, 60, 70, 80, 90];

pub const TALENT_CAP: u32 = 10;

/// What the player wants a character to become.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub avatar: u64,
    pub level: u32,
    /// The Traveler has other talents with each element.
    pub depot: u64,
    /// Attack, skill, burst, without constellations.
    pub talents: [u32; 3],
    #[serde(default)]
    pub weapon: Option<WeaponGoal>,
}

/// This very weapon, even once someone else holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponGoal {
    pub guid: u64,
    pub level: u32,
}

/// So much of a material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    /// Experience is counted in the largest books or ores.
    pub item: u64,
    pub needed: u64,
    /// Out of those needed, already in the bag.
    pub owned: u64,
    /// Out of those needed, that can be crafted from what the bag holds.
    pub crafted: u64,
}

impl Need {
    pub fn missing(&self) -> u64 {
        self.needed - self.owned - self.crafted
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Mora first, then in the order of the inventory.
    pub needs: Vec<Need>,
}

impl Plan {
    /// Nothing left to raise.
    pub fn reached(&self) -> bool {
        self.needs.is_empty()
    }

    /// Everything is in the bag, or can be crafted.
    pub fn ready(&self) -> bool {
        self.missing().next().is_none()
    }

    pub fn missing(&self) -> impl Iterator<Item = &Need> {
        self.needs.iter().filter(|need| need.missing() > 0)
    }
}

/// Whether raising this character has a known price.
pub fn can_raise(avatar: u64) -> bool {
    TABLE.avatars.contains_key(&avatar)
}

/// The same for these talents.
pub fn has_talents(depot: u64) -> bool {
    gear::depot(depot).is_some_and(|d| d.groups.iter().all(|g| TABLE.talents.contains_key(g)))
}

impl Goal {
    /// One step above what the character is now.
    pub fn new(roster: &Roster, character: &Character) -> Self {
        let highest = LEVEL_CAPS[LEVEL_CAPS.len() - 1];
        Self {
            avatar: character.avatar,
            // Beyond 90, books are of no use.
            level: next_cap(character.level, highest).max(character.level),
            depot: character.depot,
            talents: character.base_talents,
            weapon: roster.weapon_guid(character).and_then(|guid| {
                let weapon = roster.weapon_by_guid(guid)?;
                weapon_cap(weapon.id)?;
                let level = weapon.level;
                Some(WeaponGoal { guid, level })
            }),
        }
    }

    /// The talents wanted may call for a higher level than the one asked for.
    pub fn least_level(&self) -> u32 {
        match self.talent_ascension() {
            0 => 1,
            ascension => LEVEL_CAPS[ascension as usize - 1],
        }
    }

    fn talent_ascension(&self) -> u32 {
        let steps = self.talent_steps([1; 3]);
        steps.map(|step| step.ascension).max().unwrap_or(0)
    }

    /// From these levels to those wanted.
    fn talent_steps(&self, from: [u32; 3]) -> impl Iterator<Item = &'static TalentStep> {
        // The steps of a character still unknown call for the usual ascensions.
        let groups = gear::depot(self.depot).map_or([MODEL_GROUP; 3], |depot| depot.groups);
        (0..3).flat_map(move |i| {
            let steps = TABLE.talents.get(&groups[i]).map_or(&[][..], Vec::as_slice);
            between(steps, from[i], self.talents[i])
        })
    }

    /// Everything still to spend, before looking in the bag.
    fn cost(&self, roster: &Roster, prices: &Prices) -> Cost {
        let mut cost = Cost::default();
        let price = prices.get(&self.avatar);
        let newcomer = price.map(|_| Character::newcomer(self.avatar));
        let Some(character) = roster.character(self.avatar).or(newcomer.as_ref()) else {
            return cost;
        };
        let talents = character.depot == self.depot;
        let (mut level, mut wanted) = (self.level, ascension(self.level));
        if talents {
            level = level.max(self.least_level());
            wanted = wanted.max(self.talent_ascension());
            match price {
                Some(price) => {
                    for (from, to) in character.base_talents.into_iter().zip(self.talents) {
                        for talent in between(&price.talents, from, to) {
                            cost.add(&talent.step);
                        }
                    }
                }
                None => {
                    for talent in self.talent_steps(character.base_talents) {
                        cost.add(&talent.step);
                    }
                }
            }
        }
        cost.experience = remaining(
            &TABLE.character_exp,
            character.level,
            character.experience,
            level,
        );
        let steps = price.map(|price| &price.ascensions);
        if let Some(steps) = steps.or(TABLE.avatars.get(&self.avatar)) {
            // The first ascension is step 0.
            for step in between(steps, character.ascension + 1, wanted + 1) {
                cost.add(step);
            }
        }
        if let Some(goal) = self.weapon
            && let Some(weapon) = roster.weapon_by_guid(goal.guid)
        {
            cost.weapon(weapon, goal.level);
        }
        cost
    }
}

/// The steps to go from a level to another, where the first step leads to level 2.
fn between<T>(steps: &[T], from: u32, to: u32) -> &[T] {
    let place = |level: u32| (level.max(1) as usize - 1).min(steps.len());
    steps.get(place(from)..place(to)).unwrap_or_default()
}

/// Experience to go from a level, already begun, to another.
fn remaining(levels: &[u64], from: u32, begun: u32, to: u32) -> u64 {
    let total: u64 = between(levels, from, to).iter().sum();
    total.saturating_sub(begun.into())
}

/// What each goal still needs, in the same order. `prices`: of the characters that Aaru
/// does not know.
pub fn plan(goals: &[Goal], roster: &Roster, prices: &Prices) -> Vec<Plan> {
    let mut bag = Bag {
        mora: roster.currency(MORA).unwrap_or(0),
        items: roster.materials(),
    };
    let costs = goals.iter().map(|goal| {
        let price = prices.get(&goal.avatar);
        bag.plan(goal.cost(roster, prices), price)
    });
    costs.collect()
}
