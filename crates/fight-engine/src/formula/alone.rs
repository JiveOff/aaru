//! The damage that a reaction deals by itself, from the level and the Elemental Mastery of who
//! triggered it.

use super::given::element_of;
use super::member::Member;
use super::scene::{Scene, Strike};
use super::{Reason, resisted, thundercloud};
use crate::tables::Tables;

/// By the element of the hit: the reaction and its share of the level's amount.
const REACTIONS: [(&str, &str, f64); 9] = [
    ("pyro", "overloaded", 2.75),
    ("pyro", "burning", 0.25),
    ("electro", "electro_charged", 2.0),
    ("cryo", "superconduct", 1.5),
    ("dendro", "bloom", 2.0),
    // Burgeon and Hyperbloom.
    ("dendro", "burgeon", 3.0),
    ("dendro", "hyperbloom", 3.0),
    ("physical", "shatter", 3.0),
    ("anemo", "swirl", 0.6),
];
const SWIRLED: [&str; 4] = ["pyro", "hydro", "electro", "cryo"];
/// Her second constellation lets these land a CRIT Hit, always with the same CRIT DMG.
const CRITICAL: (&str, u32, f64) = ("Nahida", 2, 1.0);
const CRITICAL_FOR: [&str; 4] = ["burning", "bloom", "burgeon", "hyperbloom"];

/// Every amount that the hit can have, if a reaction dealt it. Nothing for an attack.
pub(super) fn amounts(
    scene: &Scene,
    tables: &Tables,
    member: &Member,
    place: usize,
) -> Result<Vec<f64>, Reason> {
    let strike: &Strike = scene.strikes.get(place).ok_or(Reason::Attack)?;
    let blow = strike.blow;
    let from = blow.from.as_deref().ok_or(Reason::Character)?;
    let element = blow.element.as_deref().ok_or(Reason::Attack)?;
    if let Some(amounts) = thundercloud::amounts(scene, tables, strike) {
        return amounts;
    }
    let mut team = scene.file.team.iter();
    let owner = team.find(|member| member.name == from);
    let own = owner.and_then(|owner| element_of(owner, tables));
    let is_anemo = own.is_some_and(|own| own == "anemo");
    // It can keep the ability of the attack that triggered it.
    let other = element != "physical" && own.is_some_and(|own| own != element);
    let other = other || blow.ability.hash().is_none();
    if blow.reaction.is_some() {
        return Ok(Vec::new());
    }
    let can = |(dealt, reaction, _): &&(&str, &str, f64)| {
        let swirled = *reaction == "swirl" && is_anemo && SWIRLED.contains(&element);
        (*dealt == element || swirled) && (other || scene.triggers(strike, reaction))
    };
    let reactions: Vec<_> = REACTIONS.iter().filter(can).collect();
    if reactions.is_empty() {
        return Ok(Vec::new());
    }
    let (_, needed, crit_damage) = CRITICAL;
    let critical = scene.file.team.iter().any(|member| {
        let sheet = scene.sheet(&member.name).map(|sheet| sheet.character);
        sheet.is_some_and(|c| c.key == CRITICAL.0 && c.constellation >= needed)
    });
    let level = member.reaction_level().ok_or(Reason::Reaction)?;
    let resistance = scene.resistance(strike, element);
    let left = resisted(resistance.ok_or(Reason::Enemy)? + scene.shift(place));
    let mut amounts = Vec::new();
    for &(_, reaction, share) in reactions {
        let crit = match blow.crit {
            Some(true) if critical && CRITICAL_FOR.contains(&reaction) => 1.0 + crit_damage,
            Some(true) => continue,
            _ => 1.0,
        };
        // It can keep the Elemental Mastery of the hit that triggered it, before what that hit gives.
        let started = scene.triggered(from, reaction, strike.t);
        for at in [strike.t].into_iter().chain(started) {
            let mastery = scene.stat("@em", from, at).ok_or(Reason::Amount)?;
            let more = scene.plain(&format!("{reaction}_reaction"), from, at);
            let bonus = 1.0 + 16.0 * mastery / (mastery + 2000.0) + more.ok_or(Reason::Amount)?;
            let amount = share * level * bonus * crit * left;
            if !amounts.contains(&amount) {
                amounts.push(amount);
            }
        }
    }
    Ok(amounts)
}
