//! Hits: read, matched with the server's copy, then credited to a character.

use super::{
    Combat, Element, End, EntityId, Fight, Hit, HitKey, Kind, Move, OPENING_MS, Seen, Source, Timer,
};
use crate::combat::buffs::{self, Buff};
use crate::combat::direct;
use crate::combat::moves::point;
use crate::combat::origins::{self, Origin};
use crate::combat::reactions::Reaction;
use crate::combat::steps;
use crate::protocol;
use crate::protocol::tree::Message;

const REMEMBERED_HITS: usize = 512;

struct Strike {
    attacker: EntityId,
    target: EntityId,
    damage: f32,
    absorbed: f32,
    /// What the shield of a character stopped.
    blocked: f32,
    /// The effect behind it, by caster and number on that caster.
    caster: Option<EntityId>,
    number: Option<u64>,
}

impl Combat {
    pub(super) fn hit(&mut self, at: i64, result: Message) {
        let Some(strike) = self.strike(result) else {
            return;
        };
        if self.already_seen(at, &strike, result) {
            return;
        }
        // Even with no damage, as on an untouchable enemy, the attack was made.
        let step = self.attack(at, &strike, result);
        if strike.blocked > 0.0 {
            let hit = self.credited(at, &strike, step, result);
            self.blocked(Hit {
                damage: strike.blocked,
                ..hit
            });
        }
        if strike.damage == 0.0 && strike.absorbed == 0.0 {
            return;
        }
        // Crates, barrels and other props do not count, nor do birds and the like.
        if matches!(self.kind(strike.target), Some(Kind::Gadget { .. }))
            || self.is_harmless(strike.target)
        {
            return;
        }
        let hit = self.credited(at, &strike, step, result);
        if let Some(key) = self.seen.back().map(|seen| seen.key)
            && self.put_off(key, &hit, strike.absorbed)
        {
            return;
        }
        self.count(hit, strike.absorbed);
        self.measure(at);
    }

    fn strike(&self, result: Message) -> Option<Strike> {
        let p = &protocol::current().hit;
        let (attacker, target) = (result.int(p.attacker)?, result.int(p.target)?);
        let positive = |field| {
            let value = result.float(field).unwrap_or_default();
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        };
        let ability = result.message(p.ability);
        let damage = positive(p.damage);
        let on_avatar = matches!(self.kind(target), Some(Kind::Avatar(_)));
        let blocked = match on_avatar && self.is_shielded(target) {
            true => (positive(p.sent_damage) - damage).max(0.0),
            false => 0.0,
        };
        Some(Strike {
            attacker,
            target,
            damage,
            // The game does not fill it for a character.
            absorbed: match on_avatar {
                true => 0.0,
                false => positive(p.absorbed),
            },
            blocked,
            caster: ability.and_then(|a| a.int(p.ability_caster)),
            number: ability.and_then(|a| a.int(p.ability_number)),
        })
    }

    /// True for the server's copy of a hit, which corrects it or takes it back. The others
    /// are remembered.
    fn already_seen(&mut self, at: i64, strike: &Strike, result: Message) -> bool {
        let p = &protocol::current().hit;
        let Strike {
            attacker,
            target,
            damage,
            absorbed,
            ..
        } = *strike;
        let key = HitKey {
            attacker,
            target,
            stamp: result.int(p.stamp),
            serial: result.int(p.serial),
            damage: result.float(p.sent_damage).unwrap_or(damage).to_bits(),
        };
        if key.serial == Some(p.refused) {
            let sent = |seen: &&Seen| {
                let serial = seen.key.serial;
                seen.key == HitKey { serial, ..key }
            };
            if let Some(seen) = self.seen.iter().rev().find(sent).copied() {
                self.remove(seen);
                self.answered(Seen {
                    damage: 0.0,
                    absorbed: 0.0,
                    ..seen
                });
            }
            return true;
        }
        let on_avatar = matches!(self.kind(target), Some(Kind::Avatar(_)));
        if let Some(seen) = self.seen.iter_mut().rev().find(|seen| seen.key == key) {
            // The copy holds what the enemy really lost, which the player's game
            // sometimes gets wrong. Without an amount, it lost nothing: its HP are locked.
            let before = *seen;
            seen.confirmed = true;
            if damage > 0.0 || !on_avatar {
                seen.damage = damage;
            }
            if absorbed > 0.0 {
                seen.absorbed = absorbed;
            }
            let after = *seen;
            self.correct(before, after);
            self.answered(after);
            if !before.confirmed {
                self.hit_confirmed(at, after);
            }
            return true;
        }
        self.seen.push_back(Seen {
            key,
            at,
            damage,
            absorbed,
            confirmed: false,
        });
        if self.seen.len() > REMEMBERED_HITS {
            self.seen.pop_front();
        }
        false
    }

