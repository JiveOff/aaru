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
/// Seen on the hits of Linnea's Lumi, which always had a share of everyone.
const LONGEST: i64 = 8_400;
/// At most this between two hits of one Lunar-Crystallize. The first comes 0.28 to 0.48 s after
/// the reaction that sets them off.
const NEXT: i64 = 470;
const AFTER: i64 = 250;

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
        let has_crit = blow.crit.ok_or(Reason::Attack)?;
        let mut team = scene.file.team.iter();
        let turns = team.any(|who| scene.turns(&who.name, strike.t));
        let mut found = Vec::new();
        for t in strike.t..=strike.t + i64::from(turns) {
            found.extend(sums(&shares(kind, scene, tables, (strike, t))?, has_crit));
        }
        let left = resisted(resistance + scene.shift(place));
        Ok(found.into_iter().map(|sum| sum * left).collect())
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
    (strike, t): (&Strike, i64),
) -> Result<Vec<Share>, Reason> {
    let mut shares = Vec::new();
    for who in &scene.file.team {
        let Some(sure) = has_share(kind, scene, &who.name, strike) else {
            continue;
        };
        let member = Member::new(scene, tables, who).ok_or(Reason::Gear)?;
        let sheet = scene.sheet(&who.name).ok_or(Reason::Gear)?;
        let plain = |stat: &str| scene.plain(stat, &who.name, t);
        let stats = || {
            let mastery = scene.stat("@em", &who.name, t)?;
            let raised = plain(&format!("{}_reaction", kind.reaction))?;
            let (base, all) = member.team_factors(kind.reaction, t)?;
            let bonus = 1.0 + 6.0 * mastery / (mastery + 2000.0) + raised;
            let scoped = scene.for_reaction("crit_damage", kind.reaction, &who.name, t)?
                + scene.for_element("crit_damage", kind.element, &who.name, t)?;
            let crit = 1.0 + sheet.get("critDMG_") + plain("crit_damage")? + scoped;
            let level = member.reaction_level()?;
            let flat = scene.flat_on_shares(kind.reaction, &who.name, t)? * FLAT_SHARE;
            let amount = kind.level_share * level * bonus * base + flat;
            Some((amount * all, crit))
        };
        let (amount, crit) = stats().ok_or(Reason::Amount)?;
        shares.push(Share { amount, crit, sure });
    }
    Ok(shares)
}

/// Whether someone surely has a share, or may have one. `None` without one.
fn has_share(kind: &Kind, scene: &Scene, name: &str, strike: &Strike) -> Option<bool> {
    let t = strike.t;
    let brought = |event: &Event| match &event.what {
        What::Application { from, to, element } => {
            from.as_deref() == Some(name)
                && *to == strike.blow.to
                && kind.brought.contains(&element.as_str())
        }
        _ => reacts(kind, event, name, Some(&strike.blow.to)),
    };
    let events = scene.file.events.iter().filter(|event| event.t <= t);
    let times: Vec<i64> = events.filter(|e| brought(e)).map(|e| e.t).collect();
    let since = |at: i64| times.iter().rev().find(|t| **t <= at).map(|last| at - last);
    let for_now = || since(t).filter(|since| *since < FORGOTTEN);
    if !kind.settled {
        return for_now().map(|since| since <= kind.counts);
    }
    if strike.blow.ability.hash() != Some(kind.ability) {
        return since(t).map(|since| since <= LONGEST);
    }
    let Some((set_off, before)) = salvo(kind, scene, strike) else {
        return for_now().map(|_| false);
    };
    let is_in = since(set_off).is_some_and(|since| before.is_none_or(|b| set_off - since > b));
    match before {
        _ if is_in => Some(true),
        Some(_) => None,
        // They can have brought it before the fight.
        None => Some(false),
    }
}

/// The reaction that set off the hits around this one, and the one that set off those before: each
/// takes everyone who brought an element since the last.
fn salvo(kind: &Kind, scene: &Scene, strike: &Strike) -> Option<(i64, Option<i64>)> {
    let set_off = |hit: &Strike| {
        let of = hit.blow.from.as_deref()?;
        let mut first = hit.t;
        for other in scene.strikes.iter().rev().filter(|other| other.t <= hit.t) {
            let same = other.blow.ability.hash() == Some(kind.ability);
            if same && other.blow.from == hit.blow.from && first - other.t <= NEXT {
                first = other.t;
            }
        }
        let events = scene.file.events.iter();
        let own = events.filter(|e| e.t <= first - AFTER && reacts(kind, e, of, None));
        own.map(|event| event.t).max().map(|at| (first, at))
    };
    let (first, at) = set_off(strike)?;
    let others = scene
        .strikes
        .iter()
        .filter(|other| other.blow.ability.hash() == Some(kind.ability) && other.t < first);
    let last = others.max_by_key(|other| other.t);
    Some((at, last.and_then(set_off).map(|(_, at)| at)))
}

fn reacts(kind: &Kind, event: &Event, name: &str, on: Option<&String>) -> bool {
    matches!(&event.what, What::Reaction { from, to, reaction }
        if from.as_deref() == Some(name)
            && (on.is_none() || to.as_ref() == on)
            && reaction.as_deref() == Some(kind.reaction))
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
