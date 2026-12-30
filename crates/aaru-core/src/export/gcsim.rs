//! A fight rewritten for gcsim: team, gear and the rotation played.
//! Also on one line, the way rotations are written on KeqingMains.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::account::gear::{self, Stat};
use crate::account::roster::{Character, Roster};
use crate::combat::origins::{Origin, hash};
use crate::combat::{Cast, Element, Entity, EntityId, Fight, Gait, Hit, Kind, Move, Source};
use crate::names::Names;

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
/// Start of the bow ID range.
const BOW: u64 = 15;
const SKIRK: u64 = 10000114;
const MAVUIKA: u64 = 10000106;
const TRAVELERS: [(u64, &str); 2] = [(10000005, "aether"), (10000007, "lumine")];

/// Names gcsim accepts.
#[derive(Deserialize)]
struct Known {
    characters: HashSet<String>,
    weapons: HashSet<String>,
    sets: HashSet<String>,
}

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/gcsim.json")).expect("data/gcsim.json")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub avatar: u64,
    /// `Normal(3)` for a string of three hits.
    pub kind: Move,
    /// Since the first action, in milliseconds.
    pub at: i64,
    /// Last hit of the action.
    until: i64,
    /// Skill held instead of tapped, when it can be told.
    held: bool,
    /// When a walk cut it short, for a walk cancel or a dash walk.
    walk: Option<i64>,
}

/// Every hit dealt once, on an enemy or on its shield. One that took some of both is in
/// the two lists.
fn landed(fight: &Fight) -> impl Iterator<Item = &Hit> {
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
struct Presses<'a> {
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
        let after = cast.at - self.used.at;
        if button.charges > 1 && before == skill {
            return self.uses < button.charges && cast.at - self.last >= PAUSE_MS;
        }
        // Back to the first one, the button is mashed while it cools down.
        if gear::is_main_skill(skill) {
            return false;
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

fn actions(fight: &Fight, end: i64, now: i64) -> Vec<Action> {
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
            walk: None,
        });
    }
    hold_skills(fight, start, &mut actions);
    walk_cancels(fight, start, &mut actions);
    actions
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
fn spins(fight: &Fight, start: i64, actions: &[Action]) -> usize {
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

/// The next action is the hit that ends the spin.
fn ends_spin(actions: &[Action]) -> bool {
    matches!(actions, [charge, next, ..]
        if (charge.avatar, next.avatar) == (MAVUIKA, MAVUIKA) && next.kind == Move::Charged)
}

/// What a character does before another one takes over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub avatar: u64,
    /// "E", "2N5", "N3C"…
    pub words: Vec<String>,
}

/// `walks`: with the walk cancels and the dash walks, here and below.
pub fn turns(actions: &[Action], walks: bool) -> Vec<Turn> {
    let turns = actions.chunk_by(|a, b| a.avatar == b.avatar).map(|turn| {
        // A charged attack, dash or jump sticks to the string it ends.
        let mut words: Vec<String> = Vec::new();
        let mut open = false;
        for action in turn {
            let word = word(action, walks);
            let ends = !matches!(action.kind, Move::Normal(_) | Move::Skill | Move::Burst);
            match words.last_mut().filter(|_| open && ends) {
                Some(last) => last.push_str(&word),
                None => words.push(word),
            }
            let cut = walks && action.walk.is_some();
            open = !cut && !matches!(action.kind, Move::Skill | Move::Burst);
        }
        let words = words.chunk_by(|a, b| a == b).map(|same| match same.len() {
            1 => same[0].clone(),
            count => format!("{count}{}", same[0]),
        });
        Turn {
            avatar: turn[0].avatar,
            words: words.collect(),
        }
    });
    turns.collect()
}

/// A stay on the field, and what was done during it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stay {
    pub from: i64,
    pub to: i64,
    pub avatar: u64,
    /// As in `Turn`.
    pub words: Vec<String>,
}

/// Who was on the field, in order. The last stay never ends.
pub fn stays(fight: &Fight, walks: bool) -> Vec<Stay> {
    let start = rotation_start(fight, i64::MAX).unwrap_or_default();
    on_field(fight, start, rotation(fight), walks)
}

/// The same while the fight goes on, as `rotation_so_far`.
pub fn stays_so_far(fight: &Fight, walks: bool, now: i64) -> Vec<Stay> {
    let start = rotation_start(fight, now).unwrap_or_default();
    on_field(fight, start, rotation_so_far(fight, now), walks)
}

