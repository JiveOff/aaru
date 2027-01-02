//! A skill or a burst never comes back before the end of its cooldown. A press alone does not say
//! that something came out of it: the energy of a burst does, and the start of a skill's cooldown.

use std::collections::{HashMap, HashSet};

use crate::file::{File, Recharge, What};
use crate::report::{Check, Problem, Topic, Wait};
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

/// What is known of a cooldown, at the soonest.
#[derive(Default)]
struct Clock {
    used: i64,
    /// When all its charges are back.
    full: i64,
    /// Something changed it, without the file telling how much.
    unsure: bool,
}

type Clocks<'a> = HashMap<(&'a str, u64), Clock>;

pub fn check(file: &File, tables: &Tables) -> Check {
    let mut check = Check::new(Topic::Cooldowns);
    let mut clocks = Clocks::new();
    // Some skills start the cooldown of two at once.
    let mut noted = (String::new(), i64::MIN);
    for (index, event) in file.events.iter().enumerate() {
        let (of, talent) = match &event.what {
            What::Cooldown(change) if !change.start => {
                shorten(&mut clocks, tables, change, event.t);
                continue;
            }
            // A skill without a cooldown can have a start.
            What::Cooldown(Recharge { of, skill, .. }) => match skill {
                Some(skill) if is_skill(tables, *skill) => (of, *skill),
                _ => continue,
            },
            What::Energy(level) | What::SpecialEnergy(level)
                if level.cause.as_deref() == Some("burst") =>
            {
                let Some(talent) = pressed(file, index, &level.of) else {
                    check.unchecked += 1;
                    continue;
                };
                (&level.of, talent)
            }
            _ => continue,
        };
        let Some(cooldown) = tables.cooldowns.talents.get(&talent) else {
            check.unchecked += 1;
            continue;
        };
        let whole = (cooldown.seconds * 1000.0) as i64;
        let fresh = Clock {
            used: event.t,
            full: event.t + whole,
            unsure: false,
        };
        // The first one has nothing to be compared with.
        let Some(clock) = clocks.get_mut(&(of.as_str(), talent)) else {
            clocks.insert((of, talent), fresh);
            continue;
        };
        let early = clock.full - (i64::from(cooldown.charges) - 1) * whole - event.t - LATE;
        let waited = (event.t - clock.used) as f64 / 1000.0;
        let unsure = clock.unsure;
        let left = (clock.full - LATE - event.t).max(0);
        *clock = fresh;
        if early <= 0 {
            clock.full += left;
        }
        if noted == (of.clone(), event.t) {
            continue;
        }
        noted = (of.clone(), event.t);
        if early <= 0 {
            check.note(None, None);
        } else if unsure || can_be_shortened(file, tables, cooldown, (of, early)) {
            check.unchecked += 1;
        } else {
            let problem = Problem::TooSoon(Wait {
                kind: cooldown.kind.clone(),
                waited,
                cooldown: cooldown.seconds,
            });
            check.note(Some((index, event.t)), Some(problem));
        }
    }
    check
}

fn is_skill(tables: &Tables, talent: u64) -> bool {
    let cooldown = tables.cooldowns.talents.get(&talent);
    cooldown.is_some_and(|cooldown| cooldown.kind == "skill")
}

fn shorten(clocks: &mut Clocks, tables: &Tables, change: &Recharge, at: i64) {
    for ((of, talent), clock) in clocks {
        let Some(cooldown) = tables.cooldowns.talents.get(talent) else {
            continue;
        };
        let named = change.skill.is_none_or(|skill| skill == *talent);
        if *of != change.of || cooldown.kind != change.action || !named {
            continue;
        }
        let added = match (change.seconds, change.share) {
            (Some(seconds), _) => seconds,
            (None, Some(share)) => share * cooldown.seconds,
            (None, None) => 0.0,
        };
        if change.reset {
            clock.full = at;
        } else if added == 0.0 {
            clock.unsure = true;
        } else {
            // What makes it longer may come once it is over.
            clock.full += (added.min(0.0) * 1000.0) as i64;
        }
    }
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

/// Whether something that the file does not tell can have given `early` ms.
fn can_be_shortened(
    file: &File,
    tables: &Tables,
    cooldown: &Cooldown,
    (name, early): (&str, i64),
) -> bool {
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
    let taken = f64::from(cooldown.charges) * cooldown.seconds * (1.0 - RESONANCE) * 1000.0;
    if resonance && early as f64 <= taken {
        return true;
    }
    if cooldown.kind == "skill" && wears_any(file, name, &tables.cooldowns.gear) {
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

/// Yes if the file does not tell what they wear.
fn wears_any(file: &File, name: &str, gear: &HashSet<String>) -> bool {
    let mut team = file.team.iter();
    let member = team.find(|member| member.name == name);
    let (Some(key), Some(build)) = (member.and_then(|m| m.key.as_ref()), &file.build) else {
        return true;
    };
    let mut weapons = build.weapons.iter().filter(|w| w.location == *key);
    let mut artifacts = build.artifacts.iter().filter(|a| a.location == *key);
    weapons.clone().next().is_none()
        || weapons.any(|weapon| gear.contains(&weapon.key))
        || artifacts.any(|artifact| gear.contains(&artifact.set_key))
}
