//! Effects on characters and enemies: buffs, their amounts, and reactions.

use std::collections::HashMap;

use super::active::LINGER_MS;
use super::{
    Applied, Cast, Combat, Element, EntityId, Giver, Kind, Move, Source, Started, Triggered,
    running, unfinished,
};
use crate::combat::buffs::{self, Buff, Lasts, Stat};
use crate::combat::holds;
use crate::combat::reactions::Reaction;
use crate::protocol;
use crate::protocol::tree::Message;

/// What proves that a skill is held comes within this time.
const HOLD_MS: i64 = 1_500;
/// The most energy of a character, for each element.
const MAX_ENERGY: std::ops::RangeInclusive<u64> = 70..=76;
/// Varesa and Flins: their second burst costs less.
const TWO_BURSTS: [u64; 2] = [10000111, 10000120];
/// No effect lasts a day, even slowed down.
const LONGEST_MS: f64 = 86_400_000.0;

impl Combat {
    pub(super) fn added_abilities(&mut self, at: i64, message: Message) {
        let p = &protocol::current().abilities;
        for entry in message.messages(p.entry) {
            if let Some(entity) = entry.int(p.entity)
                && let Some(data) = entry.message(p.data)
                && let Some(added) = data.message(p.added)
            {
                self.ability(entity, added);
            }
            self.params_of(at, entry);
            self.started_with(at, entry);
        }
    }

    /// Those of the team start with its abilities, not in a report. So do some that a teammate
    /// gives.
    fn started_with(&mut self, at: i64, entry: Message) {
        let p = protocol::current();
        let int = |field| {
            entry
                .message(p.effect.head)
                .and_then(|head| head.int(field))
        };
        if entry.int(p.reaction.kind) == Some(p.effect.kind)
            && let Some(target) = entry.int(p.reaction.target)
            && let step = int(p.effect.step).unwrap_or_default()
            && let own = int(p.effect.number).and_then(|n| self.abilities.get(&(target, n)))
            && (is_from_another(entry, target)
                || int(p.effect.server).is_some()
                || own.is_some_and(|effect| buffs::is_resonance(*effect, step)))
        {
            self.buff(at, target, entry, entry.message(p.reaction.data));
        }
    }

    /// The state an enemy appears in, protected already for example, and what a zone gives to
    /// those who are in it when it appears, such as Bennett in his own.
    pub(super) fn first_effects(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        for entry in message.messages(p.first_effects.entry) {
            if entry.int(p.reaction.kind) == Some(p.effect.kind)
                && let Some(target) = entry.int(p.reaction.target)
                && (self.own_effects.contains_key(&target) || is_from_another(entry, target))
            {
                self.buff(at, target, entry, entry.message(p.reaction.data));
            }
        }
    }

    pub(super) fn reports(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        for entry in message.messages(p.reaction.entry) {
            let Some(target) = entry.int(p.reaction.target) else {
                continue;
            };
            let data = entry.message(p.reaction.data);
            let kind = entry.int(p.reaction.kind);
            if kind == Some(p.effect.kind) {
                self.buff(at, target, entry, data);
                self.effect_step(at, target, entry, data);
            } else if kind == Some(p.particle.made) {
                self.makes_energy(at, target, entry, data);
            } else if kind == Some(p.effect.timer) {
                self.aura_told(at, target, entry, data);
                self.timer(at, target, entry, data);
            } else if kind.is_none() {
                self.acts(at, target, entry);
            } else if !self.params_of(at, entry)
                && let Some(data) = data
            {
                if kind == Some(p.reaction.triggered) {
                    self.reaction(at, target, data);
                } else if kind == Some(p.reaction.owned) {
                    self.own_reaction(target, data);
                }
            }
        }
    }

    fn taken_off(&mut self, at: i64, target: EntityId, number: u64) {
        self.shield_ends(at, (target, number));
        buffs::end(&mut self.buffs, target, number, at);
        self.ended
            .retain(|b| b.end.is_some_and(|end| at - end < LINGER_MS));
        self.ended
            .extend(self.buffs.extract_if(.., |b| b.end.is_some()));
        let other = |g: &Giver| (g.target, g.number) != (target, number);
        self.givers.retain(other);
        if let Some(fight) = unfinished(&mut self.fights, self.end) {
            buffs::end(&mut fight.buffs, target, number, at);
        }
        self.aura_ends(at, (target, number));
        if let Some(numbers) = self.cryo.get_mut(&target) {
            numbers.retain(|known| *known != number);
            if numbers.is_empty() {
                self.cryo.remove(&target);
            }
        }
    }

