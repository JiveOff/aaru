//! Characters, enemies and summons: who is there, and who owns what.

use std::collections::BTreeMap;

use super::{Combat, End, Entity, EntityId, Hit, KEPT_SWAPS, Kind, Made, Place, Source, running};
use crate::account::gear;
use crate::combat::buffs::{self, OwnEffects};
use crate::combat::endgame::Endgame;
use crate::combat::moves::point;
use crate::combat::origins;
use crate::combat::steps;
use crate::map::tracker;
use crate::protocol::tree::Message;
use crate::protocol::{self, PROP_HP, PROP_MAX_HP, PROP_RESISTS, props};

impl Combat {
    pub(super) fn appear(&mut self, at: i64, message: Message) {
        for entity in message.messages(protocol::current().appear.entity) {
            let Some(id) = self.entity(at, entity) else {
                continue;
            };
            self.appear_at(at, id, entity);
            // Only the active character appears; in co-op, other
            // players' characters do too.
            if !self.lobby
                && let Some(Kind::Avatar(avatar)) = self.kind(id)
                && (self.team.is_empty() || self.team_avatars().contains(&avatar))
            {
                self.take_field(at, id, avatar);
            }
        }
    }

    /// A team changed from the menu does not appear: whoever moves first is played. All the
    /// others stay still.
    pub(super) fn moved(&mut self, at: i64, id: EntityId) {
        let Some(Kind::Avatar(avatar)) = self.kind(id).filter(|_| !self.lobby) else {
            return;
        };
        let team = self.team_avatars();
        if self.on_field.is_none_or(|played| !team.contains(&played)) {
            self.take_field(at, id, avatar);
        }
    }

