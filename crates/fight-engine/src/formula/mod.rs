//! The damage of each hit, worked out again from the gear, the talents, the buffs and the
//! enemy, with the game's own formulas.

mod expression;
mod member;
mod rules;
mod scene;
mod stats;

use std::collections::HashMap;

use crate::file::{Blow, File};
use crate::report::{Check, Problem, Topic};
use crate::tables::Tables;
use member::{Member, Recipe};
use rules::RULES;
use scene::{Scene, Strike};

/// The substats of a GOOD object are rounded: 0.3% in the worst case.
const TOLERANCE: f64 = 0.005;
/// When part of the formula is a guess among a few values: 0.04% is the most that was seen.
const GUESSED: f64 = 0.001;
/// With more different amounts than that, one would fit by chance.
const MOST_GUESSES: usize = 16;
/// The game's data does not tell apart the hits of an ability: with more amounts than that,
/// they must fit as well as a guess.
const MOST_HITS: usize = 4;
/// Share of a character's hits that must be right before the others say something. Below it,
/// the file lacks a buff, or the formula does not hold for this fight.
const TRUSTED: f64 = 0.9;
/// And how many, at least.
const ENOUGH: usize = 10;

enum Verdict {
    Right,
    Inferred,
    Wrong(f64),
    Unknown,
}

pub fn check(file: &File, tables: &Tables) -> Check {
    let mut check = Check::new(Topic::Formula);
    let scene = Scene::new(file, tables);
    let team = file.team.iter();
    let members: Vec<_> = team
        .filter_map(|member| Member::new(&scene, tables, member))
        .collect();
    let unread = file.team.iter().any(|member| {
        let key = member.key.as_ref();
        key.is_none_or(|key| RULES.unread.contains(key))
    });
    let hits = || {
        scene
            .strikes
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.absorbed)
    };
    for member in &members {
        let mut tally = Tally::default();
        for (place, strike) in hits().filter(|(_, s)| member.owns(s.blow)) {
            let verdict = verdict(&scene, member, place);
            tally.add(&mut check, strike, verdict);
        }
        tally.judge(&mut check, member.is_tried() && !unread);
    }
    let known = |blow: &Blow| members.iter().any(|member| member.owns(blow));
    check.unchecked += hits().filter(|(_, s)| !known(s.blow)).count();
    check
}

/// The hits of one character.
#[derive(Default)]
struct Tally<'s, 'a> {
    right: usize,
    inferred: usize,
    by_ability: HashMap<Option<u64>, usize>,
    wrong: Vec<(&'s Strike<'a>, f64)>,
}

impl<'s, 'a> Tally<'s, 'a> {
    fn add(&mut self, check: &mut Check, strike: &'s Strike<'a>, verdict: Verdict) {
        match verdict {
            Verdict::Right => {
                self.right += 1;
                let ability = strike.blow.ability.hash();
                *self.by_ability.entry(ability).or_default() += 1;
            }
            Verdict::Inferred => self.inferred += 1,
            Verdict::Wrong(expected) => self.wrong.push((strike, expected)),
            Verdict::Unknown => check.unchecked += 1,
        }
    }

    fn judge(self, check: &mut Check, tried: bool) {
        check.confirmed += self.right;
        check.inferred += self.inferred;
        let computed = self.right + self.inferred + self.wrong.len();
        let trusted = tried
            && self.right >= ENOUGH
            && (self.right + self.inferred) as f64 >= computed as f64 * TRUSTED;
        let mut wrong_by_ability: HashMap<_, usize> = HashMap::new();
        for (strike, _) in &self.wrong {
            *wrong_by_ability
                .entry(strike.blow.ability.hash())
                .or_default() += 1;
        }
        for (strike, expected) in self.wrong {
            let ability = strike.blow.ability.hash();
            // An attack that is mostly wrong is one that the formula does not fit.
            let fits = self.by_ability.get(&ability) >= wrong_by_ability.get(&ability);
            if trusted && fits {
                let damage = strike.blow.damage;
                let problem = Problem::WrongDamage { expected, damage };
                check.note(Some((strike.index, strike.t)), Some(problem));
            } else {
                check.unchecked += 1;
            }
        }
    }
}