fn on_field(fight: &Fight, start: i64, actions: Vec<Action>, walks: bool) -> Vec<Stay> {
    // Only the actions tell what came before the first character known: everything, in the
    // fights saved before `Fight::field`.
    let known = fight.field.first().map_or(i64::MAX, |(at, _)| *at);
    let before = actions.chunk_by(|a, b| a.avatar == b.avatar);
    let before = before.map(|turn| (start + turn[0].at, Some(turn[0].avatar)));
    let mut turns: Vec<(i64, Option<u64>)> = before.filter(|(at, _)| *at < known).collect();
    let played = |id| fight.own.get(id).copied().filter(|_| fight.fielded(*id));
    turns.extend(fight.field.iter().map(|(at, id)| (*at, played(id))));
    turns.dedup_by_key(|(_, avatar)| *avatar);
    let ends = turns.iter().skip(1).map(|(at, _)| *at).chain([i64::MAX]);
    let mut stays: Vec<(Stay, Vec<Action>)> = turns
        .iter()
        .zip(ends)
        .filter_map(|((from, avatar), to)| {
            let stay = Stay {
                from: *from,
                to,
                avatar: (*avatar)?,
                words: Vec::new(),
            };
            Some((stay, Vec::new()))
        })
        .collect();
    for action in actions {
        // The swap and the action come in different messages: whichever is first.
        let at = start + action.at;
        let away = |stay: &Stay| (stay.from - at).max(at - stay.to).max(0);
        let own = stays.iter_mut().filter(|(s, _)| s.avatar == action.avatar);
        if let Some((_, during)) = own.min_by_key(|(stay, _)| away(stay)) {
            during.push(action);
        }
    }
    let stays = stays.into_iter().map(|(stay, during)| Stay {
        words: turns_words(&during, walks),
        ..stay
    });
    stays.collect()
}

fn turns_words(actions: &[Action], walks: bool) -> Vec<String> {
    turns(actions, walks)
        .into_iter()
        .flat_map(|t| t.words)
        .collect()
}

/// "Furina E > Skirk E 2N5 N3C N2D Q"
pub fn notation(fight: &Fight, names: &Names, walks: bool) -> String {
    let turns = turns(&rotation(fight), walks).into_iter();
    let turns = turns.map(|t| format!("{} {}", names.avatar(t.avatar), t.words.join(" ")));
    turns.collect::<Vec<_>>().join(" > ")
}

/// "N3", "E", "hE", "N3W"…
pub fn word(action: &Action, walks: bool) -> String {
    let mut word = match action.kind {
        Move::Normal(steps) => format!("N{steps}"),
        Move::Skill if action.held => "hE".into(),
        kind => letter(kind).into(),
    };
    if walks && action.walk.is_some() {
        word.push('W');
    }
    word
}

fn letter(kind: Move) -> &'static str {
    match kind {
        Move::Press | Move::Normal(_) => "N",
        Move::Charged => "C",
        Move::Plunge => "P",
        Move::Skill => "E",
        Move::Burst => "Q",
        Move::Dash => "D",
        Move::Jump => "J",
    }
}

/// What prevents a fight from being simulated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Fight recorded without its actions or characters.
    Incomplete,
    /// Characters and weapons gcsim does not know yet.
    Unknown(Vec<String>),
}

