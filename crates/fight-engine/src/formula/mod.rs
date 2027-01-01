//! The damage of each hit, worked out again from the gear, the talents, the buffs and the
//! enemy. Only for the characters whose rules are written here, one module each.

mod scene;
mod skirk;
mod stats;

use crate::file::{Blow, File};
use crate::report::{Check, Problem, Topic};
use crate::tables::Tables;
use scene::Scene;

/// The substats of a GOOD object are rounded: 0.3% in the worst case.
const TOLERANCE: f64 = 0.005;
/// Share of a character's hits that must be right before the others say something. Below it,
/// the file lacks a buff, or the formula does not hold for this fight.
const TRUSTED: f64 = 0.9;

/// Whose damage a hit is, for buffs limited to some.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Attack {
    Normal,
    Charged,
    Burst,
}

impl Attack {
    fn key(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Charged => "charged",
            Self::Burst => "burst",
        }
    }
}

/// What the character's own rules say of a hit.
struct Recipe {
    attack: Attack,
    /// Of ATK.
    multiplier: f64,
    /// Added to the other damage bonuses.
    bonus: f64,
    /// When ATK and CRIT DMG were read.
    launched: i64,
}

pub fn check(file: &File, tables: &Tables) -> Check {
    let mut check = Check::new(Topic::Formula);
    let scene = Scene::new(file, tables);
    let rules = skirk::Rules::new(&scene, tables);
    let mut wrong = Vec::new();
    for (place, strike) in scene
        .strikes
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.absorbed)
    {
        let rules = rules.as_ref().filter(|rules| rules.owns(strike.blow));
        let expected = rules
            .and_then(|rules| rules.recipe(place))
            .and_then(|recipe| expected(&scene, place, &recipe));
        let damage = strike.blow.damage;
        match expected {
            None => check.unchecked += 1,
            Some(expected) if (damage / expected - 1.0).abs() <= TOLERANCE => check.confirmed += 1,
            Some(expected) => wrong.push((strike, Problem::WrongDamage { expected, damage })),
        }
    }
    let computed = (check.confirmed + wrong.len()) as f64;
    if (check.confirmed as f64) < computed * TRUSTED {
        check.unchecked += wrong.len();
    } else {
        for (strike, problem) in wrong {
            check.note(Some((strike.index, strike.t)), Some(problem));
        }
    }
    check
}

/// `None` if something is not known.
fn expected(scene: &Scene, place: usize, recipe: &Recipe) -> Option<f64> {
    let strike = scene.strikes.get(place)?;
    let blow = strike.blow;
    let element = blow.element.as_deref()?;
    let from = blow.from.as_deref()?;
    let sheet = scene.sheet(from)?;
    if blow.reaction.is_some() {
        return None;
    }
    let given = scene.on_hit(place, recipe.attack)?;
    let attack = scene.attack(from, recipe.launched)?;
    let crit = if blow.crit? {
        1.0 + sheet.get("critDMG_")
            + scene.plain("crit_damage", from, recipe.launched)?
            + given.crit_damage
    } else {
        1.0
    };
    let bonus = 1.0 + sheet.get(&format!("{element}_dmg_")) + given.bonus + recipe.bonus;
    Some(
        (attack * recipe.multiplier + given.flat)
            * bonus
            * crit
            * defense(scene, blow, f64::from(sheet.character.level))?
            * resisted(scene.resistance(&blow.to, element, strike.t)?),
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
