//! The buffs on the character played, now, for the overlay.

use super::{Combat, Engaged, EntityId, Source};
use crate::combat::buffs::{self, Buff, Only, Origin};

/// Zones take their buffs off and put them back every second or so: one that has just ended
/// stays this long, or it would blink.
pub(super) const LINGER_MS: i64 = 300;

/// One there for longer than this without a ring is likely to stay for good.
const LASTING_MS: i64 = 30_000;

/// What one talent, weapon or set gives to the character played.
#[derive(Clone, Debug, PartialEq)]
pub struct Active {
    pub buff: Buff,
    /// What is left of it. `None` when the game's data does not tell how long it lasts.
    pub left: Option<Left>,
    pub stats: buffs::Stats,
    /// It only lowers stats.
    pub lowers: bool,
    endless: bool,
    /// When the last of its effects was given, or should have ended.
    since: i64,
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
        // Some are taken off as soon as they are given: they were never there.
        let lingers = |b: &&Buff| {
            let recent = |end| end > b.at && now - end < LINGER_MS;
            b.end.is_none_or(recent)
        };
        let all = self.buffs.iter().chain(&self.ended).filter(lingers);
        let mut groups: Vec<Vec<&Buff>> = Vec::new();
        // Stellar-Conduct's field gives its own again every 4 s. What only some hits get is
        // shown if it ends.
        let shown = |b: &&Buff| {
            b.target == holder
                && b.on_field() != Some(false)
                && b.bonus.is_none_or(|bonus| {
                    let some = bonus.only.is_some_and(|only| only != Only::Boosted);
                    bonus.level.is_none() && (!some || b.lasts.is_some())
                })
        };
        for buff in all.filter(shown) {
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

    fn together(&self, group: &[&Buff], now: i64) -> Active {
        let (fight, over) = (self.fights.back(), self.over());
        let now = self.stopped.map_or(now, |since| now.min(since));
        // The part that lasts the longest.
        let mut best: (&Buff, Option<Left>) = (group[0], None);
        for buff in group {
            let given =
                |b: &Buff| (b.at, b.target, b.number) == (buff.at, buff.target, buff.number);
            // One given since then has nothing to do with it.
            let fight = fight.filter(|fight| !over || fight.buffs.iter().any(given));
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
        let since = group.iter().map(|b| b.lasts.map_or(b.at, |l| l.until));
        // One that was put back with another amount is not counted twice.
        let last = group.iter().map(|b| b.at).max().unwrap_or(now);
        let all_ended = group.iter().all(|b| b.end.is_some());
        let live = |b: &Buff| b.end.is_none() || all_ended && b.is_active(last);
        // The game can add a part for a moment only.
        let settled = |b: &Buff| b.end.unwrap_or(now) - b.at >= LINGER_MS;
        let any_settled = group.iter().any(|b| live(b) && settled(b));
        let parts = group
            .iter()
            .filter(|b| live(b) && (!any_settled || settled(b)));
        let stats = buffs::sum(parts.flat_map(|b| &b.stats));
        let lowers = stats.iter().all(|(_, v)| v.is_some_and(|v| v < 0.));
        Active {
            since: since.max().unwrap_or(buff.at),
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
    /// Nothing worth watching outside a fight: a passive that never stops, or one whose end was
    /// missed.
    pub fn is_lasting(&self, now: i64) -> bool {
        self.left.is_none() && now - self.since > LASTING_MS
    }

    fn is_constant(&self, holder: EntityId) -> bool {
        let shared = matches!(
            self.buff.origin(),
            Some(Origin::Resonance | Origin::Moonsign | Origin::LeyLine | Origin::Benediction(_))
        );
        self.endless && (shared || self.buff.source.entity() == Some(holder))
    }
}
