//! The actions of a fight, one by one.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::account::gear;
use crate::combat::origins::{Origin, hash};
use crate::combat::{Cast, EntityId, Fight, Gait, Hit, Move, Source};

/// Repeated presses of the same button, or hits of the same attack: one action.
const SAME_MS: i64 = 1000;

/// Time given to each hit to come out, when no press is known.
const WINDUP_MS: i64 = 500;

/// Too soon after a dash, skill or burst for a string to reach its second hit.
const LATE_MS: i64 = 400;

/// A burst that worked hurts someone within this time.
const BURST_LANDS_MS: i64 = 5000;

/// Running for less than this between two actions cuts the first one short. For longer, it
/// is going somewhere.
const WALK_MS: i64 = 600;

/// A button mashed is sent every 140 to 325 ms: a press after a longer pause is meant.
const PAUSE_MS: i64 = 350;

/// No other skill takes the place of the first one sooner. Seen in game: 436 ms at least
/// for Flins, 652 ms for Odette.
const NEXT_SKILL_MS: i64 = 400;

/// No stage of a skill is over sooner. Seen in game: 684 ms at least for Anastasya.
const STAGE_MS: i64 = 500;

/// What a skill throws hurts this long after the press. Seen in game for Clorinde: 170 to
/// 249 ms. Sooner, it was thrown by an earlier press.
const THROWN_MS: std::ops::Range<i64> = 100..1000;

pub(super) const SKIRK: u64 = 10000114;

pub(super) const MAVUIKA: u64 = 10000106;

pub(super) const VARESA: u64 = 10000111;

/// Held, her skill goes on as a sprint, 209 ms after the press in game. Tapped, no dash can
/// follow before about 600 ms.
const ONRUSH_MS: i64 = 400;

/// Durin's second skills, a moment after the first: with the skill button, and with the
/// attack button. Nothing in the game's data tells them from Kazuha's plunge.
const DURIN_PURITY: u64 = 11233;
const DURIN_DARKNESS: u64 = 11234;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub avatar: u64,
    /// `Normal(3)` for a string of three hits.
    pub kind: Move,
    pub at: i64,
    pub(super) until: i64,
    /// Skill held instead of tapped, when it can be told.
    pub(super) held: bool,
    /// A skill used with the attack button.
    pub(super) by_attack: bool,
    /// When a walk cut it short, for a walk cancel or a dash walk.
    pub(super) walk: Option<i64>,
}

/// Every hit dealt once, on an enemy or on its shield. One that took some of both is in
/// the two lists.
pub(super) fn landed(fight: &Fight) -> impl Iterator<Item = &Hit> {
    let key = |h: &Hit| (h.at, h.attacker, h.target);
    let both: HashSet<_> = match fight.absorbed.is_empty() {
        true => HashSet::new(),
        false => fight.hits.iter().map(key).collect(),
    };
    let absorbed = fight.absorbed.iter();
    let absorbed = absorbed.filter(move |h| !both.contains(&key(h)));
    fight.hits.iter().chain(absorbed)
}

/// Bursts pressed without the energy for them: the game reports the press all
/// the same. They are told by the damage that never came, so only for characters
/// whose burst dealt some during the fight. `now`: a burst pressed recently may
/// still land.
fn failed_bursts(fight: &Fight, now: i64) -> HashSet<(u64, i64)> {
    let mut presses: BTreeMap<u64, Vec<i64>> = BTreeMap::new();
    for cast in fight.casts.iter().filter(|c| c.paid) {
        presses.entry(cast.avatar).or_default().push(cast.at);
    }
    let mut failed = HashSet::new();
    for (avatar, mut presses) in presses {
        presses.sort_unstable();
        let hits: Vec<i64> = landed(fight)
            .filter(|h| h.origin == Origin::Burst)
            .filter(|h| matches!(h.source, Source::Avatar { avatar: a, .. } if a == avatar))
            .map(|h| h.at)
            .collect();
        if hits.is_empty() {
            continue;
        }
        let tries: Vec<&[i64]> = presses.chunk_by(|a, b| b - a < SAME_MS).collect();
        for (i, tried) in tries.iter().enumerate() {
            let next = tries.get(i + 1).map_or(i64::MAX, |next| next[0]);
            let end = next.min(tried[tried.len() - 1] + BURST_LANDS_MS);
            if end <= now && !hits.iter().any(|at| (tried[0]..end).contains(at)) {
                failed.extend(tried.iter().map(|at| (avatar, *at)));
            }
        }
    }
    failed
}