    /// The effect that the packet names, or the one that has this number on its caster.
    fn named(&self, ability: Option<(EntityId, u64)>, data: Option<Message>) -> Option<u64> {
        let p = &protocol::current().effect;
        let told = data.and_then(|d| d.message(p.effect)?.int(p.effect_hash));
        told.or_else(|| self.abilities.get(&ability?).copied())
    }

    fn buff(&mut self, at: i64, target: EntityId, entry: Message, data: Option<Message>) {
        let before = self.added_mastery(target);
        self.change_buff(at, target, entry, data);
        if self.added_mastery(target) != before {
            self.give_with_new_mastery(at, target);
        }
    }

    /// What buffs add to the EM of a character: the stats of their page do not have it.
    fn added_mastery(&self, entity: EntityId) -> f32 {
        let on = self.buffs.iter().filter(|b| b.target == entity);
        let stats = on.flat_map(|b| &b.stats);
        let mastery = stats.filter(|(stat, _)| *stat == Stat::Mastery);
        mastery.filter_map(|(_, value)| *value).sum()
    }

    /// The game works out at each hit the damage that goes by the EM of whoever gives it.
    fn give_with_new_mastery(&mut self, at: i64, caster: EntityId) {
        let concerned =
            |g: &&Giver| g.caster == caster && buffs::depends(g.effect, g.step, *buffs::MASTERY);
        let givers: Vec<Giver> = self.givers.iter().filter(concerned).copied().collect();
        for giver in givers {
            let running = |b: &&Buff| (b.target, b.number) == (giver.target, giver.number);
            let stacks = self.buffs.iter().filter(running).filter_map(Buff::stacks);
            // The count goes on.
            let since = stacks.map(|stacks| stacks.since).min();
            self.replace_bonuses(at, giver, since.unwrap_or(at));
        }
    }

    fn change_buff(&mut self, at: i64, target: EntityId, entry: Message, data: Option<Message>) {
        let p = &protocol::current().effect;
        let head = entry.message(p.head);
        let int = |message: Option<Message>, field| message.and_then(|m| m.int(field));
        let Some(number) = instance(entry) else {
            return;
        };
        // Also when the end of the one before was missed.
        self.taken_off(at, target, number);
        if int(data, p.ended) == Some(1) {
            return;
        }
        let caster = int(head, p.caster).unwrap_or(target);
        let ability = int(head, p.number).map(|number| (caster, number));
        let effect = self.named(ability, data);
        // The first step is left out.
        let step = int(head, p.step).unwrap_or_default();
        if let Some(effect) = effect {
            self.shield_starts(at, (target, number), caster, effect, step);
            self.cooldown_changes((at, target), caster, ability, (effect, step));
        }
        if !buffs::follows(self.kind(target)) {
            return;
        }
        let own = caster == target && matches!(self.kind(target), Some(Kind::Monster(_)));
        let effect = effect.or_else(|| {
            let (_, number) = ability.filter(|_| own)?;
            self.own_effect(target, number, step)
        });
        if effect.is_some_and(buffs::is_cryo) {
            self.cryo.entry(target).or_default().push(number);
        }
        if let Some(effect) = effect {
            self.aura_starts(at, (target, number), effect, step);
        }
        let mut told = amounts(data).peekable();
        let computed = effect.and_then(|effect| {
            buffs::computed(effect, step, |name| match own {
                // What the enemy's effects share can change without a new start.
                true => self.params.get(&ability?)?.get(&name).copied(),
                false => self.amount(ability?, name),
            })
        });
        let stats = if told.peek().is_some() {
            let told = buffs::told(told);
            if let Some(compared) = &mut self.compared
                && let Some(effect) = effect
                && let Some(computed) = computed
            {
                compared.push((effect, step, told.clone(), computed));
            }
            told
        } else {
            computed.unwrap_or_default()
        };
        let source = self.giver(head, caster, target);
        let lasts = effect.and_then(|effect| {
            self.start_step(at, (caster, effect, step), (target, number));
            let started = |step| {
                let started = self.started.get(&(caster, effect, step))?;
                Some((started.at, started.timer))
            };
            buffs::lasts(
                effect,
                step,
                at,
                |name| self.amount(ability?, name),
                started,
            )
        });
        if let Some(effect) = effect.filter(|effect| buffs::has_bonuses(*effect, step)) {
            let giver = Giver {
                target,
                number,
                caster,
                ability: ability.map(|(_, number)| number),
                source,
                effect,
                step,
                lasts,
            };
            self.givers.push(giver);
            self.give(at, giver, at);
        }
        // An enemy's own effects are only worth showing when we know what they do.
        if stats.is_empty() || own && stats.iter().any(|(_, value)| value.is_none()) {
            return;
        }
        let buff = Buff {
            at,
            end: None,
            target,
            number,
            source,
            effect,
            step,
            stats,
            bonus: None,
            lasts,
        };
        self.start_buff(buff);
    }

