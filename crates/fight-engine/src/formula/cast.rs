//! Effects that an action gives to the team and that a file does not tell: a hit can have them or
//! not.

use std::collections::HashMap;

use super::rules::{Cast, RULES};
use super::stats::Sheet;
use crate::file::{Ability, Buff, File, What};

/// How many of the team raise the Moonsign.
pub(super) fn moonsign(file: &File) -> usize {
    let keys = file.team.iter().filter_map(|member| member.key.as_ref());
    keys.filter(|key| RULES.moonsign.contains(key)).count()
}

pub(super) fn buffs(
    file: &File,
    sheets: &HashMap<&str, Sheet>,
    told: &[(i64, Buff)],
) -> Vec<(i64, Buff)> {
    let moon = moonsign(file);
    let is_told = |rule: &&Cast| told.iter().any(|(_, buff)| rule.ability.is(&buff.ability));
    let rules = RULES.cast.iter().filter(|rule| !is_told(rule));
    rules
        .filter(|rule| moon >= rule.moonsign)
        .flat_map(|rule| given(file, sheets, rule))
        .collect()
}

fn given(file: &File, sheets: &HashMap<&str, Sheet>, rule: &Cast) -> Vec<(i64, Buff)> {
    let giver = file.team.iter().find(|m| m.key.as_ref() == Some(&rule.of));
    let giver = giver.filter(|giver| {
        let sheet = sheets.get(giver.name.as_str());
        sheet.is_some_and(|sheet| sheet.character.ascension >= rule.ascension)
    });
    let Some(giver) = giver else {
        return Vec::new();
    };
    let pressed = |wanted: &str| {
        let events = file.events.iter();
        let times = events.filter_map(|event| match &event.what {
            What::Press { by, action, .. } if *by == giver.name && action == wanted => {
                Some(event.t)
            }
            _ => None,
        });
        times.collect::<Vec<_>>()
    };
    let mut starts = pressed(&rule.press);
    let again = rule.renewed.as_deref().map(pressed).unwrap_or_default();
    let soon = |t: &i64| {
        starts
            .iter()
            .any(|start| (1..=rule.lasts).contains(&(t - start)))
    };
    let again: Vec<_> = again.into_iter().filter(soon).collect();
    starts.extend(again);
    starts.sort_unstable();
    let next = starts.iter().skip(1).copied().chain([i64::MAX]);
    let times = starts.iter().zip(next);
    times
        .flat_map(|(t, next)| {
            file.team.iter().map(move |to| {
                let buff = Buff {
                    from: Some(giver.name.clone()),
                    to: to.name.clone(),
                    ability: Ability::numbered(rule.ability.hash()),
                    until: Some(next.min(t + rule.lasts)),
                    hits: rule.hits,
                    only: Some("enemy".to_owned()),
                    stats: rule.stats.clone(),
                    ..Buff::default()
                };
                (*t, buff)
            })
        })
        .collect()
}
