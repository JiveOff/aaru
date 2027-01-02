//! The damage of the Lunar-Charged and Lunar-Crystallize reactions themselves: everyone who brought
//! one of their elements has a share, worked out from their own stats, and the highest count more.

use super::member::Member;
use super::scene::{Scene, Strike};
use super::{Reason, resisted};
use crate::file::{Event, What, hash};
use crate::tables::Tables;

struct Kind {
    ability: u64,
    /// Attacks that deal it too, besides their own damage.
    dealt_by: &'static [&'static str],
    reaction: &'static str,
    element: &'static str,
    brought: [&'static str; 2],
    level_share: f64,
    /// Whether who has a share is settled by the reaction, before its hits.
    settled: bool,
    /// Someone surely has a share up to this time after they brought an element.
    counts: i64,
}

const KINDS: [Kind; 2] = [
    Kind {
        ability: 19_702_187,
        dealt_by: &[],
        reaction: "lunar_charged",
        element: "electro",
        brought: ["electro", "hydro"],
        level_share: 1.8,
        settled: false,
        counts: 4_000,
    },
    Kind {
        ability: 1_270_591_090,
        dealt_by: &["Avatar_Linnea_ElementalArt_CreatePartner_OnGadget"],
        reaction: "lunar_crystallize",
        element: "geo",
        brought: ["geo", "hydro"],
        level_share: 0.96,
        settled: true,
        counts: 1_500,
    },
];
/// From the highest to the lowest.
const WEIGHTS: [f64; 4] = [1.0, 1.0 / 2.0, 1.0 / 12.0, 1.0 / 12.0];
/// What a share keeps of flat damage: the same as the multiplier of the reaction has next to the
/// one of attacks that deal its damage.
const FLAT_SHARE: f64 = 0.6;
/// Since someone last brought an element. Before, they may have a share or not: 4.0 s still
/// counted in a recording, 5.1 s did not.
const FORGOTTEN: i64 = 5_140;

/// Whether a reaction dealt the hit: it takes none of the buffs that are for a number of hits.
pub(super) fn deals(strike: &Strike) -> bool {
    let ability = strike.blow.ability.hash();
    KINDS.iter().any(|kind| ability == Some(kind.ability))
}

/// Every amount that the hit can have: the file does not tell whose share is a CRIT. `None` for
/// another hit.
pub(super) fn amounts(
    scene: &Scene,
    tables: &Tables,
    strike: &Strike,
    place: usize,
) -> Option<Result<Vec<f64>, Reason>> {
    let blow = strike.blow;
    let mut kinds = KINDS.iter();
    let ability = blow.ability.hash()?;
    let kind = kinds.find(|kind| {
        ability == kind.ability || kind.dealt_by.iter().any(|name| hash(name) == ability)
    });
    kind.map(|kind| {
        let resistance = scene
            .resistance(strike, kind.element)
            .ok_or(Reason::Enemy)?;
        let shares = shares(kind, scene, tables, strike)?;
        let has_crit = blow.crit.ok_or(Reason::Attack)?;
        let sums = sums(&shares, has_crit);
        Ok(sums
            .map(|sum| sum * resisted(resistance + scene.shift(place)))
            .collect())
    })
}

struct Share {
    amount: f64,
    crit: f64,
    sure: bool,
}

fn shares(
    kind: &Kind,
    scene: &Scene,
    tables: &Tables,
    strike: &Strike,
) -> Result<Vec<Share>, Reason> {
    let mut shares = Vec::new();
    for who in &scene.file.team {
        let Some(since) = since_element(kind, scene, &who.name, strike) else {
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
            let raised = plain(&format!("{}_reaction", kind.reaction))?;
            let (base, all) = member.team_factors(kind.reaction, strike.t)?;
            let bonus = 1.0 + 6.0 * mastery / (mastery + 2000.0) + raised;
            let scoped = scene.for_reaction("crit_damage", kind.reaction, &who.name, strike.t)?
                + scene.for_element("crit_damage", kind.element, &who.name, strike.t)?;
            let crit = 1.0 + sheet.get("critDMG_") + plain("crit_damage")? + scoped;
            let level = member.reaction_level()?;
            let flat = scene.flat_on_shares(kind.reaction, &who.name, strike.t)? * FLAT_SHARE;
            let amount = kind.level_share * level * bonus * base + flat;
            Some((amount * all, crit))
        };
        let (amount, crit) = stats().ok_or(Reason::Amount)?;
        shares.push(Share {
            amount,
            crit,
            sure: since <= kind.counts,
        });
    }
    Ok(shares)
}

fn since_element(kind: &Kind, scene: &Scene, name: &str, strike: &Strike) -> Option<i64> {
    let events = scene.file.events.iter();
    let to = &strike.blow.to;
    let reacts = |event: &Event, name: Option<&str>| match &event.what {
        What::Reaction {
            from,
            to: at,
            reaction,
        } => {
            from.as_deref() == name
                && at.as_ref() == Some(to)
                && reaction.as_deref() == Some(kind.reaction)
        }
        _ => false,
    };
    let before: Vec<_> = events.filter(|event| event.t <= strike.t).collect();
    let owner = strike.blow.from.as_deref();
    let mut last = before.iter().filter(|event| reacts(event, owner));
    let settled = last.next_back().filter(|_| kind.settled);
    let at = settled.map_or(strike.t, |event| event.t);
    let brought = before.iter().filter(|event| match &event.what {
        What::Application {
            from,
            to: at,
            element,
        } => from.as_deref() == Some(name) && at == to && kind.brought.contains(&element.as_str()),
        _ => reacts(event, Some(name)),
    });
    let times = brought.map(|event| event.t).filter(|t| *t <= at);
    times.max().map(|last| at - last)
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