    fn giver(&self, head: Option<Message>, caster: EntityId, target: EntityId) -> Source {
        let p = &protocol::current().effect;
        if head.is_some_and(|head| head.int(p.server).is_some()) {
            // Food or a benediction of the Abyss: nobody's talent.
            Source::Unattributed
        } else if caster == target {
            self.source(target)
        } else {
            self.origin(caster, target).0
        }
    }

    fn start_step(&mut self, at: i64, step: (EntityId, u64, u64), place: (EntityId, u64)) {
        let place = Some(place);
        let reused = self.started.values_mut().filter(|s| s.place == place);
        reused.for_each(|s| s.place = None);
        let timer = None;
        self.started.insert(step, Started { at, place, timer });
    }

    /// The game tells what is left of an effect: it was given again, or hits slow it down.
    fn timer(&mut self, at: i64, target: EntityId, entry: Message, data: Option<Message>) {
        let p = &protocol::current().effect;
        let place = instance(entry).map(|number| (target, number));
        let rate = data.and_then(|d| d.float(p.rate)).filter(|r| *r > 0.0);
        let (Some(data), Some(place), Some(rate)) = (data, place, rate) else {
            return;
        };
        // Zero is left out.
        let left = data.float(p.left).unwrap_or_default();
        let ms = |percent: f32| {
            let ms = f64::from(percent) / f64::from(rate) * 1000.0;
            ms.clamp(0.0, LONGEST_MS) as i64
        };
        // It does not go down during a pause.
        let until = self.stopped.unwrap_or(at) + ms(left);
        let timer = Lasts::new(until - ms(100.0), until);
        let mut started = self.started.iter_mut();
        let found = started.find(|(_, s)| s.place == Some(place));
        let driver = found.map(|(key, started)| {
            started.timer = Some(timer.same_unit(started.timer));
            *key
        });
        let started = &self.started;
        // Its own time, unless it follows another step, which may be this one.
        let follows = |caster, effect: Option<u64>, step, on: (EntityId, u64)| {
            let given_by = effect.and_then(|effect| {
                let given_by = buffs::driver(effect, step)?;
                let known = started.contains_key(&(caster, effect, given_by));
                known.then_some((caster, effect, given_by))
            });
            given_by.map_or(on == place, |given_by| Some(given_by) == driver)
        };
        let buffs = self.buffs.iter_mut().filter_map(|b| {
            let caster = b.source.entity().unwrap_or(b.target);
            let follows = follows(caster, b.effect, b.step, (b.target, b.number));
            follows.then_some(&mut b.lasts)
        });
        let givers = self.givers.iter_mut().filter_map(|g| {
            let follows = follows(g.caster, Some(g.effect), g.step, (g.target, g.number));
            follows.then_some(&mut g.lasts)
        });
        // The others are zones, or nothing says that they end.
        buffs
            .chain(givers)
            .flatten()
            .for_each(|lasts| *lasts = lasts.retold(timer));
    }

