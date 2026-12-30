//! What the bag holds, and what it lacks.

use std::collections::BTreeMap;

use super::price::{Price, Step, TABLE, ascension};
use super::{Need, Plan, between, remaining};
use crate::account::materials::MORA;
use crate::account::roster::Weapon;
use crate::account::{gear, materials};

/// Experience for one Mora.
const CHARACTER_EXP_PER_MORA: u64 = 5;

const WEAPON_EXP_PER_MORA: u64 = 10;

#[derive(Default)]
pub(super) struct Cost {
    pub(super) mora: u64,
    pub(super) experience: u64,
    pub(super) weapon_experience: u64,
    pub(super) items: BTreeMap<u64, u64>,
}

impl Cost {
    pub(super) fn add(&mut self, step: &Step) {
        self.mora += step.mora;
        for (item, count) in &step.items {
            *self.items.entry(*item).or_default() += count;
        }
    }

    pub(super) fn weapon(&mut self, weapon: &Weapon, level: u32) {
        let stars = gear::weapon(weapon.id).map_or(0, |w| w.stars);
        if let Some(levels) = TABLE.weapon_exp.get(&stars) {
            self.weapon_experience = remaining(levels, weapon.level, weapon.experience, level);
        }
        if let Some(steps) = TABLE.weapons.get(&weapon.id) {
            for step in between(steps, weapon.ascension + 1, ascension(level) + 1) {
                self.add(step);
            }
        }
    }
}

/// What is left in the bag as the goals take from it.
pub(super) struct Bag {
    pub(super) mora: u64,
    pub(super) items: BTreeMap<u64, u64>,
}

impl Bag {
    pub(super) fn count(&self, item: u64) -> u64 {
        self.items.get(&item).copied().unwrap_or(0)
    }

    fn take(&mut self, item: u64, most: u64) -> u64 {
        let taken = self.count(item).min(most);
        if taken > 0 {
            self.items.insert(item, self.count(item) - taken);
        }
        taken
    }

    /// How many of an item the lower ranks can make.
    fn craftable(&self, item: u64) -> u64 {
        TABLE.crafting.get(&item).map_or(0, |(from, count, _)| {
            (self.count(*from) + self.craftable(*from)) / count
        })
    }

    /// Crafts so many, at most `craftable`. Returns the Mora it takes.
    fn craft(&mut self, item: u64, made: u64) -> u64 {
        let Some((from, count, mora)) = TABLE.crafting.get(&item).filter(|_| made > 0) else {
            return 0;
        };
        let taken = self.take(*from, made * count);
        made * mora + self.craft(*from, made * count - taken)
    }

    /// Takes books or ores for so much experience, wasting as little as possible.
    /// Returns what they give.
    pub(super) fn learn(&mut self, books: &[(u64, u64)], experience: u64) -> u64 {
        let mut given = 0;
        for (item, value) in books {
            given += self.take(*item, (experience - given) / value) * value;
        }
        // The last one is not used in full.
        if given < experience {
            let mut smallest = books.iter().rev();
            if let Some((_, value)) = smallest.find(|(item, _)| self.take(*item, 1) == 1) {
                given += value;
            }
        }
        given
    }

    pub(super) fn plan(&mut self, cost: Cost, price: Option<&Price>) -> Plan {
        let mut mora = cost.mora
            + cost.experience.div_ceil(CHARACTER_EXP_PER_MORA)
            + cost.weapon_experience.div_ceil(WEAPON_EXP_PER_MORA);
        let mut needs = Vec::new();
        for (books, experience) in [
            (&TABLE.books.character, cost.experience),
            (&TABLE.books.weapon, cost.weapon_experience),
        ] {
            let Some((item, value)) = books.first().filter(|_| experience > 0) else {
                continue;
            };
            let left = experience.saturating_sub(self.learn(books, experience));
            let needed = experience.div_ceil(*value);
            needs.push(Need {
                item: *item,
                needed,
                owned: needed - left.div_ceil(*value),
                crafted: 0,
            });
        }
        // First what is there as is, so that no goal crafts from what it needs.
        let first = needs.len();
        needs.extend(cost.items.into_iter().map(|(item, needed)| Need {
            item,
            needed,
            owned: self.take(item, needed),
            crafted: 0,
        }));
        // The lower ranks first: they take less.
        needs[first..]
            .sort_by_key(|need| (materials::material(need.item).map(|m| m.stars), need.item));
        for need in &mut needs[first..] {
            need.crafted = self.craftable(need.item).min(need.missing());
            mora += self.craft(need.item, need.crafted);
        }
        needs.sort_by_key(|need| {
            let kind = materials::material(need.item).map(|m| m.kind);
            (kind.or_else(|| price?.kind(need.item)), need.item)
        });
        if mora > 0 {
            let owned = self.mora.min(mora);
            self.mora -= owned;
            needs.insert(
                0,
                Need {
                    item: MORA,
                    needed: mora,
                    owned,
                    crafted: 0,
                },
            );
        }
        Plan { needs }
    }
}
