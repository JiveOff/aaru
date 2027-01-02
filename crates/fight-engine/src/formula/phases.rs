//! Bosses whose resistances all change at once during a fight, which no buff tells: found from
//! the hits themselves, among the changes known for that boss (`[[phases]]`). What it explains is
//! inferred, never confirmed.

use std::collections::HashMap;

use super::member::Member;
use super::rules::RULES;
use super::scene::Scene;
use super::{GUESSED, MOST_GUESSES, resisted, verdict};
use crate::tables::Tables;

/// What a hit says for a change that explains it, and against one that does not. One that only
/// fits a guess says nothing.
const FITS: i32 = 200;
const MISSES: i32 = -100;
/// The same for a hit with too many guesses: only to choose between changes that are worth the same.
const HINTS: i32 = 1;
/// What a change must be worth, and the same to change back.
const COST: i32 = 3 * FITS;
/// From raised to weaker, once the raised ones have explained something: the usual course of the
/// bosses that have both, seen in every fight that goes that far.
const BREAKS: i32 = FITS;

/// The change of resistance of each hit that has one, by its place in the strikes.
pub(super) fn find(scene: &Scene, tables: &Tables) -> HashMap<usize, f64> {
    let team = scene.file.team.iter();
    let members: Vec<_> = team.filter_map(|m| Member::new(scene, tables, m)).collect();
    let mut by_enemy: HashMap<&str, Vec<(usize, Vec<i32>)>> = HashMap::new();
    for (place, strike) in scene.strikes.iter().enumerate() {
        let Some(changes) = changes(scene, &strike.blow.to) else {
            continue;
        };
        let member = members.iter().find(|member| member.owns(strike.blow));
        let Some(member) = member.filter(|_| !strike.absorbed) else {
            continue;
        };
        let element = strike.blow.element.as_deref();
        let usual = element.and_then(|e| scene.resistance(strike, e));
        let (_, tried) = verdict(scene, member, place);
        let hits = by_enemy.entry(&strike.blow.to).or_default();
        let has_many = tried.amounts.len() > MOST_GUESSES;
        // The others say nothing, but have the change too.
        let Some(usual) = usual else {
            hits.push((place, Vec::new()));
            continue;
        };
        let says = changes.iter().map(|&change| {
            let share = resisted(usual + change) / resisted(usual);
            let near = |amount: &f64| (strike.blow.damage / (amount * share) - 1.0).abs();
            let fits = tried.amounts.iter().position(|a| near(a) <= GUESSED);
            match fits {
                _ if has_many => HINTS * i32::from(fits.is_some()),
                Some(index) if index < tried.sure => FITS,
                Some(_) => 0,
                None => MISSES,
            }
        });
        hits.push((place, says.collect()));
    }
    let all = by_enemy.into_iter().flat_map(|(enemy, hits)| {
        let changes = changes(scene, enemy).unwrap_or_default();
        best(&hits, &changes)
    });
    all.filter(|(_, change)| *change != 0.0).collect()
}

/// The usual resistance, then the changes known for an enemy.
fn changes(scene: &Scene, enemy: &str) -> Option<Vec<f64>> {
    let kind = scene.enemy(enemy)?.id? / 100;
    let mut rules = RULES.phases.iter();
    let rule = rules.find(|rule| rule.of.contains(&kind))?;
    Some(
        std::iter::once(0.0)
            .chain(rule.changes.iter().copied())
            .collect(),
    )
}

/// Whether the resistances of an enemy can change without the file telling it.
pub(super) fn can_change(scene: &Scene, enemy: &str) -> bool {
    changes(scene, enemy).is_some()
}

/// A boss can lose its defence a moment before it is weaker: the hit in between, if there is one, has
/// the usual resistance.
fn pass_usual(hits: &[(usize, Vec<i32>)], changes: &[f64], found: &mut [(usize, f64)]) {
    let says = |place: usize, change: f64| {
        let index = changes.iter().position(|known| *known == change)?;
        hits.get(place)?.1.get(index).copied()
    };
    for after in 1..found.len() {
        let (Some(&(_, raised)), Some(&(_, weak))) = (found.get(after - 1), found.get(after))
        else {
            continue;
        };
        if raised <= 0.0 || weak >= 0.0 {
            continue;
        }
        let near = [(after - 1, raised), (after, weak)];
        let between = near
            .iter()
            .find(|(place, change)| says(*place, 0.0) > says(*place, *change));
        if let Some(hit) = between.and_then(|(place, _)| found.get_mut(*place)) {
            hit.1 = 0.0;
        }
    }
}

/// The changes that explain the most hits, each one having to be worth it.
fn best(hits: &[(usize, Vec<i32>)], changes: &[f64]) -> Vec<(usize, f64)> {
    // Some appear with their resistances raised, before they fight.
    let start = |change: &f64| if *change < 0.0 { i32::MIN / 2 } else { 0 };
    let mut scores: Vec<i32> = changes.iter().map(start).collect();
    // Whether something was explained on the way.
    let mut explained = vec![false; changes.len()];
    let mut from: Vec<Vec<usize>> = Vec::new();
    // Of equals, the usual resistance.
    let top = |scores: &[i32]| {
        let all = scores.iter().copied().enumerate();
        all.max_by_key(|(index, score)| (*score, *index == 0))
            .unwrap_or((0, 0))
    };
    for (_, says) in hits {
        let any = top(&scores);
        // A boss gets weaker once its defence is broken, never from the start: damage that is all
        // too high would fit.
        let seen = scores.iter().zip(&explained);
        let seen: Vec<i32> = seen
            .map(|(s, e)| if *e { *s } else { i32::MIN / 2 })
            .collect();
        let broken = (top(&seen), true);
        let any = (any, explained.get(any.0).copied().unwrap_or_default());
        let mut came = Vec::new();
        let states = scores.iter_mut().zip(&mut explained).zip(changes);
        for (index, ((own, explained), change)) in states.enumerate() {
            let ((leader, score), before) = if *change < 0.0 { broken } else { any };
            let breaks = *change < 0.0 && changes.get(leader).is_some_and(|from| *from > 0.0);
            let cost = if breaks { BREAKS } else { COST };
            let moves = score - cost > *own;
            came.push(if moves { leader } else { index });
            if moves {
                (*own, *explained) = (score - cost, before);
            }
            let says = says.get(index).copied().unwrap_or_default();
            *own += says;
            *explained |= says == FITS;
        }
        from.push(came);
    }
    let (mut state, _) = top(&scores);
    let mut found = Vec::new();
    for ((place, _), came) in hits.iter().zip(&from).rev() {
        found.extend(changes.get(state).map(|change| (*place, *change)));
        state = came.get(state).copied().unwrap_or(state);
    }
    found.reverse();
    pass_usual(hits, changes, &mut found);
    found
}
