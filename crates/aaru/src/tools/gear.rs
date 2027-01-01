//! What a character wears.

use aaru_core::account::gear::{self, Stat, Sub};
use aaru_core::account::roster::{Artifact, Character, Roster, Weapon};
use aaru_core::export::good;
use aaru_core::names::Names;
use serde_json::{Value, json};

use crate::view::ENGLISH_NAMES;

const SLOTS: [&str; 5] = ["flower", "plume", "sands", "goblet", "circlet"];

/// Without what tools are not told: the lock, the star and the experience.
#[derive(Clone, PartialEq)]
pub struct Worn {
    weapon: Option<Weapon>,
    artifacts: [Option<Artifact>; 5],
}

impl Worn {
    pub fn of(roster: &Roster, character: &Character) -> Self {
        Self {
            weapon: roster.weapon(character).map(|weapon| Weapon {
                experience: 0,
                locked: false,
                ..weapon.clone()
            }),
            artifacts: roster.artifacts(character).map(|artifact| {
                artifact.map(|artifact| Artifact {
                    locked: false,
                    starred: false,
                    ..artifact.clone()
                })
            }),
        }
    }

    pub fn armed(&self) -> bool {
        self.weapon.is_some()
    }
}

/// The `weapon` and `artifacts` fields.
pub fn gear(worn: &Worn, names: &Names) -> Value {
    let artifacts = worn.artifacts.iter().flatten();
    json!({
        "weapon": worn.weapon.as_ref().map(|worn| weapon(worn, names)),
        "artifacts": artifacts.filter_map(|worn| artifact(worn, names)).collect::<Vec<_>>(),
    })
}

fn weapon(weapon: &Weapon, names: &Names) -> Value {
    json!({
        "id": weapon.id,
        "key": good::key(&ENGLISH_NAMES.weapon(weapon.id)),
        "name": names.weapon(weapon.id),
        "stars": gear::weapon(weapon.id).map(|kind| kind.stars),
        "level": weapon.level,
        "ascension": weapon.ascension,
        "refinement": weapon.refinement,
    })
}

fn artifact(artifact: &Artifact, names: &Names) -> Option<Value> {
    let kind = gear::artifact(artifact.id)?;
    let main = gear::main_stat(artifact.main, kind.stars, artifact.level);
    let subs = |ids: &[u32]| -> Vec<Value> {
        let subs = gear::sub_stats(ids).into_iter();
        subs.filter_map(|Sub { stat, value, .. }| amount(stat, value))
            .collect()
    };
    Some(json!({
        "slot": SLOTS.get(kind.slot)?,
        "set": {
            "id": kind.set,
            "key": good::key(&ENGLISH_NAMES.set(kind.set)),
            "name": names.set(kind.set),
        },
        "stars": kind.stars,
        "level": artifact.level.saturating_sub(1),
        "main": main.and_then(|(stat, value)| amount(stat, value)),
        "substats": subs(&artifact.subs),
        "locked_substats": subs(&artifact.inactive_subs),
    }))
}

fn amount(stat: Stat, value: f32) -> Option<Value> {
    // An `f32` holds 0.0525 as 0.052499998.
    let value = (f64::from(value) * 1e5).round() / 1e5;
    Some(json!({ "stat": key(stat)?, "value": value }))
}

/// The names of `buffs::Stat`.
fn key(stat: Stat) -> Option<String> {
    if let Some(element) = stat.element() {
        let element = element.key().unwrap_or("physical");
        return Some(format!("{element}_damage"));
    }
    let name = match stat {
        Stat::Hp => "hp",
        Stat::HpPercent => "hp%",
        Stat::Attack => "atk",
        Stat::AttackPercent => "atk%",
        Stat::Defense => "def",
        Stat::DefensePercent => "def%",
        Stat::ElementMastery => "em",
        Stat::ChargeEfficiency => "recharge",
        Stat::Critical => "crit_rate",
        Stat::CriticalHurt => "crit_damage",
        Stat::HealAdd => "healing",
        _ => return None,
    };
    Some(name.into())
}

#[cfg(test)]
mod tests {
    use aaru_core::combat::buffs;

    use super::*;

    #[test]
    fn stats_have_the_names_of_the_buffs() {
        for stat in [
            Stat::Hp,
            Stat::HpPercent,
            Stat::Attack,
            Stat::AttackPercent,
            Stat::Defense,
            Stat::DefensePercent,
            Stat::ElementMastery,
            Stat::ChargeEfficiency,
            Stat::Critical,
            Stat::CriticalHurt,
            Stat::HealAdd,
            Stat::PhysicalAddHurt,
            Stat::FireAddHurt,
        ] {
            let key = key(stat).unwrap();
            assert!(buffs::Stat::try_from(key.clone()).is_ok(), "{key}");
        }
    }
}
