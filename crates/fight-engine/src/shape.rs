//! Names and order of the events.

use std::collections::HashSet;

use crate::file::{ALLY, File, What};
use crate::report::{Check, Problem, Topic};

pub fn check(file: &File) -> Check {
    let mut check = Check::new(Topic::Shape);
    let team = file.team.iter().map(|m| m.name.as_str());
    let enemies = file.enemies.iter().map(|e| e.name.as_str());
    let known: HashSet<&str> = team.chain(enemies).collect();
    let mut latest = i64::MIN;
    for (index, event) in file.events.iter().enumerate() {
        let (from, to) = match &event.what {
            What::Hit(blow) | What::Absorbed(blow) => (blow.from.as_deref(), blow.to.as_str()),
            What::Hp(level)
            | What::Energy(level)
            | What::SpecialEnergy(level)
            | What::Bond(level) => (None, level.of.as_str()),
            What::Buff(buff) => (buff.from.as_deref(), buff.to.as_str()),
            What::Press { by, .. } | What::Move { by, .. } => (None, by.as_str()),
            What::Cooldown(change) => (None, change.of.as_str()),
            What::Swap { to } => (None, to.as_str()),
            What::Reaction { .. } | What::Application { .. } | What::Heal { .. } | What::Other => {
                continue;
            }
        };
        let stranger = from
            .filter(|from| *from != ALLY)
            .into_iter()
            .chain([to])
            .find(|name| !known.contains(name));
        let problem = if event.t < latest {
            Some(Problem::OutOfOrder)
        } else if let Some(name) = stranger {
            Some(Problem::UnknownRef { name: name.into() })
        } else {
            match &event.what {
                What::Hit(blow) | What::Absorbed(blow) if blow.damage <= 0.0 => {
                    Some(Problem::BadDamage {
                        damage: blow.damage,
                    })
                }
                _ => None,
            }
        };
        latest = latest.max(event.t);
        check.note(Some((index, event.t)), problem);
    }
    check
}
