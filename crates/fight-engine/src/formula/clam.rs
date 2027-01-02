//! Four pieces of Ocean-Hued Clam: a bubble gathers what its wearer heals, then bursts on the
//! enemies. No stat of the wearer counts, nor the DEF of the enemy.

use super::scene::{Scene, Strike};
use super::{Reason, resisted};
use crate::file::{ALLY, What};

const ABILITY: &str = "Relic_HealAndHolyNova";
const SET: &str = "OceanHuedClam";
const SHARE: f64 = 0.9;
/// What it can gather.
const MOST: f64 = 30_000.0;
/// From the heal that makes it to its burst: 3.094 to 3.192 s in the 11 bursts of a recording.
const LEAST: i64 = 3_000;
const LONGEST: i64 = 3_300;
/// A heal may come too late for a burst that the file has after it: 32 ms before did not count,
/// 170 ms did.
const LATE: i64 = 150;

/// Every amount that the hit can have: a heal at either end may count or not. `None` for
/// another hit.
pub(super) fn amounts(
    scene: &Scene,
    strike: &Strike,
    place: usize,
) -> Option<Result<Vec<f64>, Reason>> {
    let blow = strike.blow;
    (blow.ability.hash() == Some(crate::file::hash(ABILITY))).then(|| {
        let from = blow.from.as_deref().filter(|from| *from != ALLY);
        let from = from.ok_or(Reason::Character)?;
        let sheet = scene.sheet(from).ok_or(Reason::Gear)?;
        if !sheet.wears(SET, 4) {
            return Err(Reason::Gear);
        }
        let resistance = scene.resistance(strike, "physical").ok_or(Reason::Enemy)?;
        let left = resisted(resistance + scene.shift(place));
        let heals: Vec<_> = heals(scene, from, strike.t).collect();
        // Older files do not tell them.
        if heals.is_empty() {
            return Err(Reason::Amount);
        }
        let mut amounts = Vec::new();
        for &(start, _) in &heals {
            if start > strike.t - LEAST {
                break;
            }
            for &(end, _) in heals.iter().filter(|(t, _)| *t >= start) {
                let is_last = heals.iter().all(|(t, _)| *t <= end || *t > strike.t - LATE);
                if is_last {
                    let gathered = heals.iter().filter(|(t, _)| (start..=end).contains(t));
                    let sum: f64 = gathered.map(|(_, amount)| amount).sum();
                    super::add(&mut amounts, sum.min(MOST) * SHARE * left);
                }
            }
        }
        if amounts.is_empty() {
            return Err(Reason::Amount);
        }
        Ok(amounts)
    })
}

/// Those of the wearer that a bubble bursting at `t` can have gathered. HP that the healed had no
/// room for count too.
fn heals<'a>(scene: &'a Scene, wearer: &'a str, t: i64) -> impl Iterator<Item = (i64, f64)> + 'a {
    let events = scene.file.events.iter();
    let near = events.filter(move |event| (t - LONGEST..=t).contains(&event.t));
    near.filter_map(move |event| match &event.what {
        What::Heal { from, amount, food } if from.as_deref() == Some(wearer) && !food => {
            Some((event.t, *amount))
        }
        _ => None,
    })
}
