//! The buffs on the character played, now, for the overlay.

use super::{Combat, Engaged, EntityId, Source};
use crate::buffs::{self, Buff, Lasts, Origin};
use crate::protocol;
use crate::tree::Message;

/// Zones take their buffs off and put them back every second or so: one that has just ended
/// stays this long, or it would blink.
pub(super) const LINGER_MS: i64 = 300;
/// A list of enemies sent just before the game stopped can still come this long after.
const LATE_MS: i64 = 500;

/// What one talent, weapon or set gives to the character played.
#[derive(Clone, Debug, PartialEq)]
pub struct Active {
    /// One of its effects, for its source and its image.
    pub buff: Buff,
    /// What is left of it. `None` when the game's data does not tell how long it lasts.
    pub left: Option<Left>,
    /// What it changes now, all its effects together.
    pub stats: buffs::Stats,
    /// It only lowers stats.
    pub lowers: bool,
    /// Nothing tells its end, even at its start.
    endless: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    /// From 1 to 0, of its time or of its hits: whichever ends first.
    pub share: f32,
    /// `None` when only its hits are limited.
    pub ms: Option<i64>,
}

impl Combat {
    /// What gives something to the character played, those with a known end first. Only the game
    /// takes one off: what is left of it changes nothing to that. Left out: what
    /// they give themselves without a known end, most of which never stops, and what comes from
    /// the elements of the team.
    pub fn active_buffs(&self, now: i64) -> Vec<Active> {
        let Some(&(_, holder)) = self.played.back() else {
            return Vec::new();
        };
        let lingers = |b: &&Buff| b.end.is_none_or(|end| now - end < LINGER_MS);
        let all = self.buffs.iter().chain(&self.ended).filter(lingers);
        let mut groups: Vec<Vec<&Buff>> = Vec::new();
        for buff in all.filter(|b| b.target == holder && b.on_field() != Some(false)) {
            match groups.iter_mut().find(|g| g[0].comes_with(buff)) {
                Some(group) => group.push(buff),
                None => groups.push(vec![buff]),
            }
        }
        // Never by time: nothing changes places while it is looked at.
        let giver = |source: Source| {
            let entity = source.entity();
            let place = entity.and_then(|entity| self.team.iter().position(|e| *e == entity));
            place.unwrap_or(usize::MAX)
        };
        groups.sort_by_key(|group| {
            let endless = group.iter().all(|b| b.lasts.is_none());
            let first = group.iter().map(|b| (b.effect, b.step)).min();
            (endless, giver(group[0].source), first)
        });
        let active = groups.iter().map(|group| self.together(group, now));
        active.filter(|a| !a.is_constant(holder)).collect()
    }

    /// Whether enemies are fighting the player, before the first hit too.
    pub fn is_engaged(&self) -> bool {
        matches!(self.engaged, Engaged::Yes { .. })
    }

    /// The game stops while a menu or the pause is open, and its buffs with it.
    pub(super) fn menu(&mut self, at: i64, message: &[u8]) {
        let open = Message::new(message).and_then(|m| m.int(protocol::current().menu.open));
        if open == Some(1) {
            self.stopped = self.stopped.or(Some(at));
        } else {
            self.play_on(at);
        }
    }

    /// Enemies are still fighting: with other players, a menu stops nothing.
    pub(super) fn never_stopped(&mut self, at: i64) {
        self.stopped = self.stopped.filter(|since| at - since <= LATE_MS);
    }

    /// The buffs last longer, by the time spent in the menu.
    pub(super) fn play_on(&mut self, at: i64) {
        let Some(since) = self.stopped.take() else {
            return;
        };
        let missed = |from: i64| (at - from.max(since)).max(0);
        let buffs = self.buffs.iter_mut().map(|b| &mut b.lasts);
        let givers = self.givers.iter_mut().map(|g| &mut g.lasts);
        for Lasts { from, until } in buffs.chain(givers).flatten() {
            let missed = missed(*from);
            *from += missed;
            *until += missed;
        }
        for started in self.started.values_mut() {
            *started += missed(*started);
        }
    }

    fn together(&self, group: &[&Buff], now: i64) -> Active {
        let fight = self.fights.back().filter(|_| !self.over());
        let now = self.stopped.map_or(now, |since| now.min(since));
        // The part that lasts the longest.
        let mut best: (&Buff, Option<Left>) = (group[0], None);
        for buff in group {
            let hits = fight.and_then(|fight| fight.hits_left(buff));
            let time = buff.time_left(now);
            let shares = [time.map(|(share, _)| share), hits];
            let left = shares.into_iter().flatten().reduce(f32::min);
            let left = left.map(|share| Left {
                share,
                ms: time.map(|(_, ms)| ms),
            });
            let ms = |left: Option<Left>| left.map(|left| left.ms.unwrap_or_default());
            if ms(left) > ms(best.1) {
                best = (buff, left);
            }
        }
        let (buff, left) = best;
        // One that was put back with another amount is not counted twice.
        let all_ended = group.iter().all(|b| b.end.is_some());
        let live = group.iter().filter(|b| all_ended || b.end.is_none());
        let stats = buffs::sum(live.flat_map(|b| &b.stats));
        let lowers = stats.iter().all(|(_, v)| v.is_some_and(|v| v < 0.));
        Active {
            buff: buff.clone(),
            left,
            stats,
            lowers,
            endless: group
                .iter()
                .all(|b| b.lasts.is_none() && b.stacks().is_none()),
        }
    }
}

impl Active {
    fn is_constant(&self, holder: EntityId) -> bool {
        let shared = matches!(
            self.buff.origin(),
            Some(Origin::Resonance | Origin::Moonsign)
        );
        self.endless && (shared || self.buff.source.entity() == Some(holder))
    }
}