fn verdict(scene: &Scene, member: &Member, place: usize) -> Verdict {
    let Some(strike) = scene.strikes.get(place) else {
        return Verdict::Unknown;
    };
    let damage = strike.blow.damage;
    let gap = |expected: f64| (damage / expected - 1.0).abs();
    let (recipes, mut whole) = member.recipes(place);
    let mut known: Vec<f64> = Vec::new();
    let mut guesses: Vec<f64> = Vec::new();
    for recipe in &recipes {
        let Some(expected) = expected(scene, member, place, recipe) else {
            whole = false;
            continue;
        };
        whole &= recipe.sure || recipe.at != recipes[0].at;
        let amounts = if recipe.sure {
            &mut known
        } else {
            &mut guesses
        };
        if !amounts.iter().any(|a| (a / expected - 1.0).abs() < GUESSED) {
            amounts.push(expected);
        }
    }
    let fits = |amounts: &[f64], within| amounts.iter().any(|&amount| gap(amount) <= within);
    let close = if known.len() > MOST_HITS {
        GUESSED
    } else {
        TOLERANCE
    };
    if fits(&known, close) {
        return Verdict::Right;
    }
    if fits(&guesses, GUESSED) && guesses.len() <= MOST_GUESSES {
        return Verdict::Inferred;
    }
    let closest = known.into_iter().min_by(|a, b| gap(*a).total_cmp(&gap(*b)));
    match closest {
        Some(expected) if whole && !fits(&guesses, TOLERANCE) => Verdict::Wrong(expected),
        _ => Verdict::Unknown,
    }
}

/// `None` if something is not known.
fn expected(scene: &Scene, member: &Member, place: usize, recipe: &Recipe) -> Option<f64> {
    let strike = scene.strikes.get(place)?;
    let blow = strike.blow;
    let element = blow.element.as_deref()?;
    let from = blow.from.as_deref()?;
    let sheet = scene.sheet(from)?;
    let kind = strike.action.or(recipe.attack.kind.as_deref());
    let given = scene.on_hit(place, kind)?;
    let crit = if blow.crit? {
        1.0 + sheet.get("critDMG_")
            + scene.plain("crit_damage", from, recipe.at)?
            + given.crit_damage
            + recipe.crit_damage
    } else {
        1.0
    };
    let resisted = resisted(scene.resistance(&blow.to, element, strike.t)?);
    if let Some(reaction) = &recipe.attack.direct {
        let mastery = scene.stat("@em", from, recipe.at)?;
        let multiplier = scene.latest(&format!("{reaction}_multiplier"), from, strike.t);
        let bonus = 1.0
            + 6.0 * mastery / (mastery + 2000.0)
            + scene.plain(&format!("{reaction}_reaction"), from, recipe.at)?;
        return Some(
            recipe.base
                * multiplier.unwrap_or(1.0)
                * bonus
                * crit
                * resisted
                * member.team_factor(reaction, strike.t)?,
        );
    }
    if blow.reaction.is_some() {
        return None;
    }
    let bonus = 1.0 + sheet.get(&format!("{element}_dmg_")) + given.bonus + recipe.bonus;
    Some(
        (recipe.base + given.flat)
            * bonus
            * crit
            * defense(scene, blow, f64::from(sheet.character.level))?
            * resisted,
    )
}

fn defense(scene: &Scene, blow: &Blow, level: f64) -> Option<f64> {
    let enemy = f64::from(scene.enemy(&blow.to)?.level?);
    Some((level + 100.0) / ((level + 100.0) + (enemy + 100.0)))
}

/// What is left of the damage.
fn resisted(resistance: f64) -> f64 {
    if resistance < 0.0 {
        1.0 - resistance / 2.0
    } else if resistance < 0.75 {
        1.0 - resistance
    } else {
        1.0 / (1.0 + 4.0 * resistance)
    }
}
