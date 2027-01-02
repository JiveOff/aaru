//! Who makes the particles and orbs, and who picked them up.

use std::collections::{HashMap, VecDeque};

use super::{Cause, Combat, EntityId, Gauge, OPENING_MS, Particle, Source, running};
use crate::protocol;
use crate::protocol::tree::Message;

/// The server makes the object appear within this time: 47 ms at most on one recording.
const ANSWER_MS: i64 = 2_000;
/// Objects made at once can come in several messages.
const TOGETHER_MS: i64 = 100;
/// The energy and the object that goes away are told within this time of each other.
const PICKED_MS: i64 = 400;
/// In metres.
const SAME_PLACE: f32 = 0.05;

/// What a character has just made, before the objects appear.
#[derive(Clone, Copy, Debug)]
struct Made {
    at: i64,
    source: Source,
    maker: EntityId,
    ability: Option<u64>,
    place: [f32; 3],
    /// When its first object appeared, and what it is: the others are the same.
    answered: Option<(i64, Cause)>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Energy {
    made: VecDeque<Made>,
    /// Still on the ground.
    there: HashMap<EntityId, Particle>,
}

impl Energy {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// What appeared shortly before the first hit, and is still there.
    pub(super) fn opening(&self, first_hit: i64) -> Vec<Particle> {
        let recent = self
            .there
            .iter()
            .filter(|(_, p)| first_hit - p.at <= OPENING_MS);
        let mut recent: Vec<_> = recent.collect();
        recent.sort_by_key(|(id, p)| (p.at, **id));
        recent.into_iter().map(|(_, p)| *p).collect()
    }

    fn maker(&mut self, at: i64, place: [f32; 3], what: Cause) -> Option<Made> {
        self.made.retain(|m| at - m.at <= ANSWER_MS);
        let here = |m: &&mut Made| {
            let gaps = m.place.iter().zip(place).map(|(a, b)| (a - b).abs());
            gaps.fold(0.0, f32::max) <= SAME_PLACE
        };
        let mut here = self.made.iter_mut().filter(here);
        let made = here.find(|m| {
            m.answered
                .is_none_or(|(since, same)| same == what && at - since <= TOGETHER_MS)
        })?;
        made.answered.get_or_insert((at, what));
        Some(*made)
    }
}

fn place(message: Option<Message>) -> Option<[f32; 3]> {
    let place = [1, 2, 3].map(|axis| message.and_then(|m| m.float(axis)).unwrap_or_default());
    (message.is_some() && place.iter().all(|v| v.is_finite())).then_some(place)
}

impl Combat {
    pub(super) fn makes_energy(
        &mut self,
        at: i64,
        target: EntityId,
        entry: Message,
        data: Option<Message>,
    ) {
        let p = protocol::current();
        let Some(place) = place(data.and_then(|d| d.message(p.particle.position))) else {
            return;
        };
        let number = entry
            .message(p.effect.head)
            .and_then(|h| h.int(p.effect.number));
        let ability = number.and_then(|number| self.abilities.get(&(target, number)));
        // What a character placed leads back to them.
        let (source, maker) = match self.source(target) {
            Source::Unattributed => self.origin(target, 0),
            source => (source, target),
        };
        self.energy.made.push_back(Made {
            at,
            source,
            maker,
            ability: ability.copied(),
            place,
            answered: None,
        });
    }

    pub(super) fn energy_appears(
        &mut self,
        at: i64,
        id: EntityId,
        entity: Message,
        gadget: Message,
    ) {
        let p = protocol::current();
        // The game reuses its numbers.
        self.energy.there.remove(&id);
        let ball = gadget.message(p.particle.ball);
        let info = ball.and_then(|ball| ball.message(p.particle.info));
        let item = info.and_then(|info| info.int(p.particle.item));
        let Some(what) = item.and_then(Cause::item) else {
            return;
        };
        let motion = entity.message(p.entity.motion);
        let place = place(motion.and_then(|m| m.message(p.motion.position)));
        let made = place.and_then(|place| self.energy.maker(at, place, what));
        let owner = gadget.int(p.entity.gadget_owner);
        let dropped = owner.map(|owner| (self.source(owner), owner));
        let dropped = dropped.filter(|(source, _)| matches!(source, Source::Monster(_)));
        let from = made.map(|m| (m.source, m.maker)).or(dropped);
        let particle = Particle {
            at,
            what,
            source: from.map_or(Source::Unattributed, |(source, _)| source),
            maker: from.map(|(_, maker)| maker),
            ability: made.and_then(|m| m.ability),
            taken: None,
        };
        self.energy.there.insert(id, particle);
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.particles.push(particle);
        }
    }

    /// The energy comes first, one message for each character, then the object goes away.
    pub(super) fn picked_up(&mut self, at: i64, message: Message) {
        let p = &protocol::current().disappear;
        let taken = message.int(p.reason) == Some(p.taken);
        for id in message.ints(p.entities) {
            let Some(particle) = self.energy.there.remove(&id).filter(|_| taken) else {
                continue;
            };
            let Some(fight) = running(&mut self.fights, self.end) else {
                continue;
            };
            let same = |p: &&mut Particle| **p == particle;
            if let Some(known) = fight.particles.iter_mut().find(same) {
                known.taken = Some(at);
            }
            let Some(maker) = particle.maker else {
                continue;
            };
            let recent = fight.vitals.partition_point(|v| v.at < at - PICKED_MS);
            let mut told: Vec<EntityId> = Vec::new();
            for vital in &mut fight.vitals[recent..] {
                let energy = matches!(vital.gauge, Gauge::Energy | Gauge::Special);
                if energy
                    && vital.cause == Some(particle.what)
                    && vital.maker.is_none()
                    && !told.contains(&vital.entity)
                {
                    vital.maker = Some(maker);
                    told.push(vital.entity);
                }
            }
        }
    }
}
