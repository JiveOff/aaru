//! What is left to raise characters, talents and weapons, given what the bag holds.
//!
//! Prices come from `data/raising.json`. The goals share the bag, in order: what the
//! first one takes is no longer there for the next.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::gear;
use crate::materials::{self, MORA};
use crate::roster::{Character, Roster, Weapon};

/// Highest level at each ascension.
pub const LEVEL_CAPS: [u32; 7] = [20, 40, 50, 60, 70, 80, 90];
pub const TALENT_CAP: u32 = 10;
/// Experience for one Mora.
const CHARACTER_EXP_PER_MORA: u64 = 5;
const WEAPON_EXP_PER_MORA: u64 = 10;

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

#[derive(Deserialize)]
struct Step {
    mora: u64,
    items: Vec<(u64, u64)>,
}

#[derive(Deserialize)]
struct TalentStep {
    /// The character must have reached it.
    ascension: u32,
    #[serde(flatten)]
    step: Step,
}

/// Items that give experience, and how much, the largest first.
#[derive(Deserialize)]
struct Books {
    character: Vec<(u64, u64)>,
    weapon: Vec<(u64, u64)>,
}

#[derive(Deserialize)]
struct Table {
    /// From each level to the next.
    character_exp: Vec<u64>,
    /// By number of stars.
    weapon_exp: HashMap<u64, Vec<u64>>,
    books: Books,
    avatars: HashMap<u64, Vec<Step>>,
    weapons: HashMap<u64, Vec<Step>>,
    /// By `gear::Depot::groups`, from level 2.
    talents: HashMap<u32, Vec<TalentStep>>,
    /// How many of another item make one, and the Mora it takes.
    crafting: HashMap<u64, (u64, u64, u64)>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/raising.json")).expect("data/raising.json")
});

/// The highest level a weapon can reach, if the price of getting there is known.
pub fn weapon_cap(weapon: u64) -> Option<u32> {
    let ascensions = TABLE.weapons.get(&weapon)?.len();
    LEVEL_CAPS.get(ascensions).copied()
}

