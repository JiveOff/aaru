//! What comes before the events: the game, the date, the mode, the team and the enemies.

use chrono::{Local, TimeZone};
use serde_json::{Value, json};

use super::event::Refs;
use super::states::timer_field;
use super::{mode, resistances};
use crate::combat::{Fight, Kind, Special};
use crate::export::good;
use crate::names::Names;
use crate::protocol;

const VERSION: u32 = 1;

pub(super) fn about(fight: &Fight, start: i64) -> Vec<(&'static str, Value)> {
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
    if fight.cooldowns.is_some() {
        head.push(("records", json!(["cooldown"])));
    }
    head
}

pub(super) fn team(refs: &Refs, names: &Names) -> Value {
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
    team.collect()
}

pub(super) fn enemies(refs: &Refs) -> Value {
    let enemies = refs.enemies.iter().enumerate().map(|(i, (entity, id))| {
        let mut enemy = json!({ "ref": format!("e{}", i + 1), "id": id });
        if let Some(known) = refs.fight.enemies.get(entity)
            && known.kind == Kind::Monster(*id)
        {
            if let Some(level) = known.level {
                enemy["level"] = json!(level);
            }
            if let Some(max) = refs.fight.max_hp(*entity) {
                enemy["max_hp"] = json!(max);
            }
            if let Some(values) = known.resists {
                enemy["resistances"] = resistances(values);
            }
        }
        enemy
    });
    enemies.collect()
}