/// `names` must be in English: gcsim depends on it.
pub fn config(fight: &Fight, roster: &Roster, names: &Names) -> Result<String, Problem> {
    let fight = &*fight.played();
    let actions = rotation(fight);
    let first = actions.first().ok_or(Problem::Incomplete)?;
    let mut team = fight.team.clone();
    for action in &actions {
        if !team.contains(&action.avatar) {
            team.push(action.avatar);
        }
    }
    let characters: Option<Vec<&Character>> = team
        .iter()
        .map(|avatar| roster.character(*avatar))
        .collect();
    let characters = characters.ok_or(Problem::Incomplete)?;

    let mut unknown = Vec::new();
    for character in &characters {
        if !KNOWN.characters.contains(&character_key(character, names)) {
            unknown.push(names.avatar(character.avatar));
        }
        let weapon = roster.weapon(character).ok_or(Problem::Incomplete)?;
        if !KNOWN.weapons.contains(&key(&names.weapon(weapon.id))) {
            unknown.push(names.weapon(weapon.id));
        }
    }
    if !unknown.is_empty() {
        return Err(Problem::Unknown(unknown));
    }

    let seconds = fight.seconds() + opening(fight) as f64 / 1000.0;
    let mut out = format!(
        "# Aaru\n# In game: {:.0} DPS over {seconds:.1}s\n# {}\n\n\
         options swap_delay=12 iteration=1000 duration={seconds:.1} ignore_burst_energy=true;\n",
        fight.total() / seconds,
        notation(fight, names, true),
    );
    out.push_str(&target(fight, names));
    for character in &characters {
        out.push('\n');
        setup(&mut out, character, roster, names).ok_or(Problem::Incomplete)?;
    }
    let who = |avatar: u64| {
        let character = characters.iter().find(|c| c.avatar == avatar);
        character.map_or(String::new(), |c| character_key(c, names))
    };
    let _ = write!(
        out,
        "\nactive {};\n\n\
         # Waits until the moment each action was really used.\n\
         fn wait_until(t) {{\n  if f() < t {{\n    sleep(t - f());\n  }}\n  return 0;\n}}\n\n",
        who(first.avatar)
    );
    let start = rotation_start(fight, i64::MAX).unwrap_or_default();
    let mut spun = false;
    for (i, action) in actions.iter().enumerate() {
        let name = who(action.avatar);
        let at = frames(action.at);
        let bow = characters
            .iter()
            .find(|c| c.avatar == action.avatar)
            .and_then(|c| roster.weapon(c))
            .is_some_and(|w| w.id / 1000 == BOW);
        let button = match action.kind {
            Move::Normal(steps) => format!("attack:{steps}"),
            Move::Charged if bow => "aim".into(),
            Move::Charged if std::mem::take(&mut spun) => continue,
            Move::Charged => {
                let turns = spins(fight, start, &actions[i..]);
                spun = turns > 1 && ends_spin(&actions[i..]);
                let last = if spun { ", charge[final=1]" } else { "" };
                format!("charge{}{last}", ", charge".repeat(turns.max(1) - 1))
            }
            Move::Dash => "dash".into(),
            Move::Jump => "jump".into(),
            // It worked, whatever gcsim thinks of the cooldown: let it wait. Ready with
            // the cooldown running: another skill, in the stance that the first one opens.
            Move::Skill if action.held => "skill[hold=1]".into(),
            Move::Skill | Move::Burst => {
                let button = if action.kind == Move::Burst {
                    "burst"
                } else {
                    "skill"
                };
                let _ = writeln!(
                    out,
                    "wait_until({at}); if .{name}.{button}.ready || .{name}.{button}.cd < 60 {{ {name} {button}; }}"
                );
                continue;
            }
            Move::Plunge | Move::Press => {
                let _ = writeln!(out, "# {name} plunge, not simulated");
                continue;
            }
        };
        let _ = writeln!(out, "wait_until({at}); {name} {button};");
        if let Some(walk) = action.walk {
            // Also starts the string again: gcsim would go on with the next step.
            let _ = writeln!(out, "wait_until({}); {name} walk;", frames(walk));
        }
    }
    Ok(out)
}

fn setup(out: &mut String, c: &Character, roster: &Roster, names: &Names) -> Option<()> {
    let name = character_key(c, names);
    let [auto, skill, burst] = c.base_talents;
    let weapon = roster.weapon(c)?;
    let _ = writeln!(
        out,
        "{name} char lvl={}/{} cons={} talent={auto},{skill},{burst};",
        c.level,
        max_level(c.level, c.ascension),
        c.constellations,
    );
    let _ = writeln!(
        out,
        "{name} add weapon=\"{}\" refine={} lvl={}/{};",
        key(&names.weapon(weapon.id)),
        weapon.refinement,
        weapon.level,
        max_level(weapon.level, weapon.ascension),
    );
    for (set, count) in roster.sets(c) {
        let set = key(&names.set(set));
        let known = if KNOWN.sets.contains(&set) { "" } else { "# " };
        let _ = writeln!(out, "{known}{name} add set=\"{set}\" count={count};");
    }
    let mut stats: BTreeMap<&str, f32> = BTreeMap::new();
    let mut add = |stat, value| {
        if let Some(stat) = stat_key(stat) {
            *stats.entry(stat).or_default() += value;
        }
    };
    for artifact in roster.artifacts(c).into_iter().flatten() {
        let kind = gear::artifact(artifact.id)?;
        if let Some((stat, value)) = gear::main_stat(artifact.main, kind.stars, artifact.level) {
            add(stat, value);
        }
        for sub in gear::sub_stats(&artifact.subs) {
            add(sub.stat, sub.value);
        }
    }
    if !stats.is_empty() {
        let stats: Vec<String> = stats.iter().map(|(k, v)| format!("{k}={v:.4}")).collect();
        let _ = writeln!(out, "{name} add stats {};", stats.join(" "));
    }
    Some(())
}

/// The enemy that took the most damage: the others are not simulated.
fn target(fight: &Fight, names: &Names) -> String {
    let mut damage: BTreeMap<u64, f64> = BTreeMap::new();
    for hit in landed(fight) {
        *damage.entry(hit.target).or_default() += f64::from(hit.damage);
    }
    let main = damage.iter().max_by(|a, b| a.1.total_cmp(b.1));
    let enemy: Option<&Entity> = main.and_then(|(id, _)| fight.enemies.get(id));
    let monster = match enemy.map(|e| e.kind) {
        Some(Kind::Monster(id)) => id,
        _ => 0,
    };
    let values = enemy.and_then(|e| e.resists);
    let resists: Vec<String> = gear::RESISTS
        .iter()
        .zip(values.unwrap_or_else(|| gear::resists(monster)))
        .map(|(element, value)| format!("{}={value}", element_key(*element)))
        .collect();
    let mut out = format!(
        "target lvl={} {} freeze_resist={} pos=0,0 radius=2; # {}\n",
        enemy.and_then(|e| e.level).unwrap_or(90),
        resists.join(" "),
        u8::from(gear::is_boss(monster)),
        names.monster(monster),
    );
    if damage.len() > 1 {
        out.push_str("# Several enemies in game, only the main one here.\n");
    }
    out
}