/// Whether this item stands for experience in a plan: `Some(true)` for a weapon's.
pub fn experience(item: u64) -> Option<bool> {
    let first = |books: &[(u64, u64)]| books.first().is_some_and(|(id, _)| *id == item);
    match (first(&TABLE.books.character), first(&TABLE.books.weapon)) {
        (true, _) => Some(false),
        (_, true) => Some(true),
        _ => None,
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

/// The ascension needed to go up to this level.
fn ascension(level: u32) -> u32 {
    let below = LEVEL_CAPS.iter().filter(|cap| **cap < level);
    below.count().min(LEVEL_CAPS.len() - 1) as u32
}

/// The next level where an ascension stops, or the highest one.
fn next_cap(level: u32, highest: u32) -> u32 {
    let next = LEVEL_CAPS.into_iter().find(|cap| *cap > level);
    next.unwrap_or(highest).min(highest)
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
        let groups = gear::depot(self.depot).map_or([0; 3], |depot| depot.groups);
        (0..3).flat_map(move |i| {
            let steps = TABLE.talents.get(&groups[i]).map_or(&[][..], Vec::as_slice);
            between(steps, from[i], self.talents[i])
        })
    }

    /// Everything still to spend, before looking in the bag.
    fn cost(&self, roster: &Roster) -> Cost {
        let mut cost = Cost::default();
        let Some(character) = roster.character(self.avatar) else {
            return cost;
        };
        let talents = character.depot == self.depot;
        let (mut level, mut wanted) = (self.level, ascension(self.level));
        if talents {
            level = level.max(self.least_level());
            wanted = wanted.max(self.talent_ascension());
            for talent in self.talent_steps(character.base_talents) {
                cost.add(&talent.step);
            }
        }
        cost.experience = remaining(
            &TABLE.character_exp,
            character.level,
            character.experience,
            level,
        );
        if let Some(steps) = TABLE.avatars.get(&self.avatar) {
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

#[derive(Default)]
struct Cost {
    mora: u64,
    experience: u64,
    weapon_experience: u64,
    items: BTreeMap<u64, u64>,
}

impl Cost {
    fn add(&mut self, step: &Step) {
        self.mora += step.mora;
        for (item, count) in &step.items {
            *self.items.entry(*item).or_default() += count;
        }
    }

    fn weapon(&mut self, weapon: &Weapon, level: u32) {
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
struct Bag {
    mora: u64,
    items: BTreeMap<u64, u64>,
}

impl Bag {
    fn count(&self, item: u64) -> u64 {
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
    fn learn(&mut self, books: &[(u64, u64)], experience: u64) -> u64 {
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

    fn plan(&mut self, cost: Cost) -> Plan {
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
        needs.sort_by_key(|need| (materials::material(need.item).map(|m| m.kind), need.item));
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

/// What each goal still needs, in the same order.
pub fn plan(goals: &[Goal], roster: &Roster) -> Vec<Plan> {
    let mut bag = Bag {
        mora: roster.currency(MORA).unwrap_or(0),
        items: roster.materials(),
    };
    let costs = goals.iter().map(|goal| goal.cost(roster));
    costs.map(|cost| bag.plan(cost)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AYAKA: u64 = 10000002;
    const MISTSPLITTER: u64 = 11509;
    // Ayaka's boss, her talent books from the lowest rank, and a crown.
    const PERPETUAL_HEART: u64 = 113023;
    const BOOKS: [u64; 3] = [104323, 104324, 104325];
    const CROWN: u64 = 104319;
    const HERO: u64 = 104003;

    /// A new character and her weapon, with this in the bag.
    fn roster(
        level: u32,
        ascension: u32,
        talents: [u32; 3],
        mora: u64,
        bag: &[(u64, u64)],
    ) -> Roster {
        let stacks: HashMap<String, serde_json::Value> = bag
            .iter()
            .enumerate()
            .map(|(i, (id, count))| {
                let stack = serde_json::json!({"id": id, "count": count});
                (i.to_string(), stack)
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "characters": [{
                "avatar": AYAKA, "guid": 1, "level": level, "ascension": ascension,
                "constellations": 0, "friendship": 1, "depot": 201, "talents": talents,
                "base_talents": talents, "stats": {}, "equipped": [900],
            }],
            "items": {"900": {"Weapon": {
                "id": MISTSPLITTER, "level": 1, "ascension": 0, "refinement": 1,
            }}},
            "stacks": stacks,
            "wallet": {"202": mora},
        }))
        .unwrap()
    }

    fn goal(level: u32, talents: [u32; 3]) -> Goal {
        Goal {
            avatar: AYAKA,
            level,
            depot: 201,
            talents,
            weapon: None,
        }
    }

    fn need(plan: &Plan, item: u64) -> (u64, u64, u64) {
        let need = plan.needs.iter().find(|n| n.item == item);
        need.map_or((0, 0, 0), |n| (n.needed, n.owned, n.crafted))
    }

    #[test]
    fn everything_from_the_start() {
        let roster = roster(1, 0, [1; 3], 0, &[]);
        let plans = plan(&[goal(90, [10; 3])], &roster);
        let plan = &plans[0];
        // Levels, ascensions, talents.
        let mora = 8_362_650 / 5 + 420_000 + 3 * 1_652_500;
        assert_eq!(need(plan, MORA), (mora, 0, 0));
        assert_eq!(need(plan, HERO), (419, 0, 0));
        assert_eq!(need(plan, PERPETUAL_HEART), (46, 0, 0));
        assert_eq!(BOOKS.map(|b| need(plan, b).0), [9, 63, 114]);
        assert_eq!(need(plan, CROWN), (3, 0, 0));
        assert_eq!(plan.needs[0].item, MORA);
        assert!(!plan.ready() && !plan.reached());

        let wanted = Goal {
            weapon: Some(WeaponGoal {
                guid: 900,
                level: 90,
            }),
            ..goal(1, [1; 3])
        };
        let plans = super::plan(&[wanted], &roster);
        // Levels, then ascensions.
        assert_eq!(need(&plans[0], 104013), (907, 0, 0));
        assert_eq!(need(&plans[0], MORA).0, 906_445 + 225_000);
    }

    #[test]
    fn only_what_is_left() {
        let roster = roster(80, 6, [10, 8, 1], 0, &[]);
        assert!(plan(&[goal(80, [10, 8, 1])], &roster)[0].reached());
        // Lower than now.
        assert!(plan(&[goal(20, [1; 3])], &roster)[0].reached());
        let plans = plan(&[goal(80, [10, 9, 1])], &roster);
        assert_eq!(need(&plans[0], BOOKS[2]), (12, 0, 0));
        assert_eq!(need(&plans[0], MORA).0, 450_000);
        assert_eq!(need(&plans[0], HERO).0, 0);
        // Unknown to the player.
        let other = Goal {
            avatar: 1,
            ..goal(90, [10; 3])
        };
        assert!(plan(&[other], &roster)[0].reached());
    }

    #[test]
    fn talents_raise_the_level_they_need() {
        let roster = roster(1, 0, [1; 3], 0, &[]);
        let wanted = goal(20, [1, 2, 1]);
        assert_eq!(wanted.least_level(), 40);
        let plans = plan(&[wanted], &roster);
        // Two ascensions.
        assert_eq!(need(&plans[0], PERPETUAL_HEART).0, 2);
        assert_eq!(goal(90, [1; 3]).least_level(), 1);
        assert_eq!(goal(1, [10, 1, 1]).least_level(), 80);
    }

    #[test]
    fn crafts_from_the_lower_ranks() {
        // Talent 8 to 9 takes 12 of the best books, here from 10, 4 and 7.
        let bag = [(BOOKS[2], 10), (BOOKS[1], 4), (BOOKS[0], 7)];
        // 2 of them take 6 of the rank below, 2 of those made from 6 of the lowest.
        let mora = 450_000 + 2 * 550 + 2 * 175;
        let roster = roster(90, 6, [8, 1, 1], mora, &bag);
        let plans = plan(&[goal(90, [9, 1, 1])], &roster);
        assert_eq!(need(&plans[0], BOOKS[2]), (12, 10, 2));
        assert_eq!(need(&plans[0], MORA), (mora, mora, 0));
        assert!(
            plans[0]
                .missing()
                .all(|n| !BOOKS.contains(&n.item) && n.item != MORA)
        );
    }

    #[test]
    fn goals_share_the_bag_in_order() {
        let roster = roster(90, 6, [8, 8, 1], 500_000, &[(BOOKS[2], 13), (HERO, 3)]);
        let goals = [goal(90, [9, 1, 1]), goal(90, [1, 9, 1])];
        let plans = plan(&goals, &roster);
        assert_eq!(need(&plans[0], BOOKS[2]), (12, 12, 0));
        assert_eq!(need(&plans[1], BOOKS[2]), (12, 1, 0));
        assert_eq!(need(&plans[1], MORA), (450_000, 50_000, 0));
    }

    #[test]
    fn counts_every_kind_of_book() {
        let mut bag = Bag {
            mora: 0,
            items: BTreeMap::from([(HERO, 2), (104002, 3), (104001, 1)]),
        };
        // 2 large, 1 medium, then the small one for the last 500.
        assert_eq!(bag.learn(&TABLE.books.character, 45_500), 46_000);
        assert_eq!(
            bag.items,
            BTreeMap::from([(HERO, 0), (104002, 2), (104001, 0)])
        );
        // Not enough for all of it.
        assert_eq!(bag.learn(&TABLE.books.character, 45_500), 10_000);
        assert_eq!(bag.learn(&TABLE.books.character, 45_500), 0);
    }

    #[test]
    fn starts_one_step_above() {
        let roster = roster(80, 5, [6, 9, 1], 0, &[]);
        let character = roster.character(AYAKA).unwrap();
        let goal = Goal::new(&roster, character);
        assert_eq!((goal.level, goal.talents), (90, [6, 9, 1]));
        assert_eq!(goal.weapon.map(|w| w.level), Some(1));
        assert_eq!(weapon_cap(MISTSPLITTER), Some(90));
        assert_eq!(weapon_cap(11101), Some(70));
        // The Exaiphanes Blade has no known price.
        assert_eq!(weapon_cap(11521), None);
        assert!(can_raise(AYAKA) && !can_raise(10000117));
    }
}
