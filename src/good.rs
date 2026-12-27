//! Export in the GOOD format, read by Genshin Optimizer and other tools.

use serde_json::{Value, json};

use crate::gear::{self, Stat};
use crate::names::Names;
use crate::roster::{Artifact, Roster, Weapon};

const SLOTS: [&str; 5] = ["flower", "plume", "sands", "goblet", "circlet"];
/// Both Travelers share the same name in this format.
const TRAVELERS: [u64; 2] = [10000005, 10000007];

/// `names` must be in English: the format depends on it.
pub fn export(roster: &Roster, names: &Names) -> String {
    object(roster, names).to_string()
}

/// The same, to embed in another file.
pub fn object(roster: &Roster, names: &Names) -> Value {
    let owner = |avatar: Option<u64>| avatar.map_or(String::new(), |id| character(id, names));
    let characters: Vec<Value> = roster
        .characters
        .iter()
        .map(|c| {
            let [auto, skill, burst] = c.base_talents;
            json!({
                "key": character(c.avatar, names),
                "level": c.level,
                "constellation": c.constellations,
                "ascension": c.ascension,
                "talent": { "auto": auto, "skill": skill, "burst": burst },
            })
        })
        .collect();
    let artifacts: Vec<Value> = roster
        .all_artifacts()
        .filter_map(|owned| artifact(owned.artifact, &owner(owned.owner), names))
        .collect();
    let weapons: Vec<Value> = roster
        .all_weapons()
        .map(|(w, avatar)| weapon(w, &owner(avatar), names))
        .collect();
    json!({
        "format": "GOOD",
        "version": 2,
        "source": "Aaru",
        "characters": characters,
        "artifacts": artifacts,
        "weapons": weapons,
    })
}

fn artifact(artifact: &Artifact, location: &str, names: &Names) -> Option<Value> {
    let kind = gear::artifact(artifact.id)?;
    let (main, _) = gear::main_stat(artifact.main, kind.stars, artifact.level)?;
    let substats: Vec<Value> = gear::sub_stats(&artifact.subs)
        .into_iter()
        .filter_map(|sub| {
            let value = if sub.stat.is_flat() {
                sub.value.round()
            } else {
                (sub.value * 1000.0).round() / 10.0
            };
            // A clean number: 3.9, not 3.9000000953674316.
            let value: f64 = value.to_string().parse().ok()?;
            Some(json!({ "key": stat(sub.stat)?, "value": value }))
        })
        .collect();
    Some(json!({
        "setKey": key(&names.set(kind.set)),
        "slotKey": SLOTS[kind.slot],
        "level": artifact.level.saturating_sub(1),
        "rarity": kind.stars,
        "mainStatKey": stat(main)?,
        "location": location,
        "lock": artifact.locked,
        "substats": substats,
    }))
}

fn weapon(weapon: &Weapon, location: &str, names: &Names) -> Value {
    json!({
        "key": key(&names.weapon(weapon.id)),
        "level": weapon.level,
        "ascension": weapon.ascension,
        "refinement": weapon.refinement,
        "location": location,
        "lock": weapon.locked,
    })
}

pub fn character(avatar: u64, names: &Names) -> String {
    if TRAVELERS.contains(&avatar) {
        return "Traveler".into();
    }
    key(&names.avatar(avatar))
}

/// "Gladiator's Finale" -> "GladiatorsFinale"
pub fn key(name: &str) -> String {
    let mut out = String::new();
    for word in name.split([' ', '-']) {
        let mut letters = word.chars().filter(char::is_ascii_alphanumeric);
        out.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        out.extend(letters);
    }
    out
}

fn stat(stat: Stat) -> Option<&'static str> {
    Some(match stat {
        Stat::Hp => "hp",
        Stat::HpPercent => "hp_",
        Stat::Attack => "atk",
        Stat::AttackPercent => "atk_",
        Stat::Defense => "def",
        Stat::DefensePercent => "def_",
        Stat::ElementMastery => "eleMas",
        Stat::ChargeEfficiency => "enerRech_",
        Stat::Critical => "critRate_",
        Stat::CriticalHurt => "critDMG_",
        Stat::HealAdd => "heal_",
        Stat::PhysicalAddHurt => "physical_dmg_",
        Stat::FireAddHurt => "pyro_dmg_",
        Stat::ElecAddHurt => "electro_dmg_",
        Stat::WaterAddHurt => "hydro_dmg_",
        Stat::GrassAddHurt => "dendro_dmg_",
        Stat::WindAddHurt => "anemo_dmg_",
        Stat::RockAddHurt => "geo_dmg_",
        Stat::IceAddHurt => "cryo_dmg_",
        Stat::BaseAttack | Stat::Other => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_names_the_way_the_format_expects() {
        assert_eq!(key("Gladiator's Finale"), "GladiatorsFinale");
        assert_eq!(key("Tome of the Eternal Flow"), "TomeOfTheEternalFlow");
        assert_eq!(key("\"The Catch\""), "TheCatch");
    }
}
