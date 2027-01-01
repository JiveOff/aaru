//! The damage of the Lunar-Charged reaction itself: everyone who brought Electro or Hydro has a
//! share, worked out from their own stats, and the highest count more.

use super::member::Member;
use super::scene::{Scene, Strike};
use super::{Reason, resisted};
use crate::file::What;
use crate::tables::Tables;

const ABILITY: u64 = 19_702_187;
const REACTION: &str = "lunar_charged";
const LEVEL_SHARE: f64 = 1.8;
/// From the highest to the lowest.
const WEIGHTS: [f64; 4] = [1.0, 1.0 / 2.0, 1.0 / 12.0, 1.0 / 12.0];
/// Since someone last brought an element. Between the two, they may have a share or not: 4.0 s
/// still counted in a recording, 5.1 s did not.
const COUNTS: i64 = 4_000;
const FORGOTTEN: i64 = 5_140;

/// Every amount that the hit can have: the file does not tell whose share is a CRIT. `None` for
/// another hit.
pub(super) fn amounts(
    scene: &Scene,
    tables: &Tables,
    strike: &Strike,
) -> Option<Result<Vec<f64>, Reason>> {
    let blow = strike.blow;
    (blow.ability.hash() == Some(ABILITY)).then(|| {
        let resistance = scene.resistance(strike, "electro").ok_or(Reason::Enemy)?;
        let shares = shares(scene, tables, strike)?;
        let has_crit = blow.crit.ok_or(Reason::Attack)?;
        let sums = sums(&shares, has_crit);
        Ok(sums.map(|sum| sum * resisted(resistance)).collect())
    })
}

struct Share {
    amount: f64,
    crit: f64,
    sure: bool,
}

fn shares(scene: &Scene, tables: &Tables, strike: &Strike) -> Result<Vec<Share>, Reason> {
    let mut shares = Vec::new();
    for who in &scene.file.team {
        let Some(since) = since_element(scene, &who.name, strike) else {
            continue;
        };
        if since >= FORGOTTEN {
            continue;
        }
        let member = Member::new(scene, tables, who).ok_or(Reason::Gear)?;
        let sheet = scene.sheet(&who.name).ok_or(Reason::Gear)?;
        let plain = |stat: &str| scene.plain(stat, &who.name, strike.t);
        let stats = || {
            let mastery = scene.stat("@em", &who.name, strike.t)?;
            let raised = plain("lunar_charged_reaction")?;
            let (base, all) = member.team_factors(REACTION, strike.t)?;
            let bonus = 1.0 + 6.0 * mastery / (mastery + 2000.0) + raised;
            let scoped = scene.for_reaction("crit_damage", REACTION, &who.name, strike.t)?;
            let crit = 1.0 + sheet.get("critDMG_") + plain("crit_damage")? + scoped;
            let level = member.reaction_level()?;
            Some((LEVEL_SHARE * level * bonus * base * all, crit))
        };
        let (amount, crit) = stats().ok_or(Reason::Amount)?;
        shares.push(Share {
            amount,
            crit,
            sure: since <= COUNTS,
        });
    }
    Ok(shares)
}

fn since_element(scene: &Scene, name: &str, strike: &Strike) -> Option<i64> {
    let events = scene.file.events.iter();
    let before = events.filter(|event| event.t <= strike.t);
    let brought = before.filter_map(|event| match &event.what {
        What::Application { from, to, element } => {
            let same = from.as_deref() == Some(name) && *to == strike.blow.to;
            (same && ["electro", "hydro"].contains(&element.as_str())).then_some(event.t)
        }
        What::Reaction { from, to, reaction } => {
            let same = from.as_deref() == Some(name) && to.as_ref() == Some(&strike.blow.to);
            (same && reaction.as_deref() == Some(REACTION)).then_some(event.t)
        }
        _ => None,
    });
    brought.max().map(|last| strike.t - last)
}

fn sums(shares: &[Share], has_crit: bool) -> impl Iterator<Item = f64> {
    let mut found = Vec::new();
    for present in 1_u32..1 << shares.len() {
        let is_in = |place: usize, set: u32| set & (1 << place) != 0;
        if (0..shares.len()).any(|place| shares[place].sure && !is_in(place, present)) {
            continue;
        }
        for crits in 0..1_u32 << shares.len() {
            if crits & !present != 0 || (crits != 0) != has_crit {
                continue;
            }
            let all = shares.iter().enumerate();
            let mut amounts: Vec<_> = all
                .filter(|(place, _)| is_in(*place, present))
                .map(|(place, share)| {
                    let crit = if is_in(place, crits) { share.crit } else { 1.0 };
                    share.amount * crit
                })
                .collect();
            amounts.sort_by(|a, b| b.total_cmp(a));
            found.push(amounts.iter().zip(WEIGHTS).map(|(a, w)| a * w).sum());
        }
    }
    found.into_iter()
}
