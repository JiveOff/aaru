//! What happened: moves, hits, reactions and buffs, as events.

use super::event::{Event, Refs};
use super::states::{change, motion_state};
use super::{action, origin};
use crate::combat::buffs::Only;
use crate::combat::reactions::Reaction;
use crate::combat::{Fight, Move, Shift, buffs, cooldowns};

pub(super) fn moves(fight: &Fight, refs: &mut Refs, end: i64, add: &mut impl FnMut(i64, Event)) {
    for cast in &fight.casts {
        let by = refs.avatar(cast.avatar);
        let (action, step) = action(cast.kind);
        let event = match cast.kind {
            Move::Press | Move::Skill | Move::Burst => Event::Press {
                by,
                action,
                skill: cast.skill,
                // Otherwise it may be a tap, or a hold that cannot be told.
                held: cast.held.then_some(true),
            },
            _ => Event::Move { by, action, step },
        };
        add(cast.at, event);
    }
    for change in fight.cooldowns.iter().flatten().filter(|c| c.at <= end) {
        let round = |value: f32| (f64::from(value) * 1000.0).round() / 1000.0;
        let (share, seconds) = match change.shift {
            Shift::Start | Shift::Reset => (None, None),
            Shift::Share(share) => (Some(round(share)), None),
            Shift::Seconds(seconds) => (None, seconds.map(round)),
        };
        let ability = cooldowns::name(change.ability);
        let event = Event::Cooldown {
            of: refs.avatar(change.avatar),
            action: action(change.kind).0,
            skill: change.skill,
            start: change.shift == Shift::Start,
            reset: change.shift == Shift::Reset,
            share,
            seconds,
            ability,
            ability_hash: ability.is_none().then_some(change.ability),
        };
        add(change.at, event);
    }
    let mut last = None;
    for distance in fight.distances.iter().filter(|d| d.at <= end) {
        // To 10 cm: every small step would be a line otherwise.
        let decimetres = (f64::from(distance.meters) * 10.0).round();
        if last.replace((distance.avatar, decimetres)) != Some((distance.avatar, decimetres)) {
            let by = refs.avatar(distance.avatar);
            let meters = decimetres / 10.0;
            add(distance.at, Event::Distance { by, meters });
        }
    }
    for motion in fight.motions.iter().filter(|m| m.at <= end) {
        let by = refs.avatar(motion.avatar);
        let state = motion_state(motion.gait);
        add(motion.at, Event::Motion { by, state });
    }
}

pub(super) fn hits(fight: &Fight, refs: &mut Refs, add: &mut impl FnMut(i64, Event)) {
    let hits = fight.hits.iter().chain(&fight.self_inflicted);
    for hit in hits.chain(&fight.taken) {
        if let Some(blow) = refs.blow(hit) {
            add(hit.at, Event::Hit(blow));
        }
    }
    for hit in &fight.absorbed {
        if let Some(blow) = refs.blow(hit) {
            add(hit.at, Event::Absorbed(blow));
        }
    }
    let end = fight.last_at();
    for hit in fight.blocked.iter().filter(|h| Some(h.at) <= end) {
        if let Some(blow) = refs.blow(hit) {
            add(hit.at, Event::Blocked(blow));
        }
    }
}

pub(super) fn reactions(fight: &Fight, refs: &mut Refs, add: &mut impl FnMut(i64, Event)) {
    for triggered in &fight.reactions {
        let event = Event::Reaction {
            from: refs.character(triggered.source),
            to: refs.target(triggered.target),
            reaction: triggered.reaction.key(),
            reaction_id: match triggered.reaction {
                Reaction::Unknown(id) => Some(id),
                _ => None,
            },
        };
        add(triggered.at, event);
    }
}

pub(super) fn given_buffs(
    fight: &Fight,
    refs: &mut Refs,
    start: i64,
    end: i64,
    add: &mut impl FnMut(i64, Event),
) {
    for buff in fight.buffs.iter().filter(|b| b.at <= end) {
        let Some(to) = refs.target(buff.target) else {
            continue;
        };
        let ability = buff.ability();
        let until = [buff.end, fight.used_up(buff)].into_iter().flatten().min();
        let (origin, origin_id) = buff.origin().map(origin).unzip();
        let event = Event::Buff {
            until: until.map(|at| at - start),
            from: refs.character(buff.source),
            to,
            origin,
            origin_id: origin_id.flatten(),
            ability,
            ability_hash: buff.effect.filter(|_| ability.is_none()),
            on_field: buff.bonus.and_then(|bonus| bonus.on_field),
            hits: buff.stacks().and_then(|stacks| stacks.count),
            stacks: buff.bonus.and_then(|bonus| bonus.level),
            on_cryo: buff.bonus.is_some_and(|bonus| bonus.on_cryo),
            only: buff.bonus.and_then(|bonus| bonus.only).map(Only::key),
            stats: buffs::sum(buff.stats.iter()).iter().map(change).collect(),
        };
        add(buff.at, event);
    }
}
