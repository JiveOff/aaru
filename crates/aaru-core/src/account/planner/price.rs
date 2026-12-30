//! What raising costs, from `data/raising.json`.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use serde::Deserialize;

use super::LEVEL_CAPS;
use crate::account::materials::Kind;

/// Every character takes as many items of each kind, at the same steps: Ayaka shows how
/// many. Her items by kind, from the lowest rank.
const MODEL: u64 = 10000002;

pub(super) const MODEL_GROUP: u32 = 231;

const MODEL_ITEMS: [(Kind, &[u64]); 7] = [
    (Kind::Gems, &[104161, 104162, 104163, 104164]),
    (Kind::Specialties, &[101202]),
    (Kind::Bosses, &[113023]),
    (Kind::Enemies, &[112044, 112045, 112046]),
    (Kind::Talents, &[104323, 104324, 104325]),
    (Kind::WeeklyBosses, &[113018]),
    // The crown.
    (Kind::Precious, &[104319]),
];

pub(super) static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../../data/raising.json"))
        .expect("data/raising.json")
});

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Step {
    pub(super) mora: u64,
    pub(super) items: Vec<(u64, u64)>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct TalentStep {
    /// The character must have reached it.
    pub(super) ascension: u32,
    #[serde(flatten)]
    pub(super) step: Step,
}

/// Items that give experience, and how much, the largest first.
#[derive(Deserialize)]
pub(super) struct Books {
    pub(super) character: Vec<(u64, u64)>,
    pub(super) weapon: Vec<(u64, u64)>,
}

#[derive(Deserialize)]
pub(super) struct Table {
    /// From each level to the next.
    pub(super) character_exp: Vec<u64>,
    /// By number of stars.
    pub(super) weapon_exp: HashMap<u64, Vec<u64>>,
    pub(super) books: Books,
    pub(super) avatars: HashMap<u64, Vec<Step>>,
    pub(super) weapons: HashMap<u64, Vec<Step>>,
    /// By `gear::Depot::groups`, from level 2.
    pub(super) talents: HashMap<u32, Vec<TalentStep>>,
    /// How many of another item make one, and the Mora it takes.
    pub(super) crafting: HashMap<u64, (u64, u64, u64)>,
}

/// What raising a character that `data/raising.json` does not know takes.
#[derive(Clone, Debug)]
pub struct Price {
    pub(super) ascensions: Vec<Step>,
    /// The same for the three talents.
    pub(super) talents: Vec<TalentStep>,
    kinds: BTreeMap<u64, Kind>,
}

/// By avatar.
pub type Prices = HashMap<u64, Price>;

impl Price {
    /// From the totals to reach the last ascension, and the highest level of the three
    /// talents. `None` if they are not those of the other characters.
    pub fn new(
        ascensions: &[(Kind, BTreeMap<u64, u64>)],
        talents: &[(Kind, BTreeMap<u64, u64>)],
    ) -> Option<Self> {
        let mut kinds = BTreeMap::new();
        let mut same = |steps: &mut dyn Iterator<Item = &mut Step>,
                        totals: &[(Kind, BTreeMap<u64, u64>)],
                        times: u64| {
            let mut found: BTreeMap<u64, u64> = BTreeMap::new();
            for (item, count) in steps.flat_map(|step| &mut step.items) {
                let (kind, rank) = MODEL_ITEMS.iter().find_map(|(kind, items)| {
                    let rank = items.iter().position(|i| i == item)?;
                    Some((*kind, rank))
                })?;
                let (_, items) = totals.iter().find(|(k, _)| *k == kind)?;
                *item = *items.keys().nth(rank)?;
                kinds.insert(*item, kind);
                *found.entry(*item).or_default() += *count * times;
            }
            let totals = totals.iter().flat_map(|(_, items)| items);
            found
                .iter()
                .eq(totals.collect::<BTreeMap<_, _>>())
                .then_some(())
        };
        let mut price = Self {
            ascensions: TABLE.avatars.get(&MODEL)?.clone(),
            talents: TABLE.talents.get(&MODEL_GROUP)?.clone(),
            kinds: BTreeMap::new(),
        };
        same(&mut price.ascensions.iter_mut(), ascensions, 1)?;
        same(
            &mut price.talents.iter_mut().map(|t| &mut t.step),
            talents,
            3,
        )?;
        price.kinds = kinds;
        Some(price)
    }

    /// Tells the kind of an item that `data/materials.json` does not know.
    pub fn kind(&self, item: u64) -> Option<Kind> {
        self.kinds.get(&item).copied()
    }
}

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

/// The ascension needed to go up to this level.
pub(super) fn ascension(level: u32) -> u32 {
    let below = LEVEL_CAPS.iter().filter(|cap| **cap < level);
    below.count().min(LEVEL_CAPS.len() - 1) as u32
}

/// The next level where an ascension stops, or the highest one.
pub(super) fn next_cap(level: u32, highest: u32) -> u32 {
    let next = LEVEL_CAPS.into_iter().find(|cap| *cap > level);
    next.unwrap_or(highest).min(highest)
}
