//! Export in the GOOD format, read by Genshin Optimizer and other tools.

use serde_json::{Map, Value, json};

use crate::account::gear::{self, Stat, Sub};
use crate::account::materials::{self, Kind};
use crate::account::roster::{Artifact, Roster, Weapon};
use crate::names::Names;

const SLOTS: [&str; 5] = ["flower", "plume", "sands", "goblet", "circlet"];
/// Both Travelers share the same name in this format.
const TRAVELERS: [u64; 2] = [10000005, 10000007];

/// A list of the format. A file without one is valid: Genshin Optimizer then leaves what
/// it knows of that list alone. It must be whole when it is there, because by default the
/// import deletes the artifacts and weapons that the file does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Characters,
    Artifacts,
    Weapons,
    Materials,
}

impl Part {
    pub const ALL: [Self; 4] = [
        Self::Characters,
        Self::Artifacts,
        Self::Weapons,
        Self::Materials,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Characters => "characters",
            Self::Artifacts => "artifacts",
            Self::Weapons => "weapons",
            Self::Materials => "materials",
        }
    }

    pub fn count(self, roster: &Roster, names: &Names) -> usize {
        match self {
            Self::Characters => roster.characters.len(),
            Self::Artifacts => roster.all_artifacts().count(),
            Self::Weapons => roster.all_weapons().count(),
            Self::Materials => materials(roster, names).len(),
        }
    }
}

/// `names` must be in English: the format depends on it.
pub fn export(roster: &Roster, names: &Names, parts: &[Part]) -> String {
    let mut good = object(roster, names);
    if let Some(lists) = good.as_object_mut() {
        for part in Part::ALL {
            if !parts.contains(&part) {
                lists.remove(part.key());
            }
        }
    }
    good.to_string()
}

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
    let mut good = json!({
        "format": "GOOD",
        "version": 3,
        "source": "Aaru",
        "characters": characters,
        "artifacts": artifacts,
        "weapons": weapons,
    });
    let materials = materials(roster, names);
    if !materials.is_empty() {
        good["materials"] = materials.into();
    }
    good
}

/// Several items can have the same name, and so the same key: they are added up. Quest
/// items are left out: some are named like a real material, and no tool wants them.
pub(crate) fn materials(roster: &Roster, names: &Names) -> Map<String, Value> {
    let bag = roster.materials().into_iter();
    let bag = bag.filter(|(id, _)| materials::material(*id).is_some_and(|m| m.kind != Kind::Quest));
    let currencies = materials::CURRENCIES.into_iter();
    let currencies = currencies.filter_map(|(_, id)| Some((id, roster.currency(id)?)));
    let mut counts = Map::new();
    for (id, count) in bag.chain(currencies) {
        let key = names.material(id).map(key).unwrap_or_default();
        if !key.is_empty() {
            let known = counts.get(&key).and_then(Value::as_u64).unwrap_or(0);
            counts.insert(key, (known + count).into());
        }
    }
    counts
}

pub(crate) fn artifact(artifact: &Artifact, location: &str, names: &Names) -> Option<Value> {
    let kind = gear::artifact(artifact.id)?;
    let (main, _) = gear::main_stat(artifact.main, kind.stars, artifact.level)?;
    let subs = gear::sub_stats(&artifact.subs);
    Some(json!({
        "setKey": key(&names.set(kind.set)),
        "slotKey": SLOTS[kind.slot],
        "level": artifact.level.saturating_sub(1),
        "rarity": kind.stars,
        "mainStatKey": stat(main)?,
        "location": location,
        "lock": artifact.locked,
        "substats": substats(&subs),
        "totalRolls": subs.iter().map(|sub| sub.rolls).sum::<usize>(),
        "astralMark": artifact.starred,
        "elixirCrafted": artifact.elixir,
        "unactivatedSubstats": substats(&gear::sub_stats(&artifact.inactive_subs)),
    }))
}

