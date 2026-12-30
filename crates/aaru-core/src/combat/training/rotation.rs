//! The rotations of the catalogue.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Deserializer};

use super::all;
use crate::account::roster::Roster;
use crate::combat::Move;
use crate::export::gcsim;
use crate::export::gcsim::Action;

const TRAVELERS: [u64; 2] = [10000005, 10000007];

/// Whether this build has the Training page. Without it, the catalogue is empty and
/// nothing in the application leads to a training.
pub const AVAILABLE: bool = cfg!(feature = "training");

/// Not in the repository: `tools/build_rotations.py` makes it.
#[cfg(feature = "training")]
const CATALOGUE: &str = include_str!("../../../../../data/rotations.json");

#[cfg(not(feature = "training"))]
const CATALOGUE: &str = "[]";

pub(super) static ROTATIONS: LazyLock<Vec<Rotation>> =
    LazyLock::new(|| serde_json::from_str(CATALOGUE).expect("data/rotations.json"));

/// One button, or one string of attacks with what ends it: "E", "Q", "N3C".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub avatar: u64,
    pub word: String,
    /// Since the start of the rotation, in milliseconds.
    pub at: i64,
}

impl Step {
    fn button(&self) -> Button {
        match self.word.chars().last() {
            Some('E') => Button::Skill,
            Some('Q') => Button::Burst,
            _ => Button::Attack,
        }
    }

    pub fn is_attack(&self) -> bool {
        self.button() == Button::Attack
    }

    pub(super) fn matches(&self, other: &Self) -> bool {
        person(self.avatar) == person(other.avatar) && self.button() == other.button()
    }

    /// Hits of the string: 3 for "N3C".
    pub(super) fn hits(&self) -> u32 {
        let digits = self.word.strip_prefix('N').unwrap_or_default();
        let end = digits.find(|c: char| !c.is_ascii_digit());
        digits[..end.unwrap_or(digits.len())].parse().unwrap_or(0)
    }

    fn ends_with_heavy(&self) -> bool {
        self.is_attack() && self.word.contains(['C', 'P'])
    }

    /// Whether this string stopped before the one expected. Dashes and jumps are
    /// a matter of taste.
    pub(super) fn falls_short_of(&self, expected: &Self) -> bool {
        self.is_attack()
            && (self.hits() < expected.hits()
                || (expected.ends_with_heavy() && !self.ends_with_heavy()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Button {
    Attack,
    Skill,
    Burst,
}

/// Both Travelers are the same character to a rotation.
pub fn person(avatar: u64) -> u64 {
    match TRAVELERS.contains(&avatar) {
        true => TRAVELERS[0],
        false => avatar,
    }
}

/// A rotation of the catalogue, see `tools/build_rotations.py`.
#[derive(Debug, Deserialize)]
pub struct Rotation {
    pub id: String,
    /// Empty if unknown.
    #[serde(rename = "by")]
    pub author: String,
    pub note: String,
    pub team: Vec<u64>,
    #[serde(rename = "cons")]
    pub constellations: Vec<usize>,
    /// Simulated with the author's gear.
    pub dps: f64,
    /// Step where the rotation starts over, and how long a loop lasts.
    #[serde(default, rename = "loop", deserialize_with = "in_milliseconds")]
    pub(super) repeat: Option<(usize, i64)>,
    pub(super) steps: String,
}

/// The file counts in tenths of a second.
fn in_milliseconds<'de, D: Deserializer<'de>>(d: D) -> Result<Option<(usize, i64)>, D::Error> {
    let (start, tenths) = <(usize, i64)>::deserialize(d)?;
    Ok(Some((start, tenths * 100)))
}

pub fn by_id(id: &str) -> Option<&'static Rotation> {
    all().iter().find(|r| r.id == id)
}

impl Rotation {
    /// Opening and first loop, or everything if it never repeats.
    pub fn steps(&self) -> Vec<Step> {
        let steps = self.steps.split(' ').filter_map(|step| {
            let mut parts = step.split(':');
            let slot: usize = parts.next()?.parse().ok()?;
            Some(Step {
                avatar: *self.team.get(slot)?,
                word: parts.next()?.into(),
                at: parts.next()?.parse::<i64>().ok()? * 100,
            })
        });
        steps.collect()
    }

    /// Length of a loop, in milliseconds.
    pub fn loop_time(&self) -> Option<i64> {
        self.repeat.map(|(_, lasts)| lasts)
    }

    /// The first `count` steps, starting over as often as needed.
    pub(super) fn unrolled(&self, count: usize) -> Vec<Step> {
        let mut steps = self.steps();
        let written = steps.len();
        if let Some((start, lasts)) = self.repeat
            && start < written
        {
            while steps.len() < count {
                let mut next = steps[steps.len() - (written - start)].clone();
                next.at += lasts;
                steps.push(next);
            }
        }
        steps.truncate(count);
        steps
    }

    pub fn has(&self, avatar: u64) -> bool {
        self.team.iter().any(|a| person(*a) == person(avatar))
    }

    pub fn is_for(&self, team: &[u64]) -> bool {
        team.len() == self.team.len() && team.iter().all(|a| self.has(*a))
    }
}

/// Rotations that can be played with the characters owned, best suited first:
/// the current team's, then those that need no missing constellation. All of
/// them as long as the characters are unknown.
pub fn playable(team: &[u64], roster: &Roster) -> Vec<&'static Rotation> {
    let mut owned: HashMap<u64, usize> = HashMap::new();
    for character in &roster.characters {
        let constellations = owned.entry(person(character.avatar)).or_default();
        *constellations = character.constellations.max(*constellations);
    }
    let mut found: Vec<_> = all()
        .iter()
        .filter_map(|rotation| {
            let mut missing = 0;
            for (avatar, needed) in rotation.team.iter().zip(&rotation.constellations) {
                match owned.get(&person(*avatar)) {
                    Some(have) => missing += needed.saturating_sub(*have),
                    None if owned.is_empty() => {}
                    None => return None,
                }
            }
            Some((rotation, !rotation.is_for(team), missing))
        })
        .collect();
    found.sort_by(|a, b| {
        (a.1, a.2)
            .cmp(&(b.1, b.2))
            .then(b.0.dps.total_cmp(&a.0.dps))
    });
    found.into_iter().map(|(rotation, ..)| rotation).collect()
}

/// What was played, in the words of the catalogue. Same rules as `steps` in
/// `tools/build_rotations.py`.
pub(super) fn steps(actions: &[Action]) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    for action in actions {
        let last = steps.last_mut().filter(|s| s.avatar == action.avatar);
        let word = gcsim::word(action, false);
        if let Some(last) = last {
            let heavy = last.ends_with_heavy();
            match action.kind {
                // Some skills are pressed several times in a row.
                Move::Skill if last.button() == Button::Skill => continue,
                Move::Dash | Move::Jump if last.is_attack() => {
                    last.word.push_str(&word);
                    continue;
                }
                Move::Charged | Move::Plunge if last.is_attack() && !heavy => {
                    last.word.push_str(&word);
                    continue;
                }
                _ => {}
            }
        }
        steps.push(Step {
            avatar: action.avatar,
            word,
            at: action.at,
        });
    }
    // Dashing around is not a step.
    steps.retain(|s| !s.word.chars().all(|c| matches!(c, 'D' | 'J')));
    steps
}