    fn take_field(&mut self, at: i64, id: EntityId, avatar: u64) {
        self.on_field = Some(avatar);
        self.played.push_back((at, id));
        if self.played.len() > KEPT_SWAPS {
            self.played.pop_front();
        }
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.field.push((at, id));
        }
    }

    fn appear_at(&mut self, at: i64, id: EntityId, entity: Message) {
        let p = protocol::current();
        let motion = entity.message(p.entity.motion);
        let here = motion.and_then(|m| m.message(p.motion.position));
        if let Some(here) = here.and_then(point)
            && !matches!(self.kind(id), Some(Kind::Gadget { .. }))
        {
            let state = None;
            self.place(id, Place { at, here, state });
        }
    }

    pub(super) fn new_team(&mut self, at: i64, message: Message) {
        let p = &protocol::current().team;
        let team: Vec<EntityId> = message
            .messages(p.member)
            .filter_map(|m| {
                let id = self.entity(at, m.message(p.entity)?)?;
                // The characters themselves are not told after a login straight into a stage.
                if let (Some(guid), Some(Kind::Avatar(avatar))) =
                    (m.int(p.avatar_guid), self.kind(id))
                {
                    self.characters.insert(guid, avatar);
                }
                Some(id)
            })
            .collect();
        if team.is_empty() {
            return;
        }
        let sorted = |mut team: Vec<u64>| {
            team.sort_unstable();
            team
        };
        let before = sorted(self.team_avatars());
        self.own.extend(&team);
        self.team = team;
        // The game only allows it out of combat. While a fight goes on,
        // it is the first news of the team, late.
        let changed = !before.is_empty() && before != sorted(self.team_avatars());
        let next_half = self.left_abyss_half(&before);
        if changed && self.released() {
            self.end = End::Final;
        }
        if next_half {
            self.half_end = Some(at);
            self.played.clear();
            self.energy.clear();
        }
        // The game puts their effects back, without a word on the old ones.
        self.forget_buffs(|_, kind| !matches!(kind, Some(Kind::Monster(_))));
        self.claim_early_hits();
    }

    /// The second team of an Abyss chamber is told right after the last hit of the first, before
    /// the game lists no enemy: someone who fought is no longer there.
    fn left_abyss_half(&self, before: &[u64]) -> bool {
        let team = self.team_avatars();
        let gone = |avatar: &u64| before.contains(avatar) && !team.contains(avatar);
        let by_gone =
            |hit: &Hit| matches!(&hit.source, Source::Avatar { avatar, .. } if gone(avatar));
        matches!(self.endgame, Some(Endgame::Abyss { .. }))
            && self.end == End::Running
            && self
                .fights
                .back()
                .is_some_and(|f| f.hits.iter().any(by_gone))
    }

    /// A projectile or summon created by the game itself.
    pub(super) fn local_gadget(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        let Some(id) = message.int(p.local_gadget.id) else {
            return;
        };
        let owner = message.int(p.local_gadget.owner);
        let kind = message.int(p.local_gadget.kind);
        let ability = message
            .message(p.local_gadget.ability)
            .and_then(|name| name.int(p.ability.name_hash));
        // An object of unknown origin keeps its creator's.
        let origin = ability
            .and_then(origins::ability)
            .or_else(|| origins::gadget(kind?))
            .or_else(|| self.made_by.get(&owner?)?.origin);
        let entity = Entity {
            kind: Kind::Gadget { owner },
            level: None,
            hp: None,
            max_hp: None,
            resists: None,
        };
        self.entities.insert(id, entity);
        let step = steps::gadget(kind, ability).and_then(|step| self.step(at, owner, step));
        let made = Made {
            origin,
            ability,
            kind,
            step,
        };
        self.made_by.insert(id, made);
    }

    pub(super) fn changed_stats(&mut self, at: i64, message: Message) {
        let p = &protocol::current().stats;
        let owned = message.int(p.avatar_guid);
        let Some(avatar) = owned.and_then(|guid| self.characters.get(&guid)).copied() else {
            return;
        };
        let changed = message.messages(p.entry).filter_map(|entry| {
            // A zero value may be omitted.
            Some((entry.int(p.id)?, entry.float(p.value).unwrap_or_default()))
        });
        let changed: Vec<(u64, f32)> = changed.collect();
        let entity = |id: &&EntityId| self.kind(**id) == Some(Kind::Avatar(avatar));
        let entity = self.team.iter().find(entity).copied();
        self.stats
            .entry(avatar)
            .or_default()
            .extend(changed.iter().copied());
        if let Some(id) = entity {
            self.told(at, id, changed.into_iter(), false);
        }
    }

    pub(super) fn changed_props(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        let id = message.int(p.props.entity);
        let released = self.released();
        if let Some(entity) = id.and_then(|id| self.entities.get_mut(&id)) {
            entity.props(message, p.props.prop);
            // It gave up and went home.
            let known = self.fights.back().and_then(|f| f.enemies.get(&id?));
            if released && known.is_some_and(|e| e.kind == entity.kind && entity.healed_since(e)) {
                self.end = End::Final;
            }
            // The game reuses the same ID for the next boss: a finished
            // fight, or a dead enemy, no longer changes.
            let fight = running(&mut self.fights, self.end);
            if let Some(enemy) = fight.and_then(|f| f.enemies.get_mut(&id?))
                && enemy.kind == entity.kind
                && enemy.hp != Some(0.0)
            {
                if !entity.shrunk_since(enemy) {
                    *enemy = entity.clone();
                } else if entity.hp == Some(0.0) {
                    enemy.hp = entity.hp;
                }
            }
        }
        if let Some(id) = id {
            if props(message, p.props.prop).any(|(prop, _)| prop == PROP_HP) {
                self.hp_told(at, id);
            }
            self.told(at, id, props(message, p.props.prop), false);
        }
    }

    fn entity(&mut self, at: i64, message: Message) -> Option<EntityId> {
        let p = protocol::current();
        let id = message.int(p.entity.id)?;
        let state = message
            .message(p.entity.abilities)
            .and_then(|a| a.message(p.entity.abilities_state));
        if let Some(state) = state {
            for ability in state.messages(p.entity.ability) {
                self.ability(id, ability);
            }
            if message.message(p.entity.avatar).is_some() {
                self.shared_start(at, id, state.messages(p.entity.shared_param));
            }
        }
        let kind = if let Some(avatar) = message.message(p.entity.avatar) {
            Kind::Avatar(avatar.int(p.entity.avatar_id)?)
        } else if let Some(monster) = message.message(p.entity.monster) {
            let kind = monster.int(p.entity.monster_id)?;
            // The game reuses its numbers.
            self.forget_hp(id);
            self.params.retain(|(caster, _), _| *caster != id);
            match OwnEffects::new(kind, &monster.ints(p.entity.monster_affix)) {
                Some(effects) => self.own_effects.insert(id, effects),
                None => self.own_effects.remove(&id),
            };
            Kind::Monster(kind)
        } else {
            let gadget = message.message(p.entity.gadget)?;
            self.energy_appears(at, id, message, gadget);
            Kind::Gadget {
                owner: gadget.int(p.entity.gadget_owner),
            }
        };
        if let Kind::Monster(monster) = kind {
            self.latest.insert(monster, id);
            self.forget_buffs(|target, _| target == id);
        }
        // The game reuses its numbers.
        self.reaction_owners.retain(|(target, _), _| *target != id);
        let mut entity = Entity {
            kind,
            level: tracker::level(message),
            hp: None,
            max_hp: None,
            resists: None,
        };
        entity.props(message, p.entity.prop);
        self.entities.insert(id, entity);
        self.told(at, id, props(message, p.entity.prop), true);
        Some(id)
    }

    /// The team is sometimes announced just after its first hits.
    fn claim_early_hits(&mut self) {
        let team = self.team_avatars();
        let own = self.own_avatars();
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.own.extend(own);
            if fight.team.is_empty() {
                fight.team = team;
            }
        }
        if let Some(fight) = self.fights.back_mut() {
            let hits = fight.hits.iter_mut().chain(&mut fight.absorbed);
            let hits = hits.map(|h| &mut h.source);
            let reactions = fight.reactions.iter_mut().map(|r| &mut r.source);
            let applications = fight.applications.iter_mut().map(|a| &mut a.source);
            let buffs = fight.buffs.iter_mut().map(|b| &mut b.source);
            let heals = fight.heals.iter_mut().map(|h| &mut h.source);
            let particles = fight.particles.iter_mut().map(|p| &mut p.source);
            let shields = fight.shields.iter_mut().chain(self.shields.values_mut());
            let shields = shields.map(|s| &mut s.source);
            let given = buffs.chain(heals).chain(particles).chain(shields);
            for source in hits.chain(reactions).chain(applications).chain(given) {
                if let Source::Avatar { entity, team, .. } = source {
                    *team |= self.own.contains(entity);
                }
            }
        }
    }

    pub(super) fn own_avatars(&self) -> BTreeMap<EntityId, u64> {
        let avatar = |id: &EntityId| match self.kind(*id)? {
            Kind::Avatar(avatar) => Some((*id, avatar)),
            _ => None,
        };
        self.own.iter().filter_map(avatar).collect()
    }

    pub fn kind(&self, id: EntityId) -> Option<Kind> {
        self.entities.get(&id).map(|e| e.kind)
    }

    /// An ordinary animal: hitting it is not a fight.
    pub(super) fn is_harmless(&self, id: EntityId) -> bool {
        matches!(self.kind(id), Some(Kind::Monster(monster)) if gear::is_harmless(monster))
    }

    pub(super) fn origin(&self, attacker: EntityId, target: EntityId) -> (Source, EntityId) {
        if attacker == target {
            return (Source::Unattributed, attacker);
        }
        let mut id = attacker;
        for _ in 0..5 {
            if let Some(Kind::Gadget { owner: Some(owner) }) = self.kind(id) {
                id = owner;
                continue;
            }
            match self.source(id) {
                Source::Unattributed => break,
                source => return (source, id),
            }
        }
        (Source::Unattributed, attacker)
    }

    pub(super) fn source(&self, id: EntityId) -> Source {
        match self.kind(id) {
            Some(Kind::Avatar(avatar)) => Source::Avatar {
                entity: id,
                avatar,
                team: self.own.contains(&id),
            },
            Some(Kind::Monster(monster)) => Source::Monster(monster),
            _ => Source::Unattributed,
        }
    }
}

impl Entity {
    /// Alive `then`, but not at full HP as it is now.
    pub(super) fn healed_since(&self, then: &Self) -> bool {
        let full = |e: &Self| Some(e.hp? >= e.max_hp?);
        then.hp != Some(0.0) && full(then) == Some(false) && full(self) == Some(true)
    }

    /// A test dummy put back as it was, for example. If the fight goes on, the next hit tells.
    fn shrunk_since(&self, then: &Self) -> bool {
        self.max_hp < then.max_hp
    }

    fn props(&mut self, message: Message, field: u32) {
        for (id, value) in props(message, field) {
            match id {
                PROP_HP => self.hp = Some(value),
                PROP_MAX_HP => self.max_hp = Some(value),
                id => {
                    if let Some(i) = PROP_RESISTS.iter().position(|known| *known == id) {
                        let added = match self.kind {
                            Kind::Monster(monster) => buffs::lasting_resist(monster, i),
                            _ => 0.0,
                        };
                        self.resists.get_or_insert_default()[i] = value + added;
                    }
                }
            }
        }
    }
}
