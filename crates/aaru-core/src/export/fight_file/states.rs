//! Buffs, HP, energy and timers, as events.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::element;
use super::event::{Change, Event, Level, Refs, point};
use crate::combat::reactions::Reaction;
use crate::combat::{
    Cause, Element, Fight, Gait, Gauge, OPENING_MS, Particle, Source, Timer, buffs, origins,
};

/// The server tells the HP left this soon after a hit.
const LAST_HP_MS: i64 = 1_000;

pub(super) fn state_events(
    fight: &Fight,
    refs: &mut Refs,
    start: i64,
    end: i64,
    add: &mut impl FnMut(i64, Event),
) {
    let mut last = None;
    // Actions after the last hit are told too.
    let acted = fight.casts.iter().map(|cast| cast.at).max();
    let played = acted.map_or(end, |at| at.max(end));
    for (at, entity) in fight
        .field
        .iter()
        .filter(|(at, id)| *at <= played && fight.fielded(*id))
    {
        // The character also appears again after a loading screen.
        if let Some(avatar) = fight.own.get(entity).copied()
            && last.replace(avatar) != Some(avatar)
        {
            let to = refs.avatar(avatar);
            // Whoever was already there may have been for hours.
            add((*at).max(start - OPENING_MS), Event::Swap { to });
        }
    }
    let round: fn(f32) -> f64 = |value| (f64::from(value) * 100.0).round() / 100.0;
    // The HP left come after the last hit, which can be what killed the enemy.
    for vital in fight
        .vitals
        .iter()
        .chain(&fight.bonds)
        .filter(|v| v.at <= end + LAST_HP_MS)
    {
        if fight.own.contains_key(&vital.entity) && !fight.fielded(vital.entity) {
            continue;
        }
        let Some(of) = refs.target(vital.entity) else {
            continue;
        };
        let cause = vital.cause.map(cause_fields);
        // The damage of Arlecchino's attacks is worked out from it.
        let round = match vital.gauge {
            Gauge::Bond => exact,
            _ => round,
        };
        let level = Level {
            of,
            value: round(vital.value),
            max: vital.max.map(round),
            change: vital.change.map(round),
            cause: cause.map(|(cause, _)| cause),
            from: vital.maker.and_then(|maker| refs.target(maker)),
            element: cause.and_then(|(_, element)| element),
        };
        let event = match vital.gauge {
            Gauge::Hp => Event::Hp(level),
            Gauge::Energy => Event::Energy(level),
            Gauge::Special => Event::SpecialEnergy(level),
            Gauge::Bond => Event::Bond(level),
        };
        add(vital.at, event);
    }
    support_events(fight, refs, start, end, add);
    for (at, value) in fight.fps.iter().copied().filter(|(at, _)| *at <= end) {
        add(
            at,
            Event::Fps {
                value: value.into(),
            },
        );
    }
    for (at, value) in fight.pings.iter().copied().filter(|(at, _)| *at <= end) {
        add(
            at,
            Event::Ping {
                value: value.into(),
            },
        );
    }
    let round = |value: f32| (f64::from(value) * 1000.0).round() / 1000.0;
    for level in fight.auras.iter().filter(|a| a.at <= end) {
        if let Some(of) = refs.target(level.target) {
            let event = Event::Aura {
                of,
                aura: level.aura.key(),
                left: round(level.left),
                rate: (level.left > 0.0).then(|| round(level.rate)),
            };
            add(level.at, event);
        }
    }
    for applied in &fight.applications {
        if let Some(to) = refs.target(applied.target)
            && let Some(element) = element(applied.element)
        {
            let from = refs.character(applied.source);
            add(applied.at, Event::Application { from, to, element });
        }
    }
}

