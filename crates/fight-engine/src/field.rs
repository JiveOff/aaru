//! Only the character on the field attacks, dashes or uses a talent.

use crate::file::{File, What};
use crate::report::{Check, Problem, Topic};

/// The game and the server do not tell a swap at the same moment.
const MARGIN_MS: i64 = 500;

pub fn check(file: &File) -> Check {
    let mut check = Check::new(Topic::Field);
    let swaps: Vec<(i64, &str)> = file
        .events
        .iter()
        .filter_map(|event| match &event.what {
            What::Swap { to } => Some((event.t, to.as_str())),
            _ => None,
        })
        .collect();
    for (index, event) in file.events.iter().enumerate() {
        let (What::Press { by, .. } | What::Move { by, .. }) = &event.what else {
            continue;
        };
        let (from, to) = (
            event.t.saturating_sub(MARGIN_MS),
            event.t.saturating_add(MARGIN_MS),
        );
        let start = swaps.iter().rposition(|(t, _)| *t <= from);
        let near = swaps[start.unwrap_or(0)..]
            .iter()
            .take_while(|(t, _)| *t <= to);
        if near.clone().any(|(_, name)| name == by) {
            check.note(Some((index, event.t)), None);
        } else if start.is_none() {
            check.unchecked += 1;
        } else {
            let problem = Problem::NotOnField { name: by.clone() };
            check.note(Some((index, event.t)), Some(problem));
        }
    }
    check
}
