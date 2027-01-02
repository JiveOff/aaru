//! A burst never comes back before the end of its cooldown. Its energy tells when it was used:
//! a press alone does not say that something came out of it.

use std::collections::HashMap;

use crate::file::{File, What};
use crate::report::{Check, Problem, Topic};
use crate::tables::{Cooldown, Tables};

/// Between the press of a burst and the energy that it takes.
const PRESS: i64 = 1500;
/// What the network and hitlag can take from the time between two uses. The closest of 185 real
/// ones came 58 ms after the end of its cooldown.
const LATE: i64 = 300;
/// Two Anemo characters in a team of four.
const RESONANCE: f64 = 0.95;
/// Where nothing else is known to shorten cooldowns. Domains and events can, without the file
/// telling it, and have no mode.
const SURE: [&str; 1] = ["stygian"];

pub fn check(file: &File, tables: &Tables) -> Check {
    let mut check = Check::new(Topic::Cooldowns);
    let mut uses: HashMap<(&str, u64), i64> = HashMap::new();
    for (index, event) in file.events.iter().enumerate() {
        let (What::Energy(level) | What::SpecialEnergy(level)) = &event.what else {
            continue;
        };
        if level.cause.as_deref() != Some("burst") {
            continue;
        }
        let Some(talent) = pressed(file, index, &level.of) else {
            check.unchecked += 1;
            continue;
        };
        // The first one has nothing to be compared with.
        let Some(before) = uses.insert((&level.of, talent), event.t) else {
            continue;
        };
        let Some(cooldown) = tables.cooldowns.talents.get(&talent) else {
            check.unchecked += 1;
            continue;
        };
        let waited = event.t - before + LATE;
        if waited as f64 >= cooldown.seconds * 1000.0 {
            check.note(None, None);
        } else if can_be_shortened(file, tables, cooldown, waited) {
            check.unchecked += 1;
        } else {
            let problem = Problem::TooSoon {
                waited: (event.t - before) as f64 / 1000.0,
                cooldown: cooldown.seconds,
            };
            check.note(Some((index, event.t)), Some(problem));
        }
    }
    check
}

/// The burst that took the energy.
fn pressed(file: &File, index: usize, name: &str) -> Option<u64> {
    let at = file.events[index].t;
    let before = file.events[..index].iter().rev();
    before
        .take_while(|event| event.t >= at - PRESS)
        .find_map(|event| match &event.what {
            What::Press { by, action, skill } if by == name && action == "burst" => *skill,
            _ => None,
        })
}

fn can_be_shortened(file: &File, tables: &Tables, cooldown: &Cooldown, waited: i64) -> bool {
    let mode = file.mode.as_ref().map(|mode| mode.name.as_str());
    if !mode.is_some_and(|mode| SURE.contains(&mode)) {
        return true;
    }
    let team = || file.team.iter().filter_map(|member| member.key.as_deref());
    // A team with someone unknown, such as the Traveler.
    let known = team().filter_map(|key| tables.characters.get(key));
    if known.clone().count() < file.team.len() {
        return true;
    }
    let anemo = known.filter(|member| member.element.as_deref() == Some("anemo"));
    let resonance = file.team.len() >= 4 && anemo.count() >= 2 && !cooldown.fixed;
    if resonance && waited as f64 >= cooldown.seconds * RESONANCE * 1000.0 {
        return true;
    }
    let constellation = |key: &str| {
        let build = file.build.as_ref()?;
        let mut characters = build.characters.iter();
        Some(characters.find(|c| c.key == key)?.constellation)
    };
    let anyone = tables.cooldowns.anyone.get(&cooldown.kind);
    let mut who = cooldown
        .shortened
        .iter()
        .chain(anyone.into_iter().flatten());
    who.any(|(key, needed)| {
        team().any(|member| member == key)
            && constellation(key).is_none_or(|constellation| constellation >= *needed)
    })
}