/// Genshin Optimizer only reshapes an artifact whose initial values are all known.
fn substats(subs: &[Sub]) -> Vec<Value> {
    subs.iter()
        .filter_map(|sub| {
            Some(json!({
                "key": stat(sub.stat)?,
                "value": sub.stat.shown(sub.value),
                "initialValue": sub.stat.shown(sub.initial),
            }))
        })
        .collect()
}

pub(crate) fn weapon(weapon: &Weapon, location: &str, names: &Names) -> Value {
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
    if is_traveler(avatar) {
        return "Traveler".into();
    }
    key(&names.avatar(avatar))
}

pub(crate) fn is_traveler(avatar: u64) -> bool {
    TRAVELERS.contains(&avatar)
}

/// "Gladiator's Finale" -> "GladiatorsFinale"
pub fn key(name: &str) -> String {
    let mut out = String::new();
    for word in name.split(' ') {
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
        assert_eq!(key("More-and-More"), "MoreandMore");
    }

    #[test]
    fn adds_materials_when_there_are_some() {
        let names = Names::load(crate::lang::Lang::English).unwrap();
        assert!(
            object(&Roster::default(), &names)
                .get("materials")
                .is_none()
        );
        // Hero's Wit twice, a quest item, and one from a newer version.
        let roster: Roster = serde_json::from_value(json!({
            "characters": [],
            "items": {},
            "stacks": {
                "1": { "id": 104003, "count": 5 },
                "2": { "id": 104003, "count": 2 },
                "3": { "id": 120292, "count": 1 },
                "4": { "id": 999999999, "count": 1 },
            },
            "wallet": { "202": 5_000_000_000u64 },
        }))
        .unwrap();
        let good = object(&roster, &names);
        let expected = json!({ "HerosWit": 7, "Mora": 5_000_000_000u64 });
        assert_eq!(good["materials"], expected);
        assert_eq!(Part::Materials.count(&roster, &names), 2);
    }

    #[test]
    fn leaves_out_the_other_lists() {
        let names = Names::load(crate::lang::Lang::English).unwrap();
        let good = export(&Roster::default(), &names, &[Part::Characters]);
        let good: Value = serde_json::from_str(&good).unwrap();
        let expected = json!({
            "format": "GOOD", "version": 3, "source": "Aaru", "characters": [],
        });
        assert_eq!(good, expected);
    }

    #[test]
    fn exports_inactive_substats_apart() {
        let names = Names::load(crate::lang::Lang::English).unwrap();
        let flower = Artifact {
            id: 23684,
            level: 1,
            main: 10001,
            subs: vec![501_221, 501_201],
            inactive_subs: vec![501_231],
            locked: false,
            starred: false,
            elixir: false,
        };
        let good = artifact(&flower, "", &names).unwrap();
        assert_eq!(good["substats"].as_array().unwrap().len(), 2);
        assert_eq!(good["totalRolls"], 2);
        let inactive = json!([{ "key": "enerRech_", "value": 4.5, "initialValue": 4.5 }]);
        assert_eq!(good["unactivatedSubstats"], inactive);
    }

    #[test]
    fn tells_the_first_roll_of_each_substat() {
        let names = Names::load(crate::lang::Lang::English).unwrap();
        let flower = Artifact {
            id: 23684,
            level: 21,
            main: 10001,
            // CRIT DMG has its highest roll first, then its lowest one.
            subs: vec![
                501_224, 501_201, 501_231, 501_063, 501_221, 501_064, 501_221,
            ],
            inactive_subs: Vec::new(),
            locked: false,
            starred: true,
            elixir: true,
        };
        let good = artifact(&flower, "", &names).unwrap();
        let expected = json!([
            { "key": "critDMG_", "value": 18.7, "initialValue": 7.8 },
            { "key": "critRate_", "value": 2.7, "initialValue": 2.7 },
            { "key": "enerRech_", "value": 4.5, "initialValue": 4.5 },
            { "key": "atk_", "value": 11.1, "initialValue": 5.3 },
        ]);
        assert_eq!(good["substats"], expected);
        assert_eq!(good["totalRolls"], 7);
        assert_eq!(
            (&good["astralMark"], &good["elixirCrafted"]),
            (&json!(true), &json!(true))
        );
    }
}
