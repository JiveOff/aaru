//! The rotation in the notation of players: N2C, E, Q.

use super::rotation::{Action, rotation, rotation_so_far, rotation_start};
use crate::combat::{Fight, Move};
use crate::names::Names;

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
            if action.by_attack
                && let Some(last) = words.last_mut().filter(|last| *last == "E")
            {
                last.push_str(&word);
                open = false;
                continue;
            }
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

pub(super) fn turns_words(actions: &[Action], walks: bool) -> Vec<String> {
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

/// "N3", "E", "hE", "N3W"… "N" alone for a skill used with the attack button: "EN".
pub fn word(action: &Action, walks: bool) -> String {
    let mut word = match action.kind {
        Move::Normal(steps) => format!("N{steps}"),
        Move::Skill if action.held => "hE".into(),
        Move::Skill if action.by_attack => "N".into(),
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