/// A skill or burst button, pressed again and again without a pause.
pub(super) struct Presses<'a> {
    last: i64,
    /// The last press that counted, and how many of this skill did.
    used: &'a Cast,
    uses: usize,
}

impl Presses<'_> {
    /// Whether one more press is one more use, rather than the same button mashed. The
    /// game's data tells which skills can be used again that fast.
    fn used_again(&self, fight: &Fight, cast: &Cast) -> bool {
        let (Some(before), Some(skill)) = (self.used.skill, cast.skill) else {
            return false;
        };
        let Some(button) = gear::cast(skill) else {
            return false;
        };
        if cast.kind != Move::Skill {
            return false;
        }
        if button.taps {
            return true;
        }
        let after = cast.at - self.used.at;
        if button.charges > 1 && before == skill {
            return self.uses < button.charges && cast.at - self.last >= PAUSE_MS;
        }
        // Back to the first one, the button is mashed while it cools down.
        if gear::is_main_skill(skill) {
            return false;
        }
        // Pressed too early, it still comes, once: whichever button was first.
        if matches!(skill, DURIN_PURITY | DURIN_DARKNESS) {
            return gear::is_main_skill(before);
        }
        // Another skill took its place, as Odette's second one. After Skirk's when held, it
        // comes by itself about 0.7 s later: likely the button let go.
        if button.follows && before != skill {
            return !self.used.held && after >= NEXT_SKILL_MS;
        }
        // No cooldown: only what it hurt tells the uses.
        let Some(ability) = button.ability.as_deref().map(hash) else {
            return false;
        };
        let since = self.used.at..cast.at;
        // Clorinde's lunges, 0.2 s apart when mashed: each throws something of its own.
        let threw = threw(fight, cast, ability);
        if threw.contains(&cast.at) {
            return before != skill || threw.range(since).next().is_some();
        }
        // Several stages with the same number, as Anastasya's when the others thaw. Pressed
        // too early, nothing happens: the one before must have hurt someone.
        before == skill
            && after >= STAGE_MS
            && landed(fight)
                .any(|h| h.ability == Some(ability) && !h.indirect && since.contains(&h.at))
    }
}

/// The presses of this skill that threw something which hurt: one for each thing thrown,
/// however many times it hit.
fn threw(fight: &Fight, cast: &Cast, ability: u64) -> BTreeSet<i64> {
    let mut thrown: BTreeMap<EntityId, i64> = BTreeMap::new();
    for hit in landed(fight).filter(|h| h.ability == Some(ability) && h.indirect) {
        let first = thrown.entry(hit.attacker).or_insert(hit.at);
        *first = hit.at.min(*first);
    }
    let mut hits: Vec<i64> = thrown.into_values().collect();
    hits.sort_unstable();
    let same = |c: &&Cast| (c.avatar, c.skill) == (cast.avatar, cast.skill);
    let presses: BTreeSet<i64> = fight.casts.iter().filter(same).map(|c| c.at).collect();
    let mut threw = BTreeSet::new();
    for hit in hits {
        let from = hit - THROWN_MS.end;
        let mut before = presses.range(from..=hit - THROWN_MS.start).rev();
        threw.extend(before.find(|at| !threw.contains(*at)));
    }
    threw
}

/// What was played, duplicate presses removed, from the start to the last hit.
pub fn rotation(fight: &Fight) -> Vec<Action> {
    let end = fight.dealt().map_or(i64::MAX, |(_, last)| last);
    actions(fight, end, i64::MAX)
}

/// The same while the fight goes on: what has not landed yet counts too.
pub fn rotation_so_far(fight: &Fight, now: i64) -> Vec<Action> {
    actions(fight, i64::MAX, now)
}

/// When the first action counted by `rotation_so_far` was made.
pub fn rotation_start(fight: &Fight, now: i64) -> Option<i64> {
    counted(fight, i64::MAX, now).first().map(|c| c.at)
}

