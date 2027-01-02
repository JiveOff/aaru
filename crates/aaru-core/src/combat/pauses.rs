//! The menus and the pause stop the game, unless there are other players.

use std::borrow::Cow;

use super::{Combat, End, Engaged, Fight, LISTED_MS};
use crate::combat::buffs::Lasts;
use crate::protocol;
use crate::protocol::tree::Message;

/// What was sent just before the game stopped can still come this long after.
const LATE_MS: i64 = 500;
/// Enemies are listed about every second: two lists in a row are missing. Without that,
/// nothing proves that the game stopped.
const PROVEN_MS: i64 = 2_000;

impl Combat {
    pub(super) fn menu(&mut self, at: i64, message: &[u8]) {
        let open = Message::new(message).and_then(|m| m.int(protocol::current().menu.open));
        if open == Some(1) {
            self.stopped = self.stopped.or(Some(at));
            return;
        }
        let since = self.stopped;
        self.play_on(at);
        let listed = |since| matches!(self.engaged, Engaged::Yes { at } if since - at <= LISTED_MS);
        if let Some(since) = since
            && at - since >= PROVEN_MS
            && listed(since)
            && self.end != End::Final
            && let Some(fight) = self.fights.back_mut()
        {
            fight.pauses.push((since, at));
        }
    }

    /// Something is still happening: other players are there, or the end of the pause was
    /// missed.
    pub(super) fn never_stopped(&mut self, at: i64) {
        self.stopped = self.stopped.filter(|since| at - since <= LATE_MS);
    }

    pub(super) fn play_on(&mut self, at: i64) {
        let Some(since) = self.stopped.take() else {
            return;
        };
        let missed = |from: i64| (at - from.max(since)).max(0);
        let buffs = self.buffs.iter_mut().map(|b| &mut b.lasts);
        let givers = self.givers.iter_mut().map(|g| &mut g.lasts);
        let timers = self.started.values_mut().map(|s| &mut s.timer);
        for Lasts { from, until, .. } in buffs.chain(givers).chain(timers).flatten() {
            let missed = missed(*from);
            *from += missed;
            *until += missed;
        }
        for level in self.auras.values_mut().filter_map(|(_, l)| l.as_mut()) {
            level.at += missed(level.at);
        }
        for started in self.started.values_mut() {
            started.at += missed(started.at);
        }
    }
}

pub(super) fn paused(pauses: &[(i64, i64)], from: i64, to: i64) -> i64 {
    let during = |(start, end): &(i64, i64)| (*end.min(&to) - *start.max(&from)).max(0);
    pauses.iter().map(during).sum()
}

impl Fight {
    /// The same fight without the time spent paused, for what shows or exports its times.
    /// The first hit does not move.
    pub fn played(&self) -> Cow<'_, Self> {
        let Some(first) = self.started().filter(|_| !self.pauses.is_empty()) else {
            return Cow::Borrowed(self);
        };
        let mut fight = self.clone();
        let pauses = std::mem::take(&mut fight.pauses);
        let sooner = |at: &mut i64| *at -= paused(&pauses, first, *at);
        let hits = [
            &mut fight.hits,
            &mut fight.taken,
            &mut fight.self_inflicted,
            &mut fight.absorbed,
            &mut fight.blocked,
        ];
        hits.into_iter().flatten().for_each(|h| sooner(&mut h.at));
        fight.casts.iter_mut().for_each(|c| sooner(&mut c.at));
        fight.distances.iter_mut().for_each(|d| sooner(&mut d.at));
        fight.positions.iter_mut().for_each(|p| sooner(&mut p.at));
        fight.motions.iter_mut().for_each(|m| sooner(&mut m.at));
        fight.reactions.iter_mut().for_each(|r| sooner(&mut r.at));
        fight
            .applications
            .iter_mut()
            .for_each(|a| sooner(&mut a.at));
        fight.auras.iter_mut().for_each(|a| sooner(&mut a.at));
        fight.field.iter_mut().for_each(|(at, _)| sooner(at));
        let vitals = fight.vitals.iter_mut().chain(&mut fight.bonds);
        vitals.for_each(|v| sooner(&mut v.at));
        let told = fight.fps.iter_mut().chain(&mut fight.pings);
        told.for_each(|(at, _)| sooner(at));
        fight.heals.iter_mut().for_each(|h| sooner(&mut h.at));
        for particle in &mut fight.particles {
            sooner(&mut particle.at);
            particle.taken.iter_mut().for_each(sooner);
        }
        for shield in &mut fight.shields {
            sooner(&mut shield.at);
            shield.end.iter_mut().for_each(sooner);
        }
        for buff in &mut fight.buffs {
            sooner(&mut buff.at);
            buff.end.iter_mut().for_each(sooner);
            let stacks = buff.bonus.iter_mut().filter_map(|b| b.stacks.as_mut());
            stacks.for_each(|s| sooner(&mut s.since));
        }
        if let Some(timer) = &mut fight.timer {
            timer.now.iter_mut().for_each(sooner);
            timer.stop.iter_mut().for_each(|s| sooner(&mut s.last_hit));
        }
        Cow::Owned(fight)
    }
}
