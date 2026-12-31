//! What a route gathers.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::question::{data, one_line};
use crate::account::{gear, materials};
use crate::lang::Lang;
use crate::names::Names;

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    let names = Names::load(Lang::English).expect("data/en/names.toml");
    // Several can have the same name: the first one is the real thing.
    let first = |all: &mut dyn Iterator<Item = (u64, &str)>| {
        let mut first: HashMap<String, u64> = HashMap::new();
        for (id, name) in all {
            let known = first.entry(key(name)).or_insert(id);
            *known = id.min(*known);
        }
        first
    };
    let with_icon = |(id, _): &(u64, &str)| gear::monster_icon(*id).is_some();
    Known {
        items: first(&mut names.materials()),
        monsters: first(&mut names.monsters().filter(with_icon)),
    }
});

/// Enemies that the site does not name as the game does.
const OTHER_NAMES: [(&str, &str); 9] = [
    ("Pyro Hilichurl", "Hilichurl Berserker"),
    ("Cryo Hilichurl", "Cryo Hilichurl Grenadier"),
    ("Electro Hilichurl", "Electro Hilichurl Grenadier"),
    ("Pyro Agent", "Fatui Pyro Agent"),
    ("Cryo Cicin Mage", "Fatui Cryo Cicin Mage"),
    ("Electro Cicin Mage", "Fatui Electro Cicin Mage"),
    (
        "Primordial Bathysmal Vishap Hatchling",
        "Primordial Bathysmal Vishap",
    ),
    (
        "Rimebiter Bathysmal Vishap Hatchling",
        "Rimebiter Bathysmal Vishap",
    ),
    (
        "Bolteater Bathysmal Vishap Hatchling",
        "Bolteater Bathysmal Vishap",
    ),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum What {
    Gate,
    Item(u64),
    /// An enemy or an animal, by its number in the game.
    Monster(u64),
    /// Named by the site, in English.
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    pub name: String,
    pub what: What,
}

impl Kind {
    pub fn name(&self, names: &Names) -> String {
        match self.what {
            What::Item(id) => names.material(id).map(str::to_owned),
            What::Monster(id) => Some(names.monster(id)),
            _ => None,
        }
        .unwrap_or_else(|| self.name.clone())
    }

    /// For `images`.
    pub fn image(&self) -> Option<String> {
        match self.what {
            What::Item(id) => Some(format!("materials/{id}")),
            What::Monster(id) => Some(format!("monsters/{}", gear::monster_icon(id)?)),
            _ => None,
        }
    }
}

/// By the site's name for it, such as "i_899".
pub type Kinds = HashMap<String, Kind>;

/// The kinds of points that give an item: itself, or the enemies that drop it.
pub fn givers(kinds: &Kinds, item: u64) -> Vec<String> {
    let mut givers: Vec<_> = kinds
        .iter()
        .filter_map(|(value, kind)| match kind.what {
            What::Item(id) if id == item => Some((id, value)),
            What::Monster(id) if materials::is_dropped_by(item, id) => Some((id, value)),
            _ => None,
        })
        .collect();
    givers.sort();
    givers.into_iter().map(|(_, value)| value.clone()).collect()
}

pub(super) fn kinds(answer: &[u8]) -> Result<Kinds> {
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        value: String,
        #[serde(rename = "markerType", default)]
        sort: String,
        #[serde(default)]
        category: String,
    }
    let entries: Vec<Entry> = data(answer)?;
    let kinds = entries.into_iter().map(|entry| {
        let what = match (entry.sort.as_str(), entry.category.as_str()) {
            (_, "Waypoints") => What::Gate,
            ("Enemies", _) | (_, "Animals") => KNOWN
                .monsters
                .get(&key(in_game(&entry.name)))
                .map_or(What::Other, |id| What::Monster(*id)),
            _ => KNOWN
                .items
                .get(&key(&entry.name))
                .map_or(What::Other, |id| What::Item(*id)),
        };
        let name = one_line(&entry.name);
        (entry.value, Kind { name, what })
    });
    Ok(kinds.collect())
}

pub(super) struct Known {
    items: HashMap<String, u64>,
    monsters: HashMap<String, u64>,
}

fn in_game(name: &str) -> &str {
    let mut others = OTHER_NAMES.iter();
    others
        .find(|(site, _)| *site == name)
        .map_or(name, |(_, game)| game)
}

/// Names are not written in the same way everywhere: "Rukkhashava Mushrooms" is one mushroom
/// there.
fn key(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    let key: String = letters.flat_map(char::to_lowercase).collect();
    key.strip_suffix('s').map(str::to_owned).unwrap_or(key)
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct KeptKinds {
    pub(super) mark: Option<String>,
    pub(super) asked: i64,
    /// Their numbers in the game can come with a new Aaru.
    pub(super) version: String,
    pub(super) kinds: Kinds,
}
