//! Practising a rotation: which button comes next, and what went wrong.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Deserializer};

use crate::account::roster::Roster;
use crate::combat::{Combat, Fight, Move};
use crate::export::gcsim::{self, Action};

/// Later than this, in milliseconds, is worth a remark.
pub const LATE_MS: i64 = 1000;
const TRAVELERS: [u64; 2] = [10000005, 10000007];

/// Aligning what was played with the rotation: the cheapest reading wins. A
/// melee attack that hits nothing is not seen, so a missing one costs less.
const OTHER_STRING: u32 = 1;
const UNSEEN_ATTACK: u32 = 2;
const SKIPPED: u32 = 4;
const EXTRA: u32 = 4;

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

    fn matches(&self, other: &Self) -> bool {
        person(self.avatar) == person(other.avatar) && self.button() == other.button()
    }

    /// Hits of the string: 3 for "N3C".
    fn hits(&self) -> u32 {
        let digits = self.word.strip_prefix('N').unwrap_or_default();
        let end = digits.find(|c: char| !c.is_ascii_digit());
        digits[..end.unwrap_or(digits.len())].parse().unwrap_or(0)
    }

    fn ends_with_heavy(&self) -> bool {
        self.is_attack() && self.word.contains(['C', 'P'])
    }

    /// Whether this string stopped before the one expected. Dashes and jumps are
    /// a matter of taste.
    fn falls_short_of(&self, expected: &Self) -> bool {
        self.is_attack()
            && (self.hits() < expected.hits()
                || (expected.ends_with_heavy() && !self.ends_with_heavy()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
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
    repeat: Option<(usize, i64)>,
    steps: String,
}

/// The file counts in tenths of a second.
fn in_milliseconds<'de, D: Deserializer<'de>>(d: D) -> Result<Option<(usize, i64)>, D::Error> {
    let (start, tenths) = <(usize, i64)>::deserialize(d)?;
    Ok(Some((start, tenths * 100)))
}

/// Whether this build has the Training page. Without it, the catalogue is empty and
/// nothing in the application leads to a training.
pub const AVAILABLE: bool = cfg!(feature = "training");

/// Not in the repository: `tools/build_rotations.py` makes it.
#[cfg(feature = "training")]
const CATALOGUE: &str = include_str!("../../../../data/rotations.json");
#[cfg(not(feature = "training"))]
const CATALOGUE: &str = "[]";

static ROTATIONS: LazyLock<Vec<Rotation>> =
    LazyLock::new(|| serde_json::from_str(CATALOGUE).expect("data/rotations.json"));

pub fn all() -> &'static [Rotation] {
    &ROTATIONS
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
    fn unrolled(&self, count: usize) -> Vec<Step> {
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
fn steps(actions: &[Action]) -> Vec<Step> {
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

/// A training started by the player: nothing done outside it counts.
#[derive(Clone, Copy, Debug)]
pub struct Session {
    pub rotation: &'static Rotation,
    /// Unix milliseconds. No end while it lasts.
    pub start: i64,
    pub end: Option<i64>,
}

impl Session {
    pub fn new(rotation: &'static Rotation, now: i64) -> Self {
        Self {
            rotation,
            start: now,
            end: None,
        }
    }

    fn covers(&self, at: i64) -> bool {
        at >= self.start && self.end.is_none_or(|end| at <= end)
    }

    /// The part of a fight that belongs to it.
    fn part<'a>(&self, fight: Cow<'a, Fight>) -> Option<Cow<'a, Fight>> {
        let casts = &fight.casts;
        if casts.iter().all(|c| self.covers(c.at)) && fight.hits.iter().all(|h| self.covers(h.at)) {
            return (!casts.is_empty()).then_some(fight);
        }
        if !casts.iter().any(|c| self.covers(c.at)) {
            return None;
        }
        let mut fight = fight.into_owned();
        fight.casts.retain(|c| self.covers(c.at));
        fight.hits.retain(|h| self.covers(h.at));
        Some(Cow::Owned(fight))
    }

    /// What the player is doing now. Nothing once it is stopped.
    pub fn attempt<'a>(&self, combat: &'a Combat, now: i64) -> Option<Cow<'a, Fight>> {
        let attempt = combat.attempt(now).filter(|_| self.end.is_none());
        attempt.and_then(|fight| self.part(fight))
    }

    /// The last fight that is over, with the rotation's team.
    pub fn last<'a>(&self, combat: &'a Combat) -> Option<Cow<'a, Fight>> {
        let ours = combat.finished().filter(|f| self.rotation.is_for(&f.team));
        ours.map(Cow::Borrowed)
            .filter_map(|fight| self.part(fight))
            .find(|f| !f.hits.is_empty())
    }
}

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

    fn follow(rotation: &Rotation, played: &[Step], live: bool) -> Self {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Cast;

    const RAIDEN: u64 = 10000052;
    const XINGQIU: u64 = 10000025;
    const BENNETT: u64 = 10000032;

    /// Opens on Raiden's skill, then loops over the rest every 10 s.
    fn rotation() -> Rotation {
        serde_json::from_str(
            r#"{"id":"a","by":"","note":"","team":[10000052,10000025,10000032],
            "cons":[0,0,0],"dps":1000,"loop":[1,100],
            "steps":"0:E:0 1:E:10 1:Q:20 2:Q:40 0:Q:60 0:N3C:80"}"#,
        )
        .unwrap()
    }

    fn played(steps: &[(i64, u64, &str)]) -> Vec<Step> {
        let step = |&(at, avatar, word): &(i64, u64, &str)| Step {
            avatar,
            word: word.into(),
            at,
        };
        steps.iter().map(step).collect()
    }

    fn follow(steps: &[(i64, u64, &str)]) -> Progress {
        Progress::follow(&rotation(), &played(steps), true)
    }

    fn next(progress: &Progress) -> (u64, &str, i64) {
        let next = &progress.next[0];
        (next.avatar, &next.word, next.at)
    }

    const OPENING: [(i64, u64, &str); 5] = [
        (0, RAIDEN, "E"),
        (1000, XINGQIU, "E"),
        (2000, XINGQIU, "Q"),
        (4000, BENNETT, "Q"),
        (6000, RAIDEN, "Q"),
    ];

    #[test]
    fn moves_on_with_each_step_and_starts_over() {
        assert_eq!(next(&follow(&[])), (RAIDEN, "E", 0));
        assert_eq!(next(&follow(&OPENING[..2])), (XINGQIU, "Q", 2000));

        let mut all = OPENING.to_vec();
        all.push((8000, RAIDEN, "N2"));
        assert_eq!(next(&follow(&all)), (RAIDEN, "N3C", 8000), "still going on");
        all[5].2 = "N3CD";
        assert_eq!(next(&follow(&all)), (XINGQIU, "E", 11_000));
        all.push((11_000, XINGQIU, "E"));
        let progress = follow(&all);
        assert_eq!(next(&progress), (XINGQIU, "Q", 12_000));
        assert_eq!(progress.score(), (7, 7));
        assert!(progress.past.iter().all(|p| p.verdict == Verdict::Good));
    }

    #[test]
    fn tells_when_to_play_the_next_step() {
        assert_eq!(follow(&[]).wait, None);
        // Counted from the last step as played, 500 ms late here.
        let wait = follow(&[(0, RAIDEN, "E"), (1500, XINGQIU, "E")]).wait;
        let (from, until) = (1500, 2500);
        assert_eq!(wait, Some(Wait { from, until }));

        let mut steps = OPENING.to_vec();
        assert!(!follow(&steps).ongoing);
        steps.push((8000, RAIDEN, "N1"));
        assert!(follow(&steps).ongoing);
    }

    #[test]
    fn the_wait_is_in_real_time() {
        let press = |at, kind| Cast {
            at,
            avatar: RAIDEN,
            kind,
            paid: false,
            skill: None,
            held: false,
        };
        let fight = Fight {
            casts: vec![press(99_000, Move::Dash), press(100_000, Move::Skill)],
            ..Fight::default()
        };
        let progress = Progress::new(&rotation(), Some(&fight), Some(100_300));
        let (from, until) = (100_000, 101_000);
        assert_eq!(progress.wait, Some(Wait { from, until }));
    }

    #[test]
    fn only_counts_what_is_done_during_a_training() {
        let press = |at| Cast {
            at,
            avatar: RAIDEN,
            kind: Move::Skill,
            paid: false,
            skill: None,
            held: false,
        };
        let fight = |times: &[i64]| Fight {
            casts: times.iter().copied().map(press).collect(),
            ..Fight::default()
        };
        let rotation = Box::leak(Box::new(rotation()));
        let mut session = Session::new(rotation, 10_000);
        let part = |session: &Session, times: &[i64]| {
            let part = session.part(Cow::Owned(fight(times)))?;
            Some(part.casts.iter().map(|c| c.at).collect::<Vec<_>>())
        };
        assert_eq!(part(&session, &[2_000, 9_000]), None);
        // Started in the middle of a fight.
        assert_eq!(part(&session, &[9_000, 11_000]), Some(vec![11_000]));
        session.end = Some(20_000);
        assert_eq!(part(&session, &[12_000, 21_000]), Some(vec![12_000]));
        assert_eq!(part(&session, &[21_000]), None);
        assert!(session.attempt(&Combat::default(), 15_000).is_none());
    }

    #[test]
    fn tells_what_went_wrong() {
        let progress = follow(&[
            (0, RAIDEN, "E"),
            (3500, XINGQIU, "E"),
            (6500, BENNETT, "Q"),
            (8500, RAIDEN, "Q"),
            (10_500, RAIDEN, "N1"),
            (11_000, XINGQIU, "E"),
        ]);
        let verdicts: Vec<_> = progress.past.iter().map(|p| p.verdict).collect();
        assert_eq!(
            verdicts,
            [
                Verdict::Good,
                Verdict::Late(2500),
                Verdict::Skipped,
                Verdict::Good,
                Verdict::Good,
                Verdict::Short,
                Verdict::Good,
            ]
        );
        assert_eq!(progress.score(), (6, 7));
    }

    #[test]
    fn a_stray_button_does_not_lose_the_player() {
        let progress = follow(&[(0, RAIDEN, "E"), (500, BENNETT, "E"), (1000, XINGQIU, "E")]);
        assert_eq!(progress.extra.len(), 1);
        assert_eq!(next(&progress), (XINGQIU, "Q", 2000));
    }

    #[test]
    fn an_attack_that_hits_nothing_is_not_a_mistake() {
        let mut steps = OPENING.to_vec();
        steps.push((11_000, XINGQIU, "E"));
        let progress = follow(&steps);
        assert_eq!(progress.past[5].verdict, Verdict::Unseen);
        assert_eq!(progress.score(), (6, 6));
    }

    #[cfg(feature = "training")]
    #[test]
    fn suggests_the_current_team_first() {
        let expected = &all()[0];
        let found = playable(&expected.team, &Roster::default());
        assert_eq!(found.len(), all().len());
        assert!(found[0].is_for(&expected.team));
    }

    #[test]
    fn dashes_belong_to_the_string_before_them() {
        let cast = |at, kind| Cast {
            at,
            avatar: RAIDEN,
            kind,
            paid: false,
            skill: None,
            held: false,
        };
        let fight = Fight {
            casts: vec![
                cast(0, Move::Skill),
                cast(100, Move::Dash),
                cast(1000, Move::Normal(1)),
                cast(1300, Move::Normal(2)),
                cast(1500, Move::Charged),
                cast(1700, Move::Dash),
                cast(2500, Move::Normal(1)),
            ],
            ..Fight::default()
        };
        let words: Vec<_> = steps(&gcsim::rotation(&fight))
            .into_iter()
            .map(|s| s.word)
            .collect();
        assert_eq!(words, ["E", "N2CD", "N1"]);
    }

    #[cfg(not(feature = "training"))]
    #[test]
    fn a_normal_build_has_no_catalogue() {
        assert!(all().is_empty());
    }

    #[cfg(feature = "training")]
    #[test]
    fn the_whole_catalogue_can_be_read() {
        assert!(all().len() > 1000);
        for (i, rotation) in all().iter().enumerate() {
            let steps = rotation.steps();
            let written = rotation.steps.split(' ').count();
            assert_eq!(steps.len(), written, "{}", rotation.id);
            assert_eq!(rotation.team.len(), rotation.constellations.len());
            assert!(steps.is_sorted_by_key(|s| s.at), "{}", rotation.id);
            // Played exactly as written, there is nothing to say. Checked on some
            // of them only: it is slow without optimization.
            if i % 50 != 0 {
                continue;
            }
            let perfect = Progress::follow(rotation, &steps, false);
            assert_eq!(perfect.past.len(), steps.len(), "{}", rotation.id);
            assert!(perfect.past.iter().all(|p| p.verdict == Verdict::Good));
        }
    }
}
