//! How well the rotation is followed.

use super::LATE_MS;
use super::rotation::{Rotation, Step, steps};
use crate::combat::Fight;
use crate::export::gcsim;

/// Aligning what was played with the rotation: the cheapest reading wins. A
/// melee attack that hits nothing is not seen, so a missing one costs less.
const OTHER_STRING: u32 = 1;

const UNSEEN_ATTACK: u32 = 2;

const SKIPPED: u32 = 4;

const EXTRA: u32 = 4;

/// A step of the rotation that is behind the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub expected: Step,
    pub played: Option<Step>,
    pub verdict: Verdict,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Good,
    /// By how many milliseconds, since the step before.
    Late(i64),
    /// A string of attacks stopped too early.
    Short,
    Skipped,
    /// An attack that may have hit nothing.
    Unseen,
}

/// Where the player is in a rotation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub past: Vec<Past>,
    /// What was played on top of the rotation.
    pub extra: Vec<Step>,
    /// The step to play now, then the following ones.
    pub next: Vec<Step>,
    /// The step to play now is a string of attacks already started.
    pub ongoing: bool,
    pub wait: Option<Wait>,
}

/// The time between the last step played and the next one, as planned. In Unix
/// milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait {
    pub from: i64,
    pub until: i64,
}

impl Progress {
    /// `now`: Unix milliseconds during the fight, `None` once it is over.
    pub fn new(rotation: &Rotation, fight: Option<&Fight>, now: Option<i64>) -> Self {
        let actions = match (fight, now) {
            (None, _) => Vec::new(),
            (Some(fight), None) => gcsim::rotation(fight),
            (Some(fight), Some(now)) => gcsim::rotation_so_far(fight, now),
        };
        let mut progress = Self::follow(rotation, &steps(&actions), now.is_some());
        // `follow` counts from the first action.
        let start = fight
            .zip(now)
            .and_then(|(f, now)| gcsim::rotation_start(f, now));
        progress.wait = progress.wait.zip(start).map(|(wait, start)| Wait {
            from: start + wait.from,
            until: start + wait.until,
        });
        progress
    }

    pub(super) fn follow(rotation: &Rotation, played: &[Step], live: bool) -> Self {
        let written = rotation.steps().len();
        let mut expected = rotation.unrolled(2 * (played.len() + written));
        let matched = align(&expected, played);

        let reached = matched.iter().flatten().max().map_or(0, |last| last + 1);
        // The last string is still going on.
        let ongoing = live
            && reached > 0
            && matched.last() == Some(&Some(reached - 1))
            && played[played.len() - 1].falls_short_of(&expected[reached - 1]);
        let done = reached - usize::from(ongoing);

        let next = expected.split_off(done);
        let mut past: Vec<Past> = Vec::new();
        let mut before: Option<(i64, i64)> = None;
        for (i, expected) in expected.into_iter().enumerate() {
            let index = matched.iter().position(|m| *m == Some(i));
            let played = index.map(|p| played[p].clone());
            let verdict = match &played {
                None if expected.is_attack() => Verdict::Unseen,
                None => Verdict::Skipped,
                Some(played) => {
                    let late = before.map_or(0, |(planned, real)| {
                        (played.at - real) - (expected.at - planned)
                    });
                    before = Some((expected.at, played.at));
                    if late > LATE_MS {
                        Verdict::Late(late)
                    } else if played.falls_short_of(&expected) {
                        Verdict::Short
                    } else {
                        Verdict::Good
                    }
                }
            };
            past.push(Past {
                expected,
                played,
                verdict,
            });
        }
        let wait = before
            .zip(next.first())
            .map(|((planned, real), next)| Wait {
                from: real,
                until: real + next.at - planned,
            });
        let extra = played.iter().zip(&matched).filter(|(_, m)| m.is_none());
        Self {
            past,
            extra: extra.map(|(step, _)| step.clone()).collect(),
            next,
            ongoing,
            wait,
        }
    }

    /// Steps played, whatever their timing, out of those whose absence shows.
    pub fn score(&self) -> (usize, usize) {
        let played = self.past.iter().filter(|p| p.played.is_some()).count();
        let unseen = |p: &&Past| p.verdict == Verdict::Unseen;
        (
            played,
            self.past.len() - self.past.iter().filter(unseen).count(),
        )
    }
}

/// For each step played, the one it stands for in the rotation.
fn align(expected: &[Step], played: &[Step]) -> Vec<Option<usize>> {
    let width = expected.len() + 1;
    let skip = |e: usize| match expected[e].is_attack() {
        true => UNSEEN_ATTACK,
        false => SKIPPED,
    };
    let pair = |p: usize, e: usize| {
        let same = played[p].matches(&expected[e]);
        same.then(|| u32::from(played[p].falls_short_of(&expected[e])) * OTHER_STRING)
    };
    // cost[p * width + e]: cheapest reading of `p` steps played as the first `e`.
    let mut cost = vec![0; width * (played.len() + 1)];
    for e in 1..width {
        cost[e] = cost[e - 1] + skip(e - 1);
    }
    for p in 1..=played.len() {
        cost[p * width] = cost[(p - 1) * width] + EXTRA;
        for e in 1..width {
            let mut best = cost[(p - 1) * width + e] + EXTRA;
            best = best.min(cost[p * width + e - 1] + skip(e - 1));
            if let Some(price) = pair(p - 1, e - 1) {
                best = best.min(cost[(p - 1) * width + e - 1] + price);
            }
            cost[p * width + e] = best;
        }
    }

    // What follows the last step played is not missing, only still to come. When
    // in doubt, the player has moved on.
    let last = &cost[played.len() * width..];
    let mut e = (0..width).rev().min_by_key(|e| last[*e]).unwrap_or(0);
    let mut p = played.len();
    let mut matched = vec![None; p];
    while p > 0 {
        let here = cost[p * width + e];
        let paired = e > 0
            && pair(p - 1, e - 1)
                .is_some_and(|price| here == cost[(p - 1) * width + e - 1] + price);
        if paired {
            matched[p - 1] = Some(e - 1);
            (p, e) = (p - 1, e - 1);
        } else if e > 0 && here == cost[p * width + e - 1] + skip(e - 1) {
            e -= 1;
        } else {
            p -= 1;
        }
    }
    matched
}