/// Time played before the first hit, in milliseconds.
fn opening(fight: &Fight) -> i64 {
    let first = fight
        .casts
        .iter()
        .find(|c| !matches!(c.kind, Move::Dash | Move::Jump));
    let start = first.map(|c| c.at).zip(fight.started());
    start.map_or(0, |(cast, hit)| (hit - cast).max(0))
}

fn frames(ms: i64) -> i64 {
    ms * 60 / 1000
}

fn max_level(level: u32, ascension: u32) -> u32 {
    let cap = [20, 40, 50, 60, 70, 80, 90];
    // Above 90, each level is unlocked separately.
    cap[(ascension as usize).min(cap.len() - 1)].max(level)
}

fn character_key(character: &Character, names: &Names) -> String {
    let traveler = TRAVELERS.iter().find(|(id, _)| *id == character.avatar);
    match traveler {
        Some((_, name)) => {
            let element = gear::depot(character.depot).and_then(gear::Depot::element);
            format!("{name}{}", element.map_or("", element_key))
        }
        None => key(&names.avatar(character.avatar)),
    }
}

/// "Yae Miko" -> "yaemiko"
fn key(name: &str) -> String {
    let letters = name.chars().filter(char::is_ascii_alphanumeric);
    letters.map(|c| c.to_ascii_lowercase()).collect()
}

fn element_key(element: Element) -> &'static str {
    element.key().unwrap_or("physical")
}

