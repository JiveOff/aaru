//! Damage added up, over a time and some characters.

use super::hit::{Hit, Source};
use super::motion::Timer;
use super::sum;
use crate::combat::origins::Origin;
use crate::combat::pauses::paused;
use crate::combat::reactions::Reaction;

#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub source: Source,
    pub damage: f64,
    pub hits: usize,
    pub crits: usize,
    pub best: f32,
    pub origins: Vec<(Origin, f64)>,
    /// What their own damage did, taken out of `origins`: only from `Fight::shares_of`.
    pub reactions: Vec<(Reaction, f64)>,
}

impl Share {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            damage: 0.0,
            hits: 0,
            crits: 0,
            best: 0.0,
            origins: Vec::new(),
            reactions: Vec::new(),
        }
    }
}

/// What the team dealt in a fight, see `Fight::tally`.
#[derive(Clone, Copy)]
pub struct Tally<'a> {
    pub(super) hits: &'a [Hit],
    /// Empty when what shields took does not count.
    pub(super) absorbed: &'a [Hit],
    pub(super) timer: Option<Timer>,
    pub(super) pauses: &'a [(i64, i64)],
    /// `Fight::started`: the pauses before it still count.
    pub(super) first: Option<i64>,
}

impl<'a> Tally<'a> {
    /// In no particular order.
    pub fn hits(self) -> impl Iterator<Item = &'a Hit> {
        self.hits.iter().chain(self.absorbed)
    }

    pub fn total(self) -> f64 {
        sum(self.hits) + sum(self.absorbed)
    }

    pub(in crate::combat) fn first_at(self) -> Option<i64> {
        let first = |hits: &[Hit]| hits.first().map(|h| h.at);
        let firsts = [first(self.hits), first(self.absorbed)];
        firsts.into_iter().flatten().min()
    }

    /// Counted on the game's timer rather than from the first to the last hit.
    pub fn timed(self) -> bool {
        self.timer.is_some()
    }

    pub fn start(self) -> Option<i64> {
        self.timer.map(|t| t.start).or_else(|| self.first_at())
    }

    pub(super) fn last_at(self) -> Option<i64> {
        let last = |hits: &[Hit]| hits.last().map(|h| h.at);
        last(self.hits).max(last(self.absorbed))
    }

    /// From the first to the last hit dealt without the pauses, or on the game's timer; at
    /// least one second.
    pub fn seconds(self) -> f64 {
        let stop = self.timer.and_then(|t| t.stop);
        let elapsed = match (stop, self.start(), self.last_at()) {
            (Some(stop), ..) => stop.elapsed,
            (None, Some(start), Some(last)) => {
                let now = self.timer.and_then(|t| t.now);
                let end = now.map_or(last, |now| now.max(last));
                let from = self.first.unwrap_or(end).max(start);
                end - start - paused(self.pauses, from, end)
            }
            _ => return 0.0,
        };
        (elapsed as f64 / 1000.0).max(1.0)
    }

    pub fn dps(self) -> f64 {
        if self.first_at().is_none() {
            return 0.0;
        }
        self.total() / self.seconds()
    }

    pub fn best(self) -> Option<&'a Hit> {
        self.hits().max_by(|a, b| a.damage.total_cmp(&b.damage))
    }

    /// Damage grouped into slices of `step` milliseconds.
    pub fn timeline(self, step: i64) -> Vec<f64> {
        let start = self.start().unwrap_or_default();
        self.timeline_where(start, step, |_| true)
    }

    /// The same slices, from a given time and with only the damage of some sources.
    pub fn timeline_where(self, start: i64, step: i64, keep: impl Fn(Source) -> bool) -> Vec<f64> {
        let mut slices = Vec::new();
        for hit in self.hits() {
            let slice = ((hit.at - start).max(0) / step.max(1)) as usize;
            if slices.len() <= slice {
                slices.resize(slice + 1, 0.0);
            }
            if keep(hit.source) {
                slices[slice] += f64::from(hit.damage);
            }
        }
        slices
    }

    pub fn shares(self) -> Vec<Share> {
        shares(self.hits())
    }

    /// DPS over the last `window` milliseconds before `now`.
    pub fn recent_dps(self, now: i64, window: i64) -> f64 {
        let recent = |hits: &[Hit]| -> f64 {
            let recent = hits.iter().rev().take_while(|h| now - h.at <= window);
            recent.map(|h| f64::from(h.damage)).sum()
        };
        let damage = recent(self.hits) + recent(self.absorbed);
        // At the very start, the window is not full yet.
        let elapsed = self.start().map_or(window, |at| now - at);
        damage * 1000.0 / elapsed.clamp(1000, window) as f64
    }
}

pub(super) fn shares<'a>(hits: impl Iterator<Item = &'a Hit>) -> Vec<Share> {
    let mut shares: Vec<Share> = Vec::new();
    for hit in hits {
        let index = shares.iter().position(|s| s.source == hit.source);
        let index = index.unwrap_or_else(|| {
            shares.push(Share::new(hit.source));
            shares.len() - 1
        });
        let share = &mut shares[index];
        share.damage += f64::from(hit.damage);
        share.hits += 1;
        share.crits += usize::from(hit.crit);
        share.best = share.best.max(hit.damage);
        match share.origins.iter_mut().find(|(o, _)| *o == hit.origin) {
            Some((_, damage)) => *damage += f64::from(hit.damage),
            None => share.origins.push((hit.origin, f64::from(hit.damage))),
        }
    }
    for share in &mut shares {
        share.origins.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    shares.sort_by(|a, b| b.damage.total_cmp(&a.damage));
    shares
}
