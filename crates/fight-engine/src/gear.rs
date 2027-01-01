//! Levels, weapons and artifacts that can exist in the game.

use std::collections::{BTreeSet, HashSet};

use crate::file::{Artifact, Character, File, Sub, Weapon};
use crate::report::{Check, Problem, Topic};

/// Highest level at each ascension.
const CAPS: [u32; 7] = [20, 40, 50, 60, 70, 80, 90];
/// Some characters go past the last ascension's level.
const MAX_LEVEL: u32 = 100;

/// What a roll of a substat can give on 4 and 5 stars, in hundredths of what is shown.
const ROLLS: [(&str, [u32; 4], [u32; 4]); 10] = [
    (
        "hp",
        [16_730, 19_120, 21_510, 23_900],
        [20_913, 23_900, 26_888, 29_875],
    ),
    ("hp_", [326, 373, 420, 466], [408, 466, 525, 583]),
    ("atk", [1089, 1245, 1400, 1556], [1362, 1556, 1751, 1945]),
    ("atk_", [326, 373, 420, 466], [408, 466, 525, 583]),
    ("def", [1296, 1482, 1667, 1852], [1620, 1852, 2083, 2315]),
    ("def_", [408, 466, 525, 583], [510, 583, 656, 729]),
    ("eleMas", [1306, 1492, 1679, 1865], [1632, 1865, 2098, 2331]),
    ("enerRech_", [363, 414, 466, 518], [453, 518, 583, 648]),
    ("critRate_", [218, 249, 280, 311], [272, 311, 350, 389]),
    ("critDMG_", [435, 497, 560, 622], [544, 622, 699, 777]),
];

pub fn check(file: &File) -> Check {
    let mut check = Check::new(Topic::Gear);
    let Some(build) = &file.build else {
        check.unchecked = file.team.len();
        return check;
    };
    for character in &build.characters {
        let name = character.key.clone();
        let problem = Problem::ImpossibleCharacter { name };
        check.note(None, (!possible_character(character)).then_some(problem));
    }
    let mut worn = HashSet::new();
    for weapon in &build.weapons {
        let problem = if !possible_weapon(weapon) {
            let name = weapon.key.clone();
            Some(Problem::ImpossibleWeapon { name })
        } else {
            twice(&mut worn, &weapon.location, "weapon")
        };
        check.note(None, problem);
    }
    for artifact in &build.artifacts {
        let problem = match possible_artifact(artifact) {
            Some(false) => Some(Problem::ImpossibleArtifact {
                owner: artifact.location.clone(),
                slot: artifact.slot_key.clone(),
            }),
            _ => twice(&mut worn, &artifact.location, &artifact.slot_key),
        };
        if problem.is_none() && possible_artifact(artifact).is_none() {
            check.unchecked += 1;
        } else {
            check.note(None, problem);
        }
    }
    check
}

fn twice<'a>(
    worn: &mut HashSet<(&'a str, &'a str)>,
    owner: &'a str,
    slot: &'a str,
) -> Option<Problem> {
    (!owner.is_empty() && !worn.insert((owner, slot))).then(|| Problem::TwiceTheSlot {
        owner: owner.into(),
        slot: slot.into(),
    })
}

fn ascended(level: u32, ascension: u32, max: u32) -> bool {
    let Some(cap) = CAPS.get(ascension as usize) else {
        return false;
    };
    let cap = if *cap == 90 { max } else { *cap };
    let least = match ascension {
        0 => 1,
        _ => CAPS[ascension as usize - 1],
    };
    (least..=cap).contains(&level)
}

fn possible_character(character: &Character) -> bool {
    let talents = &character.talent;
    ascended(character.level, character.ascension, MAX_LEVEL)
        && character.constellation <= 6
        && [talents.auto, talents.skill, talents.burst]
            .iter()
            .all(|level| (1..=10).contains(level))
}

fn possible_weapon(weapon: &Weapon) -> bool {
    ascended(weapon.level, weapon.ascension, 90) && (1..=5).contains(&weapon.refinement)
}

fn main_stats(slot: &str) -> &'static [&'static str] {
    match slot {
        "flower" => &["hp"],
        "plume" => &["atk"],
        "sands" => &["hp_", "atk_", "def_", "eleMas", "enerRech_"],
        "goblet" => &[
            "hp_",
            "atk_",
            "def_",
            "eleMas",
            "physical_dmg_",
            "pyro_dmg_",
            "hydro_dmg_",
            "dendro_dmg_",
            "electro_dmg_",
            "cryo_dmg_",
            "anemo_dmg_",
            "geo_dmg_",
        ],
        "circlet" => &[
            "hp_",
            "atk_",
            "def_",
            "eleMas",
            "critRate_",
            "critDMG_",
            "heal_",
        ],
        _ => &[],
    }
}

/// `None` below 4 stars, whose substats are not in `ROLLS`.
fn possible_artifact(artifact: &Artifact) -> Option<bool> {
    let subs = &artifact.substats;
    let distinct: HashSet<&str> = subs.iter().map(|sub| sub.key.as_str()).collect();
    let main = artifact.main_stat_key.as_str();
    if !main_stats(&artifact.slot_key).contains(&main)
        || distinct.len() != subs.len()
        || distinct.contains(main)
        || subs.len() > 4
        || !(1..=5).contains(&artifact.rarity)
    {
        return Some(false);
    }
    // How many substats it can start with.
    let (start, max) = match artifact.rarity {
        5 => (3..=4, 20),
        4 => (2..=3, 16),
        _ => return None,
    };
    if artifact.level > max {
        return Some(false);
    }
    let gained = artifact.level as usize / 4;
    Some(start.into_iter().any(|start: usize| {
        let rolls = start + gained;
        subs.len() == rolls.min(4) && reaches(subs, artifact.rarity, rolls)
    }))
}

/// Whether these values can come from that many rolls in all.
fn reaches(subs: &[Sub], rarity: u32, rolls: usize) -> bool {
    let mut totals = BTreeSet::from([0]);
    for sub in subs {
        let counts = roll_counts(sub, rarity, rolls);
        totals = totals
            .iter()
            .flat_map(|total| counts.iter().map(move |count| total + count))
            .collect();
    }
    totals.contains(&rolls)
}

fn roll_counts(sub: &Sub, rarity: u32, most: usize) -> Vec<usize> {
    let Some((key, four, five)) = ROLLS.iter().find(|(key, ..)| *key == sub.key) else {
        return Vec::new();
    };
    let tiers = if rarity == 5 { five } else { four };
    // Shown in tenths of a percent, or in whole points.
    let step = if key.ends_with('_') { 10 } else { 100 };
    let shown = (sub.value * 100.0 / f64::from(step)).round() as u32;
    let mut sums = BTreeSet::from([0]);
    let mut counts = Vec::new();
    for count in 1..=most {
        sums = sums
            .iter()
            .flat_map(|sum| tiers.iter().map(move |tier| sum + tier))
            .collect();
        if sums.iter().any(|sum| (sum + step / 2) / step == shown) {
            counts.push(count);
        }
    }
    counts
}
