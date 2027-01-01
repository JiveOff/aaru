//! Bosses whose resistances all change at once during a fight, which no buff tells: found from
//! the hits themselves. What it explains is inferred, never confirmed.

use std::collections::HashMap;

use super::member::Member;
use super::scene::Scene;
use super::{GUESSED, MOST_GUESSES, resisted, verdict};
use crate::tables::Tables;

/// The changes that are tried, in tenths. A smaller one, or a lower resistance, was never seen in
/// the game, and would explain hits that are only 5% or 50% too high.
fn changes() -> impl Iterator<Item = i32> {
    (-5..=40).filter(|change: &i32| *change == 0 || change.abs() >= 3)
}

/// What a hit says for a change that explains it, and against one that does not. One that only
/// fits a guess says nothing.
const FITS: i32 = 2;
const MISSES: i32 = -1;
/// What a change must be worth, and the same to change back.
const COST: i32 = 3 * FITS;

/// The change of resistance of each hit that has one, by its place in the strikes.
pub(super) fn find(scene: &Scene, tables: &Tables) -> HashMap<usize, f64> {
    let team = scene.file.team.iter();
    let members: Vec<_> = team.filter_map(|m| Member::new(scene, tables, m)).collect();
    let mut by_enemy: HashMap<&str, Vec<(usize, Vec<i32>)>> = HashMap::new();
    for (place, strike) in scene.strikes.iter().enumerate() {
        let member = members.iter().find(|member| member.owns(strike.blow));
        let Some(member) = member.filter(|_| !strike.absorbed) else {
            continue;
        };
        let element = strike.blow.element.as_deref();
        let usual = element.and_then(|e| scene.resistance(strike, e));
        let (_, tried) = verdict(scene, member, place);
        let hits = by_enemy.entry(&strike.blow.to).or_default();
        // The others say nothing, but have the change too.
        let Some(usual) = usual.filter(|_| tried.amounts.len() <= MOST_GUESSES) else {
            hits.push((place, Vec::new()));
            continue;
        };
        let says = changes().map(|change| {
            let share = resisted(usual + f64::from(change) / 10.0) / resisted(usual);
            let near = |amount: &f64| (strike.blow.damage / (amount * share) - 1.0).abs();
            let fits = tried.amounts.iter().position(|a| near(a) <= GUESSED);
            match fits {
                Some(index) if index < tried.sure => FITS,
                Some(_) => 0,
                None if change == 0 => 0,
                None => MISSES,
            }
        });
        hits.push((place, says.collect()));
    }
    let all = by_enemy.into_values().flat_map(|hits| best(&hits));
    all.filter(|(_, change)| *change != 0)
        .map(|(place, change)| (place, f64::from(change) / 10.0))
        .collect()
}

/// The changes that explain the most hits, each one having to be worth it.
fn best(hits: &[(usize, Vec<i32>)]) -> Vec<(usize, i32)> {
    let start = changes().map(|change| if change == 0 { 0 } else { -COST });
    let mut scores: Vec<i32> = start.collect();
    let mut from: Vec<Vec<usize>> = Vec::new();
    let usual = changes().position(|change| change == 0).unwrap_or(0);
    // Of equals, the usual resistance.
    let top = |scores: &[i32]| {
        let all = scores.iter().copied().enumerate();
        all.max_by_key(|(index, score)| (*score, *index == usual))
            .unwrap_or((usual, 0))
    };
    for (_, says) in hits {
        let (leader, score) = top(&scores);
        let mut came = Vec::new();
        for (index, own) in scores.iter_mut().enumerate() {
            let moves = score - COST > *own;
            came.push(if moves { leader } else { index });
            *own = (*own).max(score - COST) + says.get(index).copied().unwrap_or_default();
        }
        from.push(came);
    }
    let (mut state, _) = top(&scores);
    let all: Vec<i32> = changes().collect();
    let mut found = Vec::new();
    for ((place, _), came) in hits.iter().zip(&from).rev() {
        found.extend(all.get(state).map(|change| (*place, *change)));
        state = came.get(state).copied().unwrap_or(state);
    }
    found
}