    fn own_effect(&mut self, id: EntityId, number: u64, step: u64) -> Option<u64> {
        let effects = *self.own_effects.get(&id)?;
        if effects.fits(number, step) {
            return effects.effect(number);
        }
        // What was found before is as wrong as this one.
        self.own_effects.remove(&id);
        let known = |b: &Buff| b.effect.is_some_and(|effect| effects.has(effect));
        let own = |b: &Buff| b.target == id && known(b);
        self.buffs.retain(|b| !own(b));
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.buffs.retain(|b| !own(b));
        }
        None
    }

    fn start_buff(&mut self, buff: Buff) {
        if let Some(fight) = running(&mut self.fights, self.end) {
            buffs::start(&mut fight.buffs, buff.clone());
        }
        buffs::start(&mut self.buffs, buff);
    }

    pub(super) fn forget_buffs(&mut self, gone: impl Fn(EntityId, Option<Kind>) -> bool) {
        let entities = &self.entities;
        let stays = |target| !gone(target, entities.get(&target).map(|e| e.kind));
        self.buffs.retain(|b| stays(b.target));
        self.ended.retain(|b| stays(b.target));
        self.givers.retain(|g| stays(g.target));
        self.shields.retain(|_, s| s.target.is_none_or(stays));
        self.cryo.retain(|target, _| stays(*target));
        self.auras.retain(|(target, _), _| stays(*target));
        self.started.retain(|(caster, ..), _| stays(*caster));
    }

    fn give(&mut self, at: i64, giver: Giver, since: i64) {
        let Giver { effect, step, .. } = giver;
        let own = giver.caster == giver.target;
        for (stats, limits) in buffs::bonuses(effect, step, since, own, &(&*self, giver)) {
            self.start_buff(Buff {
                at,
                end: None,
                target: giver.target,
                number: giver.number,
                source: giver.source,
                effect: Some(effect),
                step,
                stats,
                bonus: Some(limits),
                lasts: giver.lasts,
            });
        }
    }

    fn give_again(&mut self, at: i64, entity: EntityId, changed: &[u64]) {
        let concerned = |g: &&Giver| {
            let depends = |name: &u64| buffs::depends(g.effect, g.step, *name);
            [g.caster, g.target].contains(&entity) && changed.iter().any(depends)
        };
        let givers: Vec<Giver> = self.givers.iter().filter(concerned).copied().collect();
        for giver in givers {
            self.replace_bonuses(at, giver, at);
        }
    }

    fn replace_bonuses(&mut self, at: i64, giver: Giver, since: i64) {
        let (target, number) = (giver.target, giver.number);
        buffs::end_bonuses(&mut self.buffs, target, number, at);
        if let Some(fight) = unfinished(&mut self.fights, self.end) {
            buffs::end_bonuses(&mut fight.buffs, target, number, at);
        }
        self.give(at, giver, since);
        self.buffs.retain(|b| b.end.is_none());
    }

    /// An amount used by an effect, known by its caster and number, by hash of its name.
    pub(super) fn amount(&self, ability: (EntityId, u64), name: u64) -> Option<f32> {
        let (caster, _) = ability;
        let own = self.params.get(&ability).and_then(|own| own.get(&name));
        own.copied()
            .or_else(|| self.shared(caster, name))
            .or_else(|| {
                let Some(Kind::Avatar(avatar)) = self.kind(caster) else {
                    return None;
                };
                let stats = self.stats.get(&avatar)?;
                stats.get(&buffs::fight_prop(name)?).copied()
            })
    }

    fn shared(&self, entity: EntityId, name: u64) -> Option<f32> {
        self.shared_params.get(&(entity, name)).map(|(v, _)| *v)
    }

    /// What the effects of an entity share when it appears. It appears again at each swap.
    pub(super) fn shared_start<'m>(
        &mut self,
        at: i64,
        entity: EntityId,
        params: impl Iterator<Item = Message<'m>>,
    ) {
        for (name, value) in params.filter_map(param) {
            if self.shared(entity, name) != Some(value) {
                self.shared_params.insert((entity, name), (value, at));
            }
        }
    }

    /// Whether an entry is about the amounts of effects.
    fn params_of(&mut self, at: i64, entry: Message) -> bool {
        let p = protocol::current();
        let a = &p.ability;
        let kind = entry.int(p.reaction.kind);
        let told = [a.changed_param, a.all_params, a.shared_param];
        if !kind.is_some_and(|kind| told.contains(&kind)) {
            return false;
        }
        if let Some(target) = entry.int(p.reaction.target) {
            self.change_params(at, target, kind, entry, entry.message(p.reaction.data));
        }
        true
    }

    fn change_params(
        &mut self,
        at: i64,
        entity: EntityId,
        kind: Option<u64>,
        entry: Message,
        data: Option<Message>,
    ) {
        let p = protocol::current();
        let Some(data) = data else {
            return;
        };
        if kind == Some(p.ability.shared_param) {
            if let Some((name, value)) = param(data) {
                self.shared_params.insert((entity, name), (value, at));
                self.give_again(at, entity, &[name]);
            }
            return;
        }
        let head = entry.message(p.effect.head);
        let caster = head.and_then(|h| h.int(p.effect.caster));
        let Some(number) = head.and_then(|h| h.int(p.effect.number)) else {
            return;
        };
        let caster = caster.unwrap_or(entity);
        let changed: Vec<(u64, f32)> = if kind == Some(p.ability.all_params) {
            let all = data.messages(p.ability.all_params_list);
            all.filter_map(param).collect()
        } else {
            param(data).into_iter().collect()
        };
        let names: Vec<u64> = changed.iter().map(|(name, _)| *name).collect();
        let known = self.params.entry((caster, number)).or_default();
        known.extend(changed);
        self.give_again(at, caster, &names);
    }

    /// Some steps only follow a skill that is held.
    fn effect_step(&mut self, at: i64, target: EntityId, entry: Message, data: Option<Message>) {
        let p = &protocol::current().effect;
        let int = |message: Option<Message>, field| message.and_then(|m| m.int(field));
        let head = entry.message(p.head);
        if int(data, p.ended) == Some(1) {
            return;
        }
        let caster = int(head, p.caster).or_else(|| int(data, p.data_caster));
        let caster = caster.unwrap_or(target);
        let effect = int(data.and_then(|d| d.message(p.effect)), p.effect_hash);
        let effect = effect.or_else(|| {
            let number = int(head, p.number)?;
            self.abilities.get(&(caster, number)).copied()
        });
        // The first step is left out.
        let step = int(head, p.step).unwrap_or_default();
        if !effect.is_some_and(|effect| holds::proves(effect, step)) || !self.team.contains(&caster)
        {
            return;
        }
        let Some(Kind::Avatar(avatar)) = self.kind(caster) else {
            return;
        };
        let casts: &mut dyn Iterator<Item = &mut Cast> = match running(&mut self.fights, self.end) {
            Some(fight) => &mut fight.casts.iter_mut().rev(),
            None => &mut self.early_casts.iter_mut().rev(),
        };
        let press = casts
            .take_while(|c| at - c.at <= HOLD_MS)
            .find(|c| c.avatar == avatar && c.kind == Move::Skill);
        if let Some(press) = press {
            press.held = true;
        }
    }

    fn reaction(&mut self, at: i64, target: EntityId, data: Message) {
        let p = protocol::current();
        let element = |field| data.int(field).unwrap_or_default();
        let elements = (element(p.reaction.before), element(p.reaction.after));
        let Some(id) = data.int(p.reaction.id) else {
            return;
        };
        let reaction = Reaction::new(id, elements);
        let applied = Reaction::is_application(id)
            .then(|| Element::new(elements.1))
            .filter(|element| element.key().is_some());
        if reaction.is_none() && applied.is_none() {
            return;
        }
        // Characters get frozen too, and grass burns. As for hits, a target never
        // announced counts: Aaru may have started after it appeared.
        let counts = match self.kind(target) {
            Some(Kind::Monster(_)) | None => !self.is_harmless(target),
            Some(Kind::Gadget { .. }) => reaction.is_some_and(Reaction::on_core),
            Some(Kind::Avatar(_)) => false,
        };
        let Some(trigger) = data.int(p.reaction.trigger).filter(|_| counts) else {
            return;
        };
        let (source, _) = self.origin(trigger, target);
        let Some(fight) = running(&mut self.fights, self.end) else {
            return;
        };
        if let Some(reaction) = reaction {
            fight.reactions.push(Triggered {
                at,
                source,
                target,
                reaction,
            });
        } else if let Some(element) = applied {
            fight.applications.push(Applied {
                at,
                source,
                target,
                element,
            });
        }
    }

    /// Whose damage a reaction deals from now on: each new trigger may change it. A
    /// burning enemy sometimes names itself: the last character then keeps the damage.
    fn own_reaction(&mut self, target: EntityId, data: Message) {
        let p = protocol::current();
        if let Some(owner) = data.int(p.reaction.owner)
            && owner != target
            && let Some(id) = data.int(p.reaction.owned_id)
            && let Some(reaction) = Reaction::new(id, (0, 0))
        {
            self.reaction_owners.insert((target, reaction), owner);
        }
    }

    /// The game does not name the character as the attacker when a reaction ticks, nor on
    /// the enemy that is swirled.
    pub(super) fn reaction_owner(
        &self,
        target: EntityId,
        reaction: Option<Reaction>,
    ) -> Option<(Source, EntityId)> {
        let owner = self.reaction_owners.get(&(target, reaction?))?;
        let (source, owner) = self.origin(*owner, target);
        matches!(source, Source::Avatar { .. }).then_some((source, owner))
    }

    pub(super) fn ability(&mut self, caster: EntityId, ability: Message) {
        let p = protocol::current();
        let name = ability.message(p.ability.name);
        if let Some(hash) = name.and_then(|n| n.int(p.ability.name_hash))
            && let Some(number) = ability.int(p.ability.number)
        {
            self.abilities.insert((caster, number), hash);
            let params = ability.messages(p.ability.param).filter_map(param);
            let params: HashMap<u64, f32> = params.collect();
            if params.is_empty() {
                self.params.remove(&(caster, number));
            } else {
                self.params.insert((caster, number), params);
            }
        }
    }
}

