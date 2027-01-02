//! Export of a fight in the open `genshin-fight` format, see `docs/fight-format.md`.
//! Made to be shared: nothing in it may identify the player or their session.

mod event;
mod header;
mod moments;
mod states;

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::{Local, TimeZone};
use serde_json::{Value, json};

pub use self::event::Change;
use self::event::{Refs, Timed};
use self::header::{about, enemies, team};
use self::moments::{given_buffs, hits, moves, reactions};
pub use self::states::change;
use self::states::{positions, state_events};
use crate::account::gear;
use crate::combat::endgame::Endgame;
use crate::combat::{Element, Fight, Kind, Move, buffs};
use crate::export::good;
use crate::names::Names;

/// `None` if the fight has no hit on an enemy. `names` must be in English.
pub fn export(fight: &Fight, names: &Names, with_build: bool) -> Result<Option<String>> {
    let fight = &*fight.played();
    let (Some(start), Some(end)) = (fight.started(), fight.last_at()) else {
        return Ok(None);
    };
    let mut refs = Refs::new(fight);
    let mut events = Vec::new();
    let mut add = |at: i64, event| {
        events.push(Timed {
            t: at - start,
            event,
        });
    };
    moves(fight, &mut refs, end, &mut add);
    hits(fight, &mut refs, &mut add);
    reactions(fight, &mut refs, &mut add);
    state_events(fight, &mut refs, start, end, &mut add);
    given_buffs(fight, &mut refs, start, end, &mut add);
    positions(fight, &mut refs, end, &mut add);
    events.sort_by_key(|e| e.t);

    let mut head = about(fight, start);
    head.push(("team", team(&refs, names)));
    head.push(("enemies", enemies(&refs)));
    if let Some(gear) = fight.gear.as_ref().filter(|_| with_build)
        && !gear.characters.is_empty()
    {
        head.push(("build", good::object(gear, names)));
    }

    // One event per line: easy to read, to search and to compare.
    let mut out = String::from("{\n");
    for (name, value) in head {
        out += &format!("  \"{name}\": {value},\n");
    }
    let lines: Vec<String> = events
        .iter()
        .map(|e| Ok(format!("    {}", serde_json::to_string(e)?)))
        .collect::<Result<_>>()?;
    out += &format!("  \"events\": [\n{}\n  ]\n}}\n", lines.join(",\n"));
    Ok(Some(out))
}

/// A file name that says what the fight was and when it started, such as
/// `2026-12-27_21-04-59-HydroSlime.fight.json`.
pub fn file_name(fight: &Fight, names: &Names) -> String {
    let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
    for enemy in fight.enemies.values() {
        if let Kind::Monster(id) = enemy.kind {
            *counts.entry(id).or_default() += 1;
        }
    }
    let date = fight
        .started()
        .and_then(|at| Local.timestamp_millis_opt(at).earliest())
        .map(|date| date.format("%Y-%m-%d_%H-%M-%S-").to_string());
    let most = counts.into_iter().max_by_key(|(_, count)| *count);
    let enemy = most.map_or("fight".into(), |(id, _)| good::key(&names.monster(id)));
    format!("{}{enemy}.fight.json", date.unwrap_or_default())
}

/// The `origin` and `origin_id` fields of a buff.
pub fn origin(origin: buffs::Origin) -> (&'static str, Option<u64>) {
    use buffs::Origin;
    match origin {
        Origin::Attack => ("attack", None),
        Origin::Skill => ("skill", None),
        Origin::Burst => ("burst", None),
        Origin::Passive => ("passive", None),
        Origin::Constellation(rank) => ("constellation", Some(rank.into())),
        Origin::Weapon(id) => ("weapon", Some(id)),
        Origin::Set(id) => ("set", Some(id)),
        Origin::Benediction(id) => ("benediction", Some(id)),
        Origin::Resonance => ("resonance", None),
        Origin::Reaction => ("reaction", None),
        Origin::Moonsign => ("moonsign", None),
        Origin::LeyLine => ("ley_line", None),
    }
}

/// The `action` and `step` fields.
pub fn action(kind: Move) -> (&'static str, Option<u8>) {
    match kind {
        Move::Press => ("attack", None),
        Move::Skill => ("skill", None),
        Move::Burst => ("burst", None),
        Move::Normal(step) => ("normal", Some(step)),
        Move::Charged => ("charged", None),
        Move::Plunge => ("plunge", None),
        Move::Dash => ("dash", None),
        Move::Jump => ("jump", None),
    }
}

/// The `element` field of a hit.
pub fn element(element: Element) -> Option<&'static str> {
    match element {
        Element::Physical => Some("physical"),
        element => element.key(),
    }
}

/// The `resistances` field of an enemy.
pub fn resistances(values: [f32; 8]) -> Value {
    let named = gear::RESISTS.iter().zip(values).map(|(element, value)| {
        let value = (f64::from(value) * 1000.0).round() / 1000.0;
        (element.key().unwrap_or("physical").to_owned(), json!(value))
    });
    Value::Object(named.collect())
}

/// The `mode` field of the format.
pub fn mode(mode: Endgame) -> Value {
    match mode {
        Endgame::Abyss { floor, chamber } => {
            json!({ "type": "abyss", "floor": floor, "chamber": chamber })
        }
        Endgame::Theater => json!({ "type": "theater" }),
        Endgame::Wonderland => json!({ "type": "wonderland" }),
        Endgame::Stygian(at) => {
            let mut mode = json!({ "type": "stygian" });
            if let Some(difficulty) = at.and_then(|at| at.difficulty) {
                mode["difficulty"] = json!(difficulty);
            }
            if let Some(battle) = at.and_then(|at| at.battle) {
                mode["battle"] = json!(battle);
            }
            mode
        }
    }
}
