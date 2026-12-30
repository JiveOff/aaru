//! Export of a fight in the open `genshin-fight` format, see `docs/fight-format.md`.
//! Made to be shared: nothing in it may identify the player or their session.

mod event;
mod states;

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::{Local, TimeZone};
use serde_json::{Value, json};

pub use self::event::Change;
use self::event::{Event, Refs, Timed};
pub use self::states::change;
use self::states::{motion_state, state_events, timer_field};
use crate::account::gear;
use crate::combat::buffs::Only;
use crate::combat::endgame::Endgame;
use crate::combat::reactions::Reaction;
use crate::combat::{Element, Fight, Kind, Move, Special, buffs};
use crate::export::good;
use crate::names::Names;
use crate::protocol;

const VERSION: u32 = 1;

/// `None` if the fight has no hit on an enemy. `names` must be in English.
#[expect(clippy::too_many_lines, reason = "older than the limit")]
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
    for cast in &fight.casts {
        let by = refs.avatar(cast.avatar);
        let press = |action| Event::Press {
            by: by.clone(),
            action,
            skill: cast.skill,
            // Otherwise it may be a tap, or a hold that cannot be told.
            held: cast.held.then_some(true),
        };
        let step = |action, step| Event::Move {
            by: by.clone(),
            action,
            step,
        };
        let event = match cast.kind {
            Move::Press => press("attack"),
            Move::Skill => press("skill"),
            Move::Burst => press("burst"),
            Move::Normal(n) => step("normal", Some(n)),
            Move::Charged => step("charged", None),
            Move::Plunge => step("plunge", None),
            Move::Dash => step("dash", None),
            Move::Jump => step("jump", None),
        };
        add(cast.at, event);
    }
    let mut last = None;
    for distance in fight.distances.iter().filter(|d| d.at <= end) {
        // To 10 cm: every small step would be a line otherwise.
        let decimetres = (f64::from(distance.meters) * 10.0).round();
        if last.replace((distance.avatar, decimetres)) != Some((distance.avatar, decimetres)) {
            let by = refs.avatar(distance.avatar);
            let meters = decimetres / 10.0;
            add(distance.at, Event::Distance { by, meters });
        }
    }
    for motion in fight.motions.iter().filter(|m| m.at <= end) {
        let by = refs.avatar(motion.avatar);
        let state = motion_state(motion.gait);
        add(motion.at, Event::Motion { by, state });
    }
    let hits = fight.hits.iter().chain(&fight.self_inflicted);
    for hit in hits.chain(&fight.taken) {
        if let Some(blow) = refs.blow(hit) {
            add(hit.at, Event::Hit(blow));
        }
    }
    for hit in &fight.absorbed {
        if let Some(blow) = refs.blow(hit) {
            add(hit.at, Event::Absorbed(blow));
        }
    }
    for triggered in &fight.reactions {
        let event = Event::Reaction {
            from: refs.character(triggered.source),
            to: refs.target(triggered.target),
            reaction: triggered.reaction.key(),
            reaction_id: match triggered.reaction {
                Reaction::Unknown(id) => Some(id),
                _ => None,
            },
        };
        add(triggered.at, event);
    }
    state_events(fight, &mut refs, start, end, &mut add);
    for buff in fight.buffs.iter().filter(|b| b.at <= end) {
        let Some(to) = refs.target(buff.target) else {
            continue;
        };
        let ability = buff.ability();
        let until = [buff.end, fight.used_up(buff)].into_iter().flatten().min();
        let (origin, origin_id) = buff.origin().map(origin).unzip();
        let event = Event::Buff {
            until: until.map(|at| at - start),
            from: refs.character(buff.source),
            to,
            origin,
            origin_id: origin_id.flatten(),
            ability,
            ability_hash: buff.effect.filter(|_| ability.is_none()),
            on_field: buff.bonus.and_then(|bonus| bonus.on_field),
            hits: buff.stacks().and_then(|stacks| stacks.count),
            stacks: buff.bonus.and_then(|bonus| bonus.level),
            on_cryo: buff.bonus.is_some_and(|bonus| bonus.on_cryo),
            only: buff.bonus.and_then(|bonus| bonus.only).map(Only::key),
            stats: buffs::sum(buff.stats.iter()).iter().map(change).collect(),
        };
        add(buff.at, event);
    }
    events.sort_by_key(|e| e.t);

    let team = refs.team.iter().enumerate().map(|(i, avatar)| {
        let mut member = json!({
            "ref": format!("c{}", i + 1),
            "id": avatar,
            "key": good::character(*avatar, names),
        });
        if let Some(special) = Special::of(*avatar) {
            member["special_energy"] = json!({ "name": special.key, "burst": special.needed });
        }
        member
    });
    let enemies = refs.enemies.iter().enumerate().map(|(i, (entity, id))| {
        let mut enemy = json!({ "ref": format!("e{}", i + 1), "id": id });
        if let Some(known) = fight.enemies.get(entity)
            && known.kind == Kind::Monster(*id)
        {
            if let Some(level) = known.level {
                enemy["level"] = json!(level);
            }
            if let Some(max) = known.max_hp {
                enemy["max_hp"] = json!(max);
            }
            if let Some(values) = known.resists {
                enemy["resistances"] = resistances(values);
            }
        }
        enemy
    });

    // The version the packet numbers were made for: they change with the game's.
    let (major, minor) = protocol::current().game;
    let mut head = vec![
        ("format", json!("genshin-fight")),
        ("version", json!(VERSION)),
        (
            "source",
            json!({ "app": "Aaru", "app_version": env!("CARGO_PKG_VERSION") }),
        ),
        ("game_version", json!(format!("{major}.{minor}"))),
    ];
    // The day only: the time would say when the player is online.
    if let Some(date) = Local.timestamp_millis_opt(start).single() {
        head.push(("date", json!(date.format("%Y-%m-%d").to_string())));
    }
    if let Some(mode) = fight.endgame.map(mode) {
        head.push(("mode", mode));
    }
    if let Some(timer) = fight.timer.and_then(|timer| timer_field(timer, start)) {
        head.push(("timer", timer));
    }
    head.push(("team", team.collect()));
    head.push(("enemies", enemies.collect()));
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

/// A file name that says what the fight was, such as
/// `2026-12-27-HydroSlime.fight.json`.
pub fn file_name(fight: &Fight, names: &Names) -> String {
    let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
    for enemy in fight.enemies.values() {
        if let Kind::Monster(id) = enemy.kind {
            *counts.entry(id).or_default() += 1;
        }
    }
    let date = fight
        .started()
        .and_then(|at| Local.timestamp_millis_opt(at).single())
        .map(|date| date.format("%Y-%m-%d-").to_string());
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
        Origin::Resonance => ("resonance", None),
        Origin::Reaction => ("reaction", None),
        Origin::Moonsign => ("moonsign", None),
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