/// The number of an effect on its target. The server counts its own apart, from 1 too.
pub(super) fn instance(entry: Message) -> Option<u64> {
    const SERVER: u64 = 1 << 32;
    let p = &protocol::current().effect;
    let head = entry.message(p.head)?;
    let number = head.int(p.instance)?;
    Some(head.int(p.server).map_or(number, |_| number | SERVER))
}

/// Whether a step of an effect comes from somebody else, or from a zone.
fn is_from_another(entry: Message, target: EntityId) -> bool {
    let p = &protocol::current().effect;
    let caster = entry.message(p.head).and_then(|head| head.int(p.caster));
    caster.is_some_and(|caster| caster != target)
}

/// An amount used by an effect: hash of its name, and value.
fn param(message: Message) -> Option<(u64, f32)> {
    let p = &protocol::current().ability;
    let name = message.message(p.param_name)?.int(p.name_hash)?;
    // A zero value may be omitted.
    let value = message.float(p.param_value).unwrap_or_default();
    Some((name, value))
}

impl buffs::Known for (&Combat, Giver) {
    fn param(&self, name: u64) -> Option<f32> {
        let (combat, giver) = self;
        let ability = giver.ability.map(|ability| (giver.caster, ability));
        let amount = ability.and_then(|ability| combat.amount(ability, name))?;
        if name == *buffs::MASTERY {
            return Some(amount + combat.added_mastery(giver.caster));
        }
        Some(amount)
    }