    fn attack(&mut self, at: i64, strike: &Strike, result: Message) -> Option<Move> {
        let p = &protocol::current().hit;
        let event = result.int(p.event).and_then(steps::event);
        let step = event.or_else(|| {
            let ability = result.message(p.ability);
            let place = ability.and_then(|a| a.int(p.ability_place));
            steps::ability(self.effect(strike)?, place.unwrap_or_default())
        });
        let own = strike.attacker == strike.caster.unwrap_or(strike.attacker);
        self.step(at, Some(strike.attacker), step.filter(|_| own)?)
    }

    fn effect(&self, strike: &Strike) -> Option<u64> {
        let key = (strike.caster?, strike.number?);
        self.abilities.get(&key).copied()
    }

    /// The hit, with whoever its damage belongs to and what it comes from.
    fn credited(&self, at: i64, strike: &Strike, step: Option<Move>, result: Message) -> Hit {
        let p = protocol::current();
        let Strike {
            attacker,
            target,
            damage,
            caster,
            number,
            ..
        } = *strike;
        // Reactions also have the target as attacker, but the world as caster:
        // only an effect cast by the target itself is set apart.
        let self_inflicted = attacker == target
            && caster == Some(target)
            && matches!(self.kind(target), Some(Kind::Monster(_)));
        let element = Element::new(result.int(p.hit.element).unwrap_or_default());
        let swirl = number.is_some_and(|number| p.reaction.swirls.contains(&number));
        // A Swirl can also have the world as its attacker.
        let nobody = attacker == target || swirl && Some(attacker) == caster;
        let ticks = nobody && !matches!(self.kind(target), Some(Kind::Avatar(_)));
        let reaction = if swirl {
            Some(Reaction::Swirl)
        } else {
            Reaction::ticking(element)
        };
        let (source, owner) = if self_inflicted {
            (Source::SelfInflicted, attacker)
        } else if ticks && let Some(owner) = self.reaction_owner(target, reaction) {
            owner
        } else {
            self.origin(attacker, target)
        };
        let made = self
            .made_by
            .get(&attacker)
            .or_else(|| self.made_by.get(&caster?));
        let ability = self.effect(strike);
        let gadget = made.and_then(|made| made.kind);
        let place = result
            .message(p.hit.ability)
            .and_then(|a| a.int(p.hit.ability_place));
        let mut hit = Hit {
            at,
            attacker,
            owner,
            source,
            indirect: owner != attacker && !nobody,
            target,
            damage,
            crit: result.int(p.hit.crit) == Some(1),
            element,
            origin: self.hit_origin(attacker, caster, ability),
            ability: ability.or_else(|| made?.ability),
            gadget,
            boost: [p.hit.amplified, p.hit.added]
                .into_iter()
                .find_map(|field| Reaction::boosting(result.int(field)?)),
            direct: place.and_then(|place| direct::reaction(ability, gadget, place)),
            on_cryo: self.cryo.contains_key(&target),
            event: result.int(p.hit.event).filter(|e| buffs::uses_event(*e)),
            step: step.or_else(|| made?.step),
            impact: result
                .message(p.hit.collision)
                .and_then(|collision| point(collision.message(p.hit.point)?)),
        };
        hit.reread();
        hit
    }

    pub(super) fn count(&mut self, hit: Hit, absorbed: f32) {
        self.never_stopped(hit.at);
        let taken = matches!(self.kind(hit.target), Some(Kind::Avatar(_)));
        let avatar = match hit.source {
            Source::Avatar { avatar, .. } => Some(avatar),
            _ => None,
        };
        let enemy = if taken { hit.owner } else { hit.target };
        if matches!(self.kind(enemy), Some(Kind::Monster(_))) {
            self.resume(hit.at, &[enemy], avatar);
        }
        let last = self.fights.back().map(Fight::last_at);
        if last.is_none_or(|last| last.is_some() && self.over()) {
            self.push_fight();
        }
        self.end = End::Running;
        // The last hits can come just after it.
        let after = |end: &i64| hit.at - end <= super::DOMAIN_END_MS;
        self.domain_end = self.domain_end.filter(after);
        self.open_fight(hit.at);
        let Some(fight) = self.fights.back_mut() else {
            return;
        };
        if let Some(id) = self.mover
            && let Some(place) = self.places.get(&id)
        {
            fight.place(id, *place);
        }
        if taken {
            fight.taken.push(hit);
            return;
        }
        if let Some(enemy) = self.entities.get(&hit.target) {
            fight.enemies.insert(hit.target, enemy.clone());
            if let Some(place) = self.places.get(&hit.target) {
                fight.place(hit.target, *place);
            }
        }
        // The HP left comes after the hit: this is what the enemy had before.
        fight.note(hit.at, hit.target, &self.gauges);
        if absorbed > 0.0 {
            fight.absorbed.push(Hit {
                damage: absorbed,
                ..hit.clone()
            });
        }
        if hit.damage == 0.0 {
            // Nothing but the shield was hit.
        } else if hit.source == Source::SelfInflicted {
            fight.self_inflicted.push(hit);
        } else {
            fight.hits.push(hit);
        }
    }

