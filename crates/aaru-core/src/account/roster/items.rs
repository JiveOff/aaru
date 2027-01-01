//! Weapons, artifacts and the rest of the bag.

use auto_artifactarium::r#gen::protos;
use auto_artifactarium::r#gen::protos::{equip, item};
use serde::{Deserialize, Serialize};

use crate::account::gear;
use crate::account::gear::Stat;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Weapon(Weapon),
    Artifact(Artifact),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Stack {
    pub(super) id: u64,
    pub(super) count: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub id: u64,
    pub level: u32,
    /// Since that level.
    #[serde(default)]
    pub experience: u32,
    pub ascension: u32,
    /// 1 to 5.
    pub refinement: u32,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub id: u64,
    /// 1 for a fresh artifact, 21 for a "+20".
    pub level: u32,
    pub main: u32,
    /// Each roll, oldest first.
    pub subs: Vec<u32>,
    /// Shown greyed out by the game until the artifact is leveled up: counts for nothing.
    #[serde(default)]
    pub inactive_subs: Vec<u32>,
    #[serde(default)]
    pub locked: bool,
    /// Marked with a star by the player.
    #[serde(default)]
    pub starred: bool,
    /// Made with a Sanctifying Elixir.
    #[serde(default)]
    pub elixir: bool,
}

/// An artifact from the inventory and the character wearing it.
#[derive(Clone, Copy, Debug)]
pub struct Owned<'a> {
    pub guid: u64,
    pub artifact: &'a Artifact,
    pub owner: Option<u64>,
}

impl Stack {
    /// `None` for a weapon or an artifact.
    pub(super) fn new(item: &protos::Item) -> Option<Self> {
        let Some(item::Detail::Material(material)) = &item.detail else {
            return None;
        };
        Some(Self {
            id: u64::from(item.item_id),
            count: u64::from(material.count),
        })
    }
}

impl Artifact {
    /// Inactive substats, each with the level shown in game that unlocks it: the next
    /// multiple of 4.
    pub fn inactive(&self) -> impl Iterator<Item = (gear::Sub, u32)> + use<> {
        let next = self.level.saturating_sub(1) / 4 + 1;
        let subs = gear::sub_stats(&self.inactive_subs).into_iter();
        subs.zip(next..).map(|(sub, step)| (sub, step * 4))
    }

    pub fn main_stat(&self) -> Option<Stat> {
        Some(self.main_value()?.0)
    }

    fn main_value(&self) -> Option<(Stat, f32)> {
        gear::main_stat(self.main, gear::artifact(self.id)?.stars, self.level)
    }

    /// How much of `stat` it has, and where: the order to sort by.
    pub fn standing(&self, stat: Stat) -> (Standing, f32) {
        if let Some((_, value)) = self.main_value().filter(|(main, _)| *main == stat) {
            return (Standing::Main, value);
        }
        let find = |ids: &[u32]| {
            let subs = gear::sub_stats(ids).into_iter();
            subs.filter(|sub| sub.stat == stat)
                .map(|sub| sub.value)
                .next()
        };
        if let Some(value) = find(&self.subs) {
            return (Standing::Active, value);
        }
        find(&self.inactive_subs).map_or((Standing::Absent, 0.), |v| (Standing::Inactive, v))
    }
}

/// Where an artifact has a stat, from the least to the most useful.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    Absent,
    /// A substat not unlocked yet.
    Inactive,
    Active,
    Main,
}

impl Item {
    /// Slot, numbered as in `equip.slot`.
    pub(super) fn slot(&self) -> Option<u64> {
        match self {
            Self::Weapon(_) => Some(6),
            Self::Artifact(a) => Some(gear::artifact(a.id)?.slot as u64 + 1),
        }
    }

    pub(super) fn new(id: u32, detail: item::Detail) -> Option<Self> {
        let item::Detail::Equip(equip) = detail else {
            return None;
        };
        let id = u64::from(id);
        let locked = equip.is_locked;
        Some(match equip.detail? {
            equip::Detail::Weapon(w) => Self::Weapon(Weapon {
                id,
                level: w.level,
                experience: w.exp,
                ascension: w.promote_level,
                refinement: w.affix_map.values().max().map_or(1, |r| r + 1),
                locked,
            }),
            equip::Detail::Reliquary(r) => Self::Artifact(Artifact {
                id,
                level: r.level,
                main: r.main_prop_id,
                subs: r.append_prop_id_list,
                inactive_subs: r.unactivated_prop_id_list,
                locked,
                starred: r.starred,
                elixir: !r.elixer_choices.is_empty(),
            }),
            _ => return None,
        })
    }
}