fn stat_key(stat: Stat) -> Option<&'static str> {
    Some(match stat {
        Stat::Hp => "hp",
        Stat::HpPercent => "hp%",
        Stat::Attack => "atk",
        Stat::AttackPercent => "atk%",
        Stat::Defense => "def",
        Stat::DefensePercent => "def%",
        Stat::ElementMastery => "em",
        Stat::ChargeEfficiency => "er",
        Stat::Critical => "cr",
        Stat::CriticalHurt => "cd",
        Stat::HealAdd => "heal",
        Stat::PhysicalAddHurt => "phys%",
        Stat::FireAddHurt => "pyro%",
        Stat::ElecAddHurt => "electro%",
        Stat::WaterAddHurt => "hydro%",
        Stat::GrassAddHurt => "dendro%",
        Stat::WindAddHurt => "anemo%",
        Stat::RockAddHurt => "geo%",
        Stat::IceAddHurt => "cryo%",
        Stat::BaseAttack | Stat::Other => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Motion;
    use crate::lang::Lang;

    const FURINA: u64 = 10000089;

    fn fight(casts: &[(i64, u64, Move)]) -> Fight {
        let cast = |&(at, avatar, kind): &(i64, u64, Move)| Cast {
            at,
            avatar,
            kind,
            paid: kind == Move::Burst,
            skill: None,
            held: false,
        };
        Fight {
            casts: casts.iter().map(cast).collect(),
            ..Fight::default()
        }
    }

    #[test]
    fn a_press_repeated_keeps_the_hold() {
        let mut fight = fight(&[(0, FURINA, Move::Skill), (300, FURINA, Move::Skill)]);
        fight.casts[1].held = true;
        let turns = turns(&rotation(&fight), true);
        assert_eq!(turns[0].words, ["hE"]);
    }

    /// What was played, given how Skirk moved.
    fn walked(casts: &[(i64, Move)], motions: &[(i64, Gait)]) -> String {
        let casts: Vec<_> = casts.iter().map(|(at, kind)| (*at, SKIRK, *kind)).collect();
        let mut fight = fight(&casts);
        let motion = |&(at, gait): &(i64, Gait)| Motion {
            at,
            avatar: SKIRK,
            gait,
        };
        fight.motions = motions.iter().map(motion).collect();
        turns_words(&rotation(&fight), true).join(" ")
    }

    #[test]
    fn a_short_walk_cuts_an_attack_or_a_dash() {
        use Gait::{Busy, Run, Sprint, Still};
        use Move::{Charged, Dash, Normal, Press, Skill};
        let casts = [
            (0, Normal(3)),
            // Pressed too early, then again.
            (200, Press),
            (400, Press),
            (600, Normal(1)),
            (800, Normal(2)),
            (830, Dash),
            (1200, Normal(1)),
        ];
        let walks = [
            (-400, Busy),
            (250, Run),
            (420, Busy),
            (830, Gait::Dash),
            (950, Run),
            (1030, Busy),
        ];
        assert_eq!(walked(&casts, &walks), "N3W N2DW N1");
        // Without a walk after the dash, or with a sprint.
        assert_eq!(walked(&casts, &walks[..4]), "N3W N2D N1");
        let sprint = [(830, Gait::Dash), (950, Sprint), (1030, Busy)];
        assert_eq!(walked(&casts, &sprint), "N3 N2D N1");
        // Nothing is known of the fights saved without it.
        assert_eq!(walked(&casts, &[]), "N3 N2D N1");

        let two = [(0, Normal(3)), (1200, Normal(1))];
        let gap = |first, second| walked(&two, &[(-400, Busy), first, second, (900, Busy)]);
        // Standing still first, or going somewhere.
        assert_eq!(gap((300, Still), (700, Run)), "N3 N1");
        assert_eq!(gap((200, Run), (400, Still)), "N3 N1");
        assert_eq!(
            walked(&two, &[(-400, Busy), (200, Run), (900, Busy)]),
            "N3 N1"
        );

        // What comes next is not part of the same string, and a skill is not cut.
        let charged = [
            (0, Normal(3)),
            (700, Charged),
            (900, Skill),
            (1500, Normal(1)),
        ];
        let walks = [
            (-400, Busy),
            (200, Run),
            (400, Busy),
            (1000, Run),
            (1100, Busy),
        ];
        assert_eq!(walked(&charged, &walks), "N3W C E N1");
    }

    #[test]
    fn walks_can_be_left_out() {
        let action = |kind, walk| Action {
            avatar: SKIRK,
            kind,
            at: 0,
            until: 0,
            held: false,
            walk,
        };
        let actions = [
            action(Move::Normal(3), Some(1)),
            action(Move::Normal(3), None),
            action(Move::Dash, Some(1)),
            action(Move::Charged, None),
        ];
        assert_eq!(turns_words(&actions, true), ["N3W", "N3DW", "C"]);
        // Exactly what is written when no walk is read.
        let without = actions.map(|a| Action { walk: None, ..a });
        assert_eq!(turns_words(&actions, false), ["N3", "N3DC"]);
        assert_eq!(turns_words(&without, true), ["N3", "N3DC"]);
    }

    /// The skills of one character pressed at these times.
    fn pressed(avatar: u64, presses: &[(i64, u64)]) -> Fight {
        let casts: Vec<_> = presses.iter().map(|p| (p.0, avatar, Move::Skill)).collect();
        let mut fight = fight(&casts);
        for (cast, (_, skill)) in fight.casts.iter_mut().zip(presses) {
            cast.skill = Some(*skill);
        }
        fight
    }

    /// What is written for them, and when they hurt.
    fn skills(avatar: u64, presses: &[(i64, u64)], hits: &[i64]) -> String {
        let mut fight = pressed(avatar, presses);
        let source = Source::Avatar {
            entity: 1,
            avatar,
            team: true,
        };
        let ability = gear::cast(presses[0].1).and_then(|c| c.ability.as_deref());
        let hits = hits.iter().map(|at| Hit {
            ability: ability.map(hash),
            ..hit(*at, source, Origin::Skill)
        });
        // Taken by a shield: it counts too.
        fight.absorbed = hits.collect();
        turns_words(&rotation_so_far(&fight, i64::MAX), true).join(" ")
    }

    #[test]
    fn counts_each_stage_of_a_skill() {
        let doom = |presses: &[i64], hits: &[i64]| {
            let presses: Vec<_> = presses.iter().map(|at| (*at, 11498)).collect();
            skills(10000149, &presses, hits)
        };
        // A tester's fight, 2026-12-29: "EEE".
        let hits = [14725, 14834, 14958, 15052, 15147, 15239, 15816, 17428];
        assert_eq!(doom(&[14695, 15411, 16177], &hits), "3E");
        // Mashed all along: during the first stage, which hits at once, then the others.
        let mashed: Vec<i64> = (14695..16400).step_by(150).collect();
        assert_eq!(doom(&mashed, &hits), "3E");
        // Pressed too early, then again. Seen in game, 2026-12-29.
        let hits = [22443, 22536, 22645, 22739, 22769, 22940, 25183];
        assert_eq!(doom(&[22334, 23954, 24765], &hits), "2E");
    }

    #[test]
    fn counts_each_thing_thrown_by_a_skill() {
        // Presses of Clorinde's lunge after her skill, then who hit and when.
        let clorinde = |first: i64, lunges: &[i64], hits: &[(i64, EntityId)]| {
            let lunges = lunges.iter().map(|at| (*at, 10983));
            let presses: Vec<_> = std::iter::once((first, 10982)).chain(lunges).collect();
            let mut fight = pressed(10000098, &presses);
            let ability = Some(hash("Avatar_Clorinde_ElementalArt_Dodge"));
            let source = Source::Avatar {
                entity: 1,
                avatar: 10000098,
                team: true,
            };
            let hits = hits.iter().map(|(at, attacker)| Hit {
                ability,
                attacker: *attacker,
                indirect: true,
                ..hit(*at, source, Origin::Skill)
            });
            fight.hits = hits.collect();
            turns_words(&rotation_so_far(&fight, i64::MAX), true).join(" ")
        };
        // Mashed against two enemies on 2026-12-29: four lunges hit. Two more were made in
        // the void, at 3054 and 5072, which nothing in the fight tells.
        let mashed = [
            1092, 1795, 1997, 2153, 2339, 2494, 2774, 2976, 3194, 4008, 4242, 5071,
        ];
        let hits = [
            (2168, 1517),
            (2386, 1518),
            (2820, 1519),
            (4336, 1527),
            (4336, 1527),
        ];
        assert_eq!(clorinde(733, &mashed, &hits), "5E");
        // Against a boss, one at a time, each hitting several times.
        let hits = [(4812, 1581), (6948, 1590), (7104, 1590), (8971, 1595)];
        assert_eq!(clorinde(2586, &[4563, 6777, 8801], &hits), "4E");
        // Pressed twice for one lunge, long after the skill.
        assert_eq!(clorinde(0, &[2000, 2200], &[(2380, 7)]), "2E");
        // Nothing hit: mashed, as far as can be told.
        assert_eq!(clorinde(0, &[300, 500, 700], &[]), "E");
    }

    #[test]
    fn counts_each_charge_of_a_skill() {
        let yae = |presses: &[i64]| {
            let presses: Vec<_> = presses.iter().map(|at| (*at, 10582)).collect();
            skills(10000058, &presses, &[])
        };
        // Seen in game on 2026-12-27, with as many totems.
        assert_eq!(yae(&[0, 592, 1290]), "3E");
        assert_eq!(yae(&[0, 575]), "2E");
        assert_eq!(yae(&[0, 188, 892, 1516]), "3E");
        // No charge left.
        assert_eq!(yae(&[0, 600, 1200, 1800, 2400]), "3E");
        // Nefer, mashed: one hit each time, seen in game on 2026-12-28.
        for last in [528, 481] {
            let nefer = [0, 155, 310, last].map(|at| (at, 11222));
            assert_eq!(skills(10000122, &nefer, &[]), "E");
        }
        // One charge, even when it hurts.
        let furina = [(0, 10892), (600, 10892)];
        assert_eq!(skills(FURINA, &furina, &[300]), "E");
        // Two for Xiao.
        let xiao = [0, 400, 800].map(|at| (at, 10262));
        assert_eq!(skills(10000026, &xiao, &[]), "2E");
    }

    #[test]
    fn a_skill_that_follows_another_counts() {
        let odette = |presses: &[(i64, u64)]| skills(10000150, presses, &[]);
        // The same fight: "EE".
        assert_eq!(odette(&[(-406, 11502), (316, 11503)]), "2E");
        // Mashed, until after the end.
        let mashed = [
            (0, 11502),
            (200, 11502),
            (700, 11503),
            (900, 11503),
            (1100, 11502),
        ];
        assert_eq!(odette(&mashed), "2E");
        // Three numbers of Diluc.
        let diluc = [(0, 10161), (600, 10162), (1200, 10163)];
        assert_eq!(skills(10000016, &diluc, &[]), "3E");
        // Kazuha, in a saved fight: too close to be three uses.
        let kazuha = [(0, 10472), (170, 10473), (420, 10474)];
        assert_eq!(skills(10000047, &kazuha, &[]), "E");
    }

    #[test]
    fn writes_what_was_played() {
        use Move::{Burst, Charged, Dash, Jump, Normal, Press, Skill};
        let fight = fight(&[
            (1000, FURINA, Dash),
            (5000, FURINA, Skill),
            // Attack with no hit coming out.
            (5700, FURINA, Press),
            // Skill button mashed.
            (7800, SKIRK, Skill),
            (7950, SKIRK, Skill),
            (8000, SKIRK, Press),
            (8100, SKIRK, Skill),
            (8400, SKIRK, Normal(1)),
            (8700, SKIRK, Normal(2)),
            // The third hit lands twice.
            (9000, SKIRK, Normal(3)),
            (9200, SKIRK, Normal(3)),
            (9500, SKIRK, Normal(1)),
            (9800, SKIRK, Normal(3)),
            (10100, SKIRK, Normal(1)),
            (10500, SKIRK, Charged),
            (10700, SKIRK, Charged),
            (11000, SKIRK, Dash),
            (11200, SKIRK, Burst),
            (12000, SKIRK, Jump),
        ]);
        let names = Names::load(Lang::English).unwrap();
        assert_eq!(
            notation(&fight, &names, true),
            "Furina E > Skirk E 2N3 N1CD Q J"
        );
        let first = rotation(&fight)[2];
        assert_eq!((first.kind, first.at), (Normal(3), 3000));
        assert_eq!(
            config(&fight, &Roster::default(), &names),
            Err(Problem::Incomplete)
        );
    }

    #[test]
    fn a_shield_that_takes_everything_does_not_end_the_rotation() {
        use Move::{Burst, Skill};
        let mut fight = fight(&[
            (0, FURINA, Skill),
            (1000, FURINA, Burst),
            (9000, SKIRK, Skill),
            (20_000, FURINA, Burst),
        ]);
        let source = Source::Avatar {
            entity: 1,
            avatar: FURINA,
            team: true,
        };
        fight.hits = vec![hit(1500, source, Origin::Burst)];
        fight.absorbed = vec![hit(21_000, source, Origin::Burst)];
        let names = Names::load(Lang::English).unwrap();
        assert_eq!(
            notation(&fight, &names, true),
            "Furina E Q > Skirk E > Furina Q"
        );
        // The page ends the buffs and its axis there too.
        assert_eq!(fight.dealt(), Some((1500, 21_000)));
    }

    #[test]
    fn follows_who_is_on_the_field() {
        use Move::{Normal, Skill};
        let mut fight = fight(&[
            (1000, FURINA, Skill),
            // Sent just before the swap.
            (2950, SKIRK, Skill),
            (3400, SKIRK, Normal(1)),
        ]);
        let told = |fight: &Fight| {
            let stays = stays(fight, true).into_iter();
            let stays = stays.map(|s| (s.from, s.to, s.avatar, s.words.join(" ")));
            stays.collect::<Vec<_>>()
        };
        let (never, e) = (i64::MAX, "E".to_owned());
        let guessed = [
            (1000, 2950, FURINA, e.clone()),
            (2950, never, SKIRK, "E N1".into()),
        ];
        assert_eq!(told(&fight), guessed);
        fight.own = [(1, FURINA), (2, SKIRK)].into();
        fight.field = vec![(0, 1), (3000, 2), (5000, 1)];
        let known = [
            (0, 3000, FURINA, e),
            (3000, 5000, SKIRK, "E N1".into()),
            (5000, never, FURINA, String::new()),
        ];
        assert_eq!(told(&fight), known);
        // Saved without who was there before the first hit: only the actions tell.
        fight.field = vec![(3000, 2)];
        let late = [
            (1000, 2950, FURINA, "E".into()),
            (2950, never, SKIRK, "E N1".into()),
        ];
        assert_eq!(told(&fight), late);
    }

    #[test]
    fn a_step_landing_after_a_burst_or_a_dash_is_not_a_new_string() {
        use Move::{Burst, Dash, Normal};
        let fight = fight(&[
            (0, SKIRK, Normal(1)),
            (700, SKIRK, Normal(3)),
            (800, SKIRK, Burst),
            (900, SKIRK, Normal(3)),
            (1700, SKIRK, Normal(1)),
            (2000, SKIRK, Dash),
            (2200, SKIRK, Normal(1)),
            (2800, SKIRK, Normal(3)),
            (3000, SKIRK, Dash),
            // Long enough after the dash for three new hits.
            (4200, SKIRK, Normal(3)),
        ]);
        let names = Names::load(Lang::English).unwrap();
        assert_eq!(notation(&fight, &names, true), "Skirk N3 Q N1D N3D N3");
    }

    #[test]
    fn tells_when_skirk_held_her_skill() {
        use Move::{Burst, Normal, Skill};
        let mut fight = fight(&[
            (5000, SKIRK, Skill),
            (6000, SKIRK, Burst),
            (6800, SKIRK, Normal(1)),
            (20_000, SKIRK, Skill),
            (21_000, SKIRK, Burst),
        ]);
        fight.casts[1].paid = false;
        let source = Source::Avatar {
            entity: 2,
            avatar: SKIRK,
            team: true,
        };
        fight.hits = vec![
            hit(6800, source, Origin::Attack),
            hit(23_000, source, Origin::Burst),
        ];
        let names = Names::load(Lang::English).unwrap();
        assert_eq!(notation(&fight, &names, true), "Skirk E Q N1 hE Q");
    }

    #[test]
    fn counts_the_turns_of_mavuika_on_her_bike() {
        use Move::{Charged, Dash, Skill};
        let mut fight = fight(&[
            (0, MAVUIKA, Skill),
            (1000, MAVUIKA, Charged),
            // The hit that ends it.
            (4000, MAVUIKA, Charged),
            (6000, MAVUIKA, Charged),
            (7500, MAVUIKA, Dash),
            (9000, SKIRK, Charged),
        ]);
        let source = |avatar| Source::Avatar {
            entity: 2,
            avatar,
            team: true,
        };
        let attack = |at, avatar| hit(at, source(avatar), Origin::Attack);
        fight.hits = vec![
            attack(1000, MAVUIKA),
            attack(1700, MAVUIKA),
            hit(1900, source(MAVUIKA), Origin::Skill),
            attack(2000, SKIRK),
            attack(2400, MAVUIKA),
            attack(4000, MAVUIKA),
            attack(6000, MAVUIKA),
            attack(9000, SKIRK),
            attack(9600, SKIRK),
        ];
        let actions = rotation(&fight);
        let start = rotation_start(&fight, i64::MAX).unwrap();
        let turns = |i: usize| {
            (
                spins(&fight, start, &actions[i..]),
                ends_spin(&actions[i..]),
            )
        };
        assert_eq!(turns(1), (3, true));
        assert_eq!(turns(3), (1, false));
        assert_eq!(turns(5), (1, false));
    }

    fn hit(at: i64, source: Source, origin: Origin) -> Hit {
        Hit {
            at,
            attacker: 2,
            owner: 2,
            source,
            indirect: false,
            target: 1,
            damage: 1.0,
            crit: false,
            element: Element::Cryo,
            origin,
            ability: None,
            gadget: None,
            boost: None,
            on_cryo: false,
            event: None,
        }
    }

    #[test]
    fn leaves_out_bursts_pressed_without_energy() {
        use Move::{Burst, Skill};
        let mut fight = fight(&[
            (0, FURINA, Skill),
            // Mashed until the energy comes, much later.
            (1000, FURINA, Burst),
            (1500, FURINA, Burst),
            (9000, FURINA, Burst),
            (12_000, SKIRK, Skill),
            // In her stance: free, and no damage of its own.
            (13_000, SKIRK, Burst),
            // Out of it, without enough energy, then with.
            (20_000, SKIRK, Burst),
            (30_000, SKIRK, Burst),
        ]);
        fight.casts[5].paid = false;
        let names = Names::load(Lang::English).unwrap();
        let burst = |at, avatar| {
            let source = Source::Avatar {
                entity: 2,
                avatar,
                team: true,
            };
            hit(at, source, Origin::Burst)
        };
        // Skirk's burst never hurt anyone: nothing to tell her presses apart.
        fight.hits = vec![burst(10_500, FURINA), burst(40_000, FURINA)];
        assert_eq!(notation(&fight, &names, true), "Furina E Q > Skirk E 3Q");
        // During the fight, a burst just pressed may still land.
        let bursts = |now| {
            let actions = rotation_so_far(&fight, now);
            actions.iter().filter(|a| a.kind == Burst).count()
        };
        assert_eq!((bursts(1600), bursts(8000)), (5, 4));
        fight.hits.insert(1, burst(32_000, SKIRK));
        assert_eq!(notation(&fight, &names, true), "Furina E Q > Skirk E 2Q");
        let at: Vec<i64> = rotation(&fight).iter().map(|a| a.at).collect();
        assert_eq!(at, [0, 9000, 12_000, 13_000, 30_000]);
    }

    #[test]
    fn only_bosses_resist_freezing() {
        let names = Names::load(Lang::English).unwrap();
        let line = |monster| {
            let mut fight = fight(&[]);
            let enemy = Entity {
                kind: Kind::Monster(monster),
                level: Some(100),
                hp: None,
                max_hp: None,
                resists: None,
            };
            fight.enemies.insert(1, enemy);
            fight.hits.push(hit(0, Source::Unattributed, Origin::Other));
            target(&fight, &names)
        };
        // All-Devouring Narwhal, then a slime.
        assert!(line(29090101).contains(" freeze_resist=1 "));
        assert!(line(20011001).contains(" freeze_resist=0 "));
    }

    #[test]
    fn copies_the_resistances_read_in_the_game() {
        let names = Names::load(Lang::English).unwrap();
        let line = |resists| {
            let mut fight = fight(&[]);
            // The table says 30% Physical, the game says otherwise.
            let enemy = Entity {
                kind: Kind::Monster(84102022),
                level: Some(100),
                hp: None,
                max_hp: None,
                resists,
            };
            fight.enemies.insert(1, enemy);
            fight.hits.push(hit(0, Source::Unattributed, Origin::Other));
            target(&fight, &names)
        };
        let read = line(Some([-0.2, 0.1, 0.5, 0.15, 0.25, 0.7, 0.3, 0.0]));
        let expected = "target lvl=100 physical=-0.2 pyro=0.1 hydro=0.5 dendro=0.15 \
                        electro=0.25 cryo=0.7 anemo=0.3 geo=0 ";
        assert!(read.starts_with(expected), "{read}");
        assert!(line(None).starts_with("target lvl=100 physical=0.3 pyro=0.1 "));
    }

    #[test]
    fn writes_names_the_way_gcsim_expects() {
        let names = Names::load(Lang::English).unwrap();
        assert!(KNOWN.characters.contains(&key(&names.avatar(SKIRK))));
        assert_eq!(key("Mistsplitter Reforged"), "mistsplitterreforged");
        assert_eq!((max_level(80, 5), max_level(90, 6)), (80, 90));
        assert_eq!(max_level(95, 6), 95);
    }
}