/// What the characters do for each other: healing, shields and energy.
fn support_events(
    fight: &Fight,
    refs: &mut Refs,
    start: i64,
    end: i64,
    add: &mut impl FnMut(i64, Event),
) {
    let round = |value: f32| (f64::from(value) * 100.0).round() / 100.0;
    for heal in fight.heals.iter().filter(|h| h.at <= end + LAST_HP_MS) {
        if let Some(to) = refs.target(heal.target) {
            let ability = heal.ability.and_then(buffs::heal_name);
            let event = Event::Heal {
                from: refs.character(heal.source),
                to,
                amount: round(heal.amount),
                gained: round(heal.gained),
                food: heal.food,
                ability,
                ability_hash: heal.ability.filter(|_| ability.is_none()),
            };
            add(heal.at, event);
        }
    }
    for shield in fight.shields.iter().filter(|s| s.at <= end) {
        let ability = buffs::shield_name(shield.ability);
        let event = Event::Shield {
            until: shield.end.map(|at| at - start),
            from: refs.character(shield.source),
            to: shield.target.and_then(|id| refs.target(id)),
            ability,
            ability_hash: ability.is_none().then_some(shield.ability),
        };
        add(shield.at, event);
    }
    let there = |p: &&Particle| p.at <= end + LAST_HP_MS;
    for particle in fight.particles.iter().filter(there) {
        let (cause, element) = cause_fields(particle.what);
        let ability = particle.ability.and_then(origins::name);
        let event = Event::Particle {
            until: particle.taken.map(|at| at - start),
            from: match particle.source {
                Source::Monster(_) => particle.maker.and_then(|id| refs.target(id)),
                source => refs.character(source),
            },
            element,
            orb: cause == "orb",
            ability,
            ability_hash: particle.ability.filter(|_| ability.is_none()),
        };
        add(particle.at, event);
    }
}

pub(super) fn positions(
    fight: &Fight,
    refs: &mut Refs,
    end: i64,
    add: &mut impl FnMut(i64, Event),
) {
    // The one that follows the last hit tells where they were going.
    let mut done = HashSet::new();
    for position in &fight.positions {
        let id = position.entity;
        if fight.own.contains_key(&id) && !fight.fielded(id)
            || position.at > end && !done.insert(id)
        {
            continue;
        }
        if let Some(of) = refs.target(id) {
            let at = point(position.here);
            add(position.at, Event::Position { of, at });
        }
    }
}

/// Without the noise of the conversion: 0.1 stays 0.1.
fn exact(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}

/// The `cause` field, and the `element` of what was picked up.
fn cause_fields(cause: Cause) -> (&'static str, Option<&'static str>) {
    let name = |of: Option<Element>| Some(of.map_or("clear", |e| element(e).unwrap_or("clear")));
    match cause {
        Cause::Burst => ("burst", None),
        Cause::Talent => ("talent", None),
        Cause::Particle(of) => ("particle", name(of)),
        Cause::Orb(of) => ("orb", name(of)),
        Cause::Healing => ("healing", None),
        Cause::Drain => ("drain", None),
        Cause::Fall => ("fall", None),
        Cause::Statue => ("statue", None),
        Cause::Paid => ("paid", None),
    }
}

/// The `timer` field: `None` while it runs, or if it was left without a stop.
pub(super) fn timer_field(timer: Timer, start: i64) -> Option<Value> {
    let stop = timer.stop?;
    Some(json!({
        "start": timer.start - start,
        "duration": stop.elapsed,
        "last_hit": stop.last_hit - start,
    }))
}

/// One of the `stats` of a buff.
pub fn change((stat, value): &(buffs::Stat, Option<f32>)) -> Change {
    let round = |value: f32| (f64::from(value) * 10000.0).round() / 10000.0;
    let (stat, scope) = stat.parts();
    Change {
        stat: stat.key(),
        attacks: scope.attacks().filter_map(buffs::Attack::key).collect(),
        elements: scope.elements().map(buffs::element_key).collect(),
        reactions: scope.reactions().filter_map(Reaction::key).collect(),
        value: value.map(round),
    }
}

/// The `state` field of a motion.
pub(super) fn motion_state(gait: Gait) -> &'static str {
    match gait {
        Gait::Still => "still",
        Gait::Walk => "walk",
        Gait::Run => "run",
        Gait::Sprint => "sprint",
        Gait::Dash => "dash",
        Gait::Jump => "jump",
        Gait::Busy => "busy",
        Gait::Other => "other",
    }
}