/// Every press that counts, from the start of the rotation.
fn counted(fight: &Fight, end: i64, now: i64) -> Vec<&Cast> {
    let failed = failed_bursts(fight, now);
    let played = |c: &&Cast| c.at <= end && !(c.paid && failed.contains(&(c.avatar, c.at)));
    let mut casts: Vec<_> = fight.casts.iter().filter(played).collect();
    casts.sort_by_key(|c| c.at);
    // Running to the enemy is not part of the rotation.
    let start = casts
        .iter()
        .position(|c| !matches!(c.kind, Move::Dash | Move::Jump));
    casts.split_off(start.unwrap_or(casts.len()))
}

pub(super) fn actions(fight: &Fight, end: i64, now: i64) -> Vec<Action> {
    let casts = counted(fight, end, now);
    let start = casts.first().map_or(0, |c| c.at);

    let mut actions: Vec<Action> = Vec::new();
    let mut pressed: BTreeMap<(u64, bool), Presses> = BTreeMap::new();
    // First attack press since the last action.
    let mut press: Option<(u64, i64)> = None;
    for cast in casts {
        let mut at = cast.at - start;
        match cast.kind {
            Move::Press => {
                if press.is_none_or(|(avatar, _)| avatar != cast.avatar) {
                    press = Some((cast.avatar, at));
                }
                continue;
            }
            Move::Skill | Move::Burst => {
                let key = (cast.avatar, cast.kind == Move::Burst);
                let going = pressed.get_mut(&key).filter(|p| cast.at - p.last < SAME_MS);
                let same = going.as_ref().filter(|p| p.used.skill == cast.skill);
                let uses = same.map_or(0, |p| p.uses);
                if let Some(presses) = going
                    && !presses.used_again(fight, cast)
                {
                    presses.last = cast.at;
                    let same = |a: &&mut Action| (a.avatar, a.kind) == (cast.avatar, cast.kind);
                    if let Some(action) = actions.iter_mut().rev().find(same) {
                        action.held |= cast.held;
                    }
                    continue;
                }
                let presses = Presses {
                    last: cast.at,
                    used: cast,
                    uses: uses + 1,
                };
                pressed.insert(key, presses);
            }
            Move::Normal(_) | Move::Charged | Move::Plunge => {
                if lands_late(&actions, cast.avatar, cast.kind, at) {
                    press = None;
                    continue;
                }
                let last = actions.last_mut().filter(|a| a.avatar == cast.avatar);
                if let Some(last) = last {
                    let same = last.kind == cast.kind && at - last.until < SAME_MS;
                    let follows = matches!((last.kind, cast.kind),
                        (Move::Normal(before), Move::Normal(now)) if now > before);
                    if same || follows {
                        last.kind = cast.kind;
                        last.until = at;
                        press = None;
                        continue;
                    }
                }
                let steps = match cast.kind {
                    Move::Normal(steps) => i64::from(steps),
                    _ => 1,
                };
                let earliest = at - steps * WINDUP_MS;
                let own = press.filter(|(avatar, _)| *avatar == cast.avatar);
                let from = own.map_or(earliest, |(_, press)| press.max(earliest));
                let after = actions.last().map_or(0, |a| a.until);
                let hit = at;
                at = from.max(after).min(hit);
                actions.push(Action {
                    avatar: cast.avatar,
                    kind: cast.kind,
                    at,
                    until: hit,
                    held: false,
                    by_attack: false,
                    walk: None,
                });
                press = None;
                continue;
            }
            Move::Dash | Move::Jump => {}
        }
        press = None;
        actions.push(Action {
            avatar: cast.avatar,
            kind: cast.kind,
            at,
            until: at,
            held: cast.held,
            by_attack: cast.skill == Some(DURIN_DARKNESS),
            walk: None,
        });
    }
    hold_skills(fight, start, &mut actions);
    onrushes(&mut actions);
    walk_cancels(fight, start, &mut actions);
    actions
}

