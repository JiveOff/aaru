//! Which effect heals. The packet of a heal rarely says it: its `tag` is mostly empty. The
//! player's game reports the effect shortly before, as an action without a `kind`.

use super::{Combat, EntityId, Source, buffs};
use crate::protocol;
use crate::protocol::tree::{Message, Value};

/// From 15 to 63 ms on the recordings.
const BEFORE_MS: i64 = 100;

/// An effect that heals has just done something.
#[derive(Clone, Copy, Debug)]
pub(super) struct Acted {
    at: i64,
    healer: EntityId,
    /// The one healed, or the healer for the whole team at once.
    on: EntityId,
    effect: u64,
}

impl Combat {
    pub(super) fn acts(&mut self, at: i64, target: EntityId, entry: Message) {
        let p = &protocol::current().effect;
        let Some(head) = entry.message(p.head) else {
            return;
        };
        let Some(number) = head.int(p.number) else {
            return;
        };
        let on = head.int(p.caster).unwrap_or(target);
        // Anastasya's come from something that the game never announced, and name her.
        let (owner, healer) = match self.healer(target) {
            Some(healer) => (target, healer),
            None => match self.healer(on) {
                Some(healer) => (on, healer),
                None => return,
            },
        };
        let effect = self.abilities.get(&(target, number));
        let effect = effect.or_else(|| self.abilities.get(&(owner, number)));
        if let Some(effect) = effect.copied()
            && buffs::heal_name(effect).is_some()
        {
            self.acted.retain(|a| at - a.at <= BEFORE_MS);
            self.acted.push(Acted {
                at,
                healer,
                on,
                effect,
            });
        }
    }

    fn healer(&self, id: EntityId) -> Option<EntityId> {
        self.source(id)
            .entity()
            .or_else(|| self.origin(id, 0).0.entity())
    }

    /// Nothing when several effects fit.
    pub(super) fn heals_with(
        &self,
        at: i64,
        source: Source,
        target: EntityId,
        message: Message,
    ) -> Option<u64> {
        let p = &protocol::current().heal;
        let healer = source.entity()?;
        let tag = message.fields().find_map(|(field, value)| match value {
            Value::Bytes(tag) if field == p.tag && !tag.is_empty() => Some(tag),
            _ => None,
        });
        let tag = tag.map(|tag| std::str::from_utf8(tag).unwrap_or_default());
        if let Some(effect) = tag.and_then(buffs::heal_tagged) {
            return Some(effect);
        }
        let fits = |a: &&Acted| {
            (0..=BEFORE_MS).contains(&(at - a.at))
                && a.healer == healer
                && (a.on == target || a.on == healer)
                && tag.is_none_or(|tag| buffs::heals_as(a.effect, tag))
        };
        let mut found = self.acted.iter().filter(fits).map(|a| a.effect);
        let effect = found.next()?;
        found.all(|other| other == effect).then_some(effect)
    }
}
