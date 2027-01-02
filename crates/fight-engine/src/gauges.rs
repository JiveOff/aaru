//! HP and energy of the team: each amount is the one before plus what was gained.

use std::collections::HashMap;

use crate::file::{File, Level, What};
use crate::report::{Check, Problem, Topic};

/// What gains that the file misses can add to a special energy: 5 over 0.8 s in a recording.
const MISSED: f64 = 10.0;

pub fn check(file: &File) -> Check {
    let mut check = Check::new(Topic::Gauges);
    let team: HashMap<&str, Option<f64>> = file
        .team
        .iter()
        .map(|m| (m.name.as_str(), m.special_energy.as_ref().map(|s| s.burst)))
        .collect();
    let mut known: HashMap<(u8, &str), f64> = HashMap::new();
    for (index, event) in file.events.iter().enumerate() {
        let (gauge, level) = match &event.what {
            What::Hp(level) => (0, level),
            What::Energy(level) => (1, level),
            What::SpecialEnergy(level) => (2, level),
            What::Bond(level) => (3, level),
            _ => continue,
        };
        let Some(special) = team.get(level.of.as_str()) else {
            continue;
        };
        let needed = if gauge == 2 { *special } else { level.max };
        let before = known.insert((gauge, &level.of), level.value);
        let problem = problem(level, before, needed);
        let missed = gauge == 2
            && matches!(problem, Some(Problem::BadSum { expected, value })
                if value > expected && value - expected <= MISSED);
        if missed || problem.is_none() && (before.is_none() || level.change.is_none()) {
            check.unchecked += 1;
        } else {
            check.note(Some((index, event.t)), problem);
        }
    }
    check
}

fn problem(level: &Level, before: Option<f64>, needed: Option<f64>) -> Option<Problem> {
    let value = level.value;
    // Each amount is rounded to hundredths.
    let margin = 0.03 + value.abs() * 3e-7;
    if value < -margin || level.max.is_some_and(|max| value > max + margin) {
        return Some(Problem::OutOfRange { value });
    }
    let (before, change) = (before?, level.change?);
    let expected = before + change;
    if (expected - value).abs() > margin {
        return Some(Problem::BadSum { expected, value });
    }
    let needed = needed.filter(|_| level.cause.as_deref() == Some("burst"))?;
    (before + margin < needed).then_some(Problem::BurstWithoutEnergy {
        had: before,
        needed,
    })
}