/// The sprint of Varesa's held skill looks like a dash.
fn onrushes(actions: &mut Vec<Action>) {
    for i in (1..actions.len()).rev() {
        let [skill, dash] = [actions[i - 1], actions[i]];
        if [skill.avatar, dash.avatar] == [VARESA; 2]
            && (skill.kind, dash.kind) == (Move::Skill, Move::Dash)
            && dash.at - skill.at < ONRUSH_MS
        {
            actions[i - 1].held = true;
            actions.remove(i);
        }
    }
}

/// Marks the attacks and dashes cut short by a walk, itself cut short by the next action.
/// The game tells neither if it was meant, nor if the key was held all along.
fn walk_cancels(fight: &Fight, start: i64, actions: &mut [Action]) {
    for moving in fight.motions.windows(3) {
        let [before, walk, after] = moving else {
            continue;
        };
        if !matches!(walk.gait, Gait::Walk | Gait::Run)
            || after.gait != Gait::Busy
            || after.at - walk.at > WALK_MS
            || moving.iter().any(|m| m.avatar != walk.avatar)
        {
            continue;
        }
        let at = walk.at - start;
        let next = actions.partition_point(|a| a.until <= at);
        let Some([cut, next]) = actions.get_mut(next.wrapping_sub(1)..=next) else {
            continue;
        };
        let cuts = match cut.kind {
            Move::Normal(_) | Move::Charged => before.gait == Gait::Busy,
            Move::Dash => before.gait == Gait::Dash,
            _ => false,
        };
        // Running, then dashing: the way to the enemy.
        let goes_on = !matches!(next.kind, Move::Dash | Move::Jump);
        if cuts && goes_on && [cut.avatar, next.avatar] == [walk.avatar; 2] {
            cut.walk = Some(at);
        }
    }
}

/// The same step landing twice, cut in half by a dash, a skill or a burst: not
/// a new string.
fn lands_late(actions: &[Action], avatar: u64, kind: Move, at: i64) -> bool {
    let [.., attack, cut] = actions else {
        return false;
    };
    kind != Move::Normal(1)
        && attack.kind == kind
        && (attack.avatar, cut.avatar) == (avatar, avatar)
        && matches!(
            cut.kind,
            Move::Skill | Move::Burst | Move::Dash | Move::Jump
        )
        && at - cut.at < LATE_MS
}

/// For fights recorded before `Cast::held`. Tapped, Skirk's skill opens her stance, whose burst deals no damage of its
/// own. When the other one follows and hurts someone, the skill was held.
fn hold_skills(fight: &Fight, start: i64, actions: &mut [Action]) {
    for i in 1..actions.len() {
        let (skill, burst) = (actions[i - 1], actions[i]);
        if skill.avatar != SKIRK
            || burst.avatar != SKIRK
            || (skill.kind, burst.kind) != (Move::Skill, Move::Burst)
        {
            continue;
        }
        let next = actions[i + 1..]
            .iter()
            .find(|a| a.avatar == SKIRK && a.kind == Move::Burst);
        let end = next
            .map_or(i64::MAX, |a| a.at)
            .min(burst.at + BURST_LANDS_MS);
        actions[i - 1].held |= landed(fight).any(|h| {
            h.origin == Origin::Burst
                && matches!(h.source, Source::Avatar { avatar: SKIRK, .. })
                && (burst.at..end).contains(&(h.at - start))
        });
    }
}

/// Mavuika spins on her bike as long as the attack is held. The game only names the
/// first turn and the hit that ends it: the others are told by their damage.
pub(super) fn spins(fight: &Fight, start: i64, actions: &[Action]) -> usize {
    let [charge, rest @ ..] = actions else {
        return 0;
    };
    if charge.avatar != MAVUIKA {
        return 1;
    }
    let end = match rest.first() {
        Some(next) if ends_spin(actions) => next.until,
        Some(next) => next.at,
        None => i64::MAX,
    };
    let turn = |h: &&Hit| {
        h.origin == Origin::Attack
            && matches!(
                h.source,
                Source::Avatar {
                    avatar: MAVUIKA,
                    ..
                }
            )
            && (charge.at..end).contains(&(h.at - start))
    };
    landed(fight).filter(turn).count()
}

pub(super) fn ends_spin(actions: &[Action]) -> bool {
    matches!(actions, [charge, next, ..]
        if (charge.avatar, next.avatar) == (MAVUIKA, MAVUIKA) && next.kind == Move::Charged)
}