    /// Before the first hit of a fight: what was already known then.
    fn open_fight(&mut self, at: i64) {
        let team = self.team_avatars();
        let own = self.own_avatars();
        let stage = self.stage.or(self.dps_test.map(|test| test.id));
        let buffs = self.concerning_buffs();
        let auras = self.auras_at(at);
        let shields = self.opening_shields();
        let Some(fight) = self.fights.back_mut().filter(|f| f.last_at().is_none()) else {
            return;
        };
        fight.own = own;
        fight.endgame = self.endgame;
        fight.stage = stage;
        fight.team = team;
        fight.timer = self.timer.take().map(Timer::new);
        let mut early = std::mem::take(&mut self.early_casts);
        early.retain(|c| at - c.at <= OPENING_MS);
        fight.casts.extend(early);
        let mut early = std::mem::take(&mut self.early_motions);
        early.retain(|m| at - m.at <= OPENING_MS);
        fight.motions.extend(early);
        let mut early = std::mem::take(&mut self.early_cooldowns);
        early.retain(|c| at - c.at <= OPENING_MS);
        fight.cooldowns.get_or_insert_default().extend(early);
        fight.buffs = buffs;
        fight.auras = auras;
        fight.field.extend(&self.played);
        fight.keep_opening_field(at);
        fight.particles = self.energy.opening(at);
        fight.shields = shields;
        self.client.open(fight, at);
        for id in &self.team {
            fight.note(at, *id, &self.gauges);
        }
    }

    pub(super) fn concerning_buffs(&self) -> Vec<Buff> {
        let concerned = |b: &&Buff| {
            self.team.contains(&b.target) || matches!(self.kind(b.target), Some(Kind::Monster(_)))
        };
        self.buffs.iter().filter(concerned).cloned().collect()
    }

    pub(super) fn remove(&mut self, seen: Seen) {
        let refused = |hit: &Hit| {
            hit.at == seen.at
                && hit.attacker == seen.key.attacker
                && hit.target == seen.key.target
                && (hit.damage == seen.damage || hit.damage == seen.absorbed)
        };
        let blocked = |hit: &Hit| {
            hit.at == seen.at && hit.attacker == seen.key.attacker && hit.target == seen.key.target
        };
        if let Some(fight) = self.fights.back_mut()
            && let Some(index) = fight.blocked.iter().rposition(blocked)
        {
            fight.blocked.remove(index);
        }
        for fight in self.fights.iter_mut().rev() {
            for hits in [&mut fight.hits, &mut fight.absorbed] {
                if let Some(index) = hits.iter().position(refused) {
                    hits.remove(index);
                    return;
                }
            }
        }
    }

    /// Replaces the amounts of a hit already counted.
    fn correct(&mut self, before: Seen, after: Seen) {
        let same = |hit: &Hit, amount: f32| {
            hit.at == before.at
                && hit.attacker == before.key.attacker
                && hit.target == before.key.target
                && hit.damage == amount
        };
        if after.damage == 0.0 && before.damage > 0.0 {
            for fight in self.fights.iter_mut().rev() {
                let mut found = None;
                for hits in [&mut fight.hits, &mut fight.self_inflicted] {
                    if let Some(index) = hits.iter().position(|hit| same(hit, before.damage)) {
                        found = Some(hits.remove(index));
                        break;
                    }
                }
                let Some(hit) = found else { continue };
                // The player's game did not know about the shield.
                if before.absorbed == 0.0 && after.absorbed > 0.0 {
                    fight.absorbed.push(Hit {
                        damage: after.absorbed,
                        ..hit
                    });
                }
                break;
            }
        } else if after.damage != before.damage {
            for fight in self.fights.iter_mut().rev() {
                let lists = [&mut fight.hits, &mut fight.taken, &mut fight.self_inflicted];
                let mut hits = lists.into_iter().flatten();
                if let Some(hit) = hits.find(|hit| same(hit, before.damage)) {
                    hit.damage = after.damage;
                    break;
                }
            }
        }
        if after.absorbed != before.absorbed {
            for fight in self.fights.iter_mut().rev() {
                let mut hits = fight.absorbed.iter_mut();
                if let Some(hit) = hits.find(|hit| same(hit, before.absorbed)) {
                    hit.damage = after.absorbed;
                    break;
                }
            }
        }
    }

    fn hit_origin(
        &self,
        attacker: EntityId,
        caster: Option<EntityId>,
        ability: Option<u64>,
    ) -> Origin {
        let made_by = |id: EntityId| self.made_by.get(&id)?.origin;
        ability
            .and_then(origins::ability)
            .or_else(|| made_by(caster?))
            .or_else(|| made_by(attacker))
            .unwrap_or(Origin::Other)
    }
}