    fn theirs(&self, name: u64) -> Option<f32> {
        let (combat, giver) = self;
        let told = combat.shared(giver.target, name);
        if !buffs::is_burst_energy(name) {
            // The game does not tell those that are still 0.
            return told.or(Some(0.0));
        }
        told.or_else(|| {
            let Some(Kind::Avatar(avatar)) = combat.kind(giver.target) else {
                return None;
            };
            let stats = combat.stats.get(&avatar)?;
            let energy = MAX_ENERGY.filter_map(|prop| stats.get(&prop).copied());
            let energy: f32 = energy.fold(0.0, f32::max);
            (energy > 0.0 && !TWO_BURSTS.contains(&avatar)).then_some(energy)
        })
    }

    fn told_at(&self, name: u64) -> Option<i64> {
        let (combat, giver) = self;
        let told = combat.shared_params.get(&(giver.caster, name));
        told.map(|(_, at)| *at)
    }
}

/// The stats that the packet tells, by the hash of their name.
fn amounts(data: Option<Message<'_>>) -> impl Iterator<Item = (u64, f32)> {
    let p = &protocol::current().effect;
    let told = data.into_iter().flat_map(|d| d.messages(p.property));
    told.filter_map(|property| {
        let name = property.message(p.property_name)?.int(p.effect_hash)?;
        // A zero value is left out.
        Some((name, property.float(p.property_value).unwrap_or_default()))
    })
}
