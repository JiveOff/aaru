//! The damage that a reaction deals by itself, from the level and the Elemental Mastery of who
//! triggered it.

use super::given::element_of;
use super::member::Member;
use super::scene::{Scene, Strike};
use super::{Reason, clam, resisted, thundercloud};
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
/// They let these land a CRIT Hit, from a constellation or an ascension. The CRIT DMG is fixed, and
/// those of both do not add up.
const CRITICAL: [(&str, u32, u32, &[&str]); 3] = [
    (
        "Nahida",
        2,
        0,
        &["burning", "bloom", "burgeon", "hyperbloom"],
    ),
    ("Lauma", 0, 1, &["bloom", "burgeon", "hyperbloom"]),
    ("YumemizukiMizuki", 6, 0, &["swirl"]),
];
const CRITICAL_DAMAGE: f64 = 1.0;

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
    if let Some(amounts) = thundercloud::amounts(scene, tables, strike, place) {
        return amounts;
    }
    if let Some(amounts) = clam::amounts(scene, strike, place) {
        return amounts;
    }
    if let Some(times) = blow.ability.hash().and_then(|a| tables.places.get(&a)) {
        // True damage: nothing of the enemy counts but its level.
        let level = scene.enemy(&blow.to).and_then(|enemy| enemy.level);
        let level = level.and_then(|level| (level as usize).checked_sub(1));
        let each = level.and_then(|level| tables.enemy_levels.get(level));
        let each = each.ok_or(Reason::Enemy)?;
        return Ok(times.iter().map(|times| times * each).collect());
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
    let level = member.reaction_level().ok_or(Reason::Reaction)?;
    let mut amounts = dealt(scene, strike, place, &reactions, (from, level))?;
    // Nothing tells who dealt it: Aaru takes the last one who triggered it, before or after it.
    if blow.ability.hash().is_none() {
        for other in scene.file.team.iter().filter(|other| other.name != from) {
            let started = |reaction: &&&(&str, &str, f64)| {
                scene.triggered(&other.name, reaction.1, strike.t).is_some()
            };
            let theirs: Vec<_> = reactions.iter().filter(started).copied().collect();
            let level = Member::new(scene, tables, other).and_then(|other| other.reaction_level());
            if let Some(level) = level.filter(|_| !theirs.is_empty()) {
                amounts.extend(dealt(scene, strike, place, &theirs, (&other.name, level))?);
            }
        }
    }
    Ok(amounts)
}

/// What these reactions deal, triggered by someone of this name and level.
fn dealt(
    scene: &Scene,
    strike: &Strike,
    place: usize,
    reactions: &[&(&str, &str, f64)],
    (from, level): (&str, f64),
) -> Result<Vec<f64>, Reason> {
    let blow = strike.blow;
    let element = blow.element.as_deref().ok_or(Reason::Attack)?;
    let critical = |reaction: &str| {
        let sheets = scene.file.team.iter().filter_map(|m| scene.sheet(&m.name));
        let mut team = sheets.map(|sheet| sheet.character);
        team.any(|c| {
            CRITICAL
                .iter()
                .any(|(key, constellation, ascension, reactions)| {
                    c.key == *key
                        && c.constellation >= *constellation
                        && c.ascension >= *ascension
                        && reactions.contains(&reaction)
                })
        })
    };
    let resistance = scene.resistance(strike, element);
    let left = resisted(resistance.ok_or(Reason::Enemy)? + scene.shift(place));
    let mut amounts = Vec::new();
    for &(_, reaction, share) in reactions {
        let crit = match blow.crit {
            Some(true) if critical(reaction) => 1.0 + CRITICAL_DAMAGE,
            Some(true) => continue,
            _ => 1.0,
        };
        let flats = scene.flat(reaction, from, strike.t).ok_or(Reason::Amount)?;
        // It can keep the Elemental Mastery of the hit that triggered it, before what that hit gives.
        let started = scene.triggered(from, reaction, strike.t);
        for at in [strike.t].into_iter().chain(started) {
            let mastery = scene.stat("@em", from, at).ok_or(Reason::Amount)?;
            let more = scene.plain(&format!("{reaction}_reaction"), from, at);
            let bonus = 1.0 + 16.0 * mastery / (mastery + 2000.0) + more.ok_or(Reason::Amount)?;
            for marked in [0.0].into_iter().chain(scene.marked(reaction, at)) {
                for flat in flats {
                    let amount = (share * level * bonus + flat + marked) * crit * left;
                    if !amounts.contains(&amount) {
                        amounts.push(amount);
                    }
                }
            }
        }
    }
    Ok(amounts)
}
