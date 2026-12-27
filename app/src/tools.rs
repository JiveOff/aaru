//! What other tools receive over the WebSocket, see `docs/websocket.md`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use aaru_core::combat::{Fight, Kind, Source};
use aaru_core::decoder::Decoded;
use aaru_core::names::Names;
use aaru_core::server::{self, Packets, Server};
use aaru_core::{fight_file, good};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::{Model, Status, lock};
use crate::view::ENGLISH_NAMES;

const LOOK_EVERY: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    pub on: bool,
    /// Also gives the game's packets to those who ask. Ignored outside debug builds.
    pub packets: bool,
    pub port: u16,
    /// Empty until the first use.
    pub key: String,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            on: false,
            packets: false,
            port: 22780,
            key: String::new(),
        }
    }
}

impl Tools {
    pub fn address(&self) -> String {
        server::address(self.port, &self.key)
    }

    fn start(&self) -> Result<Option<Arc<Server>>, String> {
        // Without a key, anyone could come in.
        if !self.on || self.key.is_empty() {
            return Ok(None);
        }
        match Server::start(self.port, &self.key, self.packets) {
            Ok(server) => Ok(Some(Arc::new(server))),
            Err(e) => Err(format!("{e:#}")),
        }
    }
}

/// The server in use.
#[derive(Default)]
pub struct Running {
    server: Option<Arc<Server>>,
    /// Why it could not start.
    pub error: Option<String>,
    packets: Packets,
    /// Changes with the server.
    generation: u64,
}

impl Running {
    /// Call for everything the game sends or receives.
    pub fn packet(&mut self, decoded: &Decoded) {
        self.packets.send(self.server.as_deref(), decoded);
    }
}

/// Starts, stops or restarts the server.
pub fn apply(model: &Mutex<Model>, tools: &Tools) {
    // Unlocked meanwhile: stopping waits for a thread.
    let old = lock(model).tools.server.take();
    if let Some(old) = old {
        old.stop();
    }
    let started = tools.start();
    let mut model = lock(model);
    let running = &mut model.tools;
    running.generation += 1;
    running.error = started.as_ref().err().cloned();
    running.server = started.ok().flatten();
    model.touch();
}

/// Publishes what changes, until `stop` becomes true.
pub fn spawn(model: Arc<Mutex<Model>>, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut seen = None;
        let mut finished = None;
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(LOOK_EVERY);
            let model = lock(&model);
            let Some(server) = model.tools.server.clone() else {
                continue;
            };
            let now = (model.tools.generation, model.version);
            if seen.replace(now) == Some(now) {
                continue;
            }
            let state = state(&model);
            let fights = &model.combat.fights;
            let over = model.live_fight().is_none();
            let current = fights.back().and_then(|f| fight(f, over, &model.names));
            // A fight may resume after its end, and then ends again.
            let end = fights.iter().rev().skip(usize::from(!over)).find_map(|f| {
                let end = (model.tools.generation, f.started()?, f.last_at()?);
                Some((end, f))
            });
            let end = end.filter(|(end, _)| finished.replace(*end) != Some(*end));
            let end = end.map(|(_, fight)| fight.clone());
            drop(model);

            server.publish("state", state.to_string());
            if let Some(fight) = current {
                server.publish("fight", fight.to_string());
            }
            if let Some(end) = end.and_then(|fight| fight_end(&fight)) {
                server.publish("fight_end", end.to_string());
            }
        }
    });
}

fn state(model: &Model) -> Value {
    let status = match model.status {
        Status::Starting => "starting",
        Status::Waiting => "waiting",
        Status::Opened => "opened",
        Status::Connecting => "connecting",
        Status::Playing => "playing",
        Status::LoginMissed => "login_missed",
        Status::KeyLost => "key_lost",
        Status::Replay => "replay",
        Status::Failed(_) => "failed",
    };
    let team = model.combat.team_avatars();
    let team: Vec<Value> = team.iter().map(|a| character(*a, &model.names)).collect();
    json!({
        "type": "state",
        "status": status,
        "since": model.since,
        "place": model.place.as_ref().map(|place| json!({
            "name": place.details,
            "area": place.state,
        })),
        "mode": model.combat.endgame.map(fight_file::mode),
        "team": team,
        "on_field": model.combat.on_field.map(|a| character(a, &model.names)),
    })
}

fn character(avatar: u64, names: &Names) -> Value {
    json!({
        "id": avatar,
        "key": good::character(avatar, &ENGLISH_NAMES),
        "name": names.avatar(avatar),
    })
}

/// `None` until an enemy is hit.
fn fight(fight: &Fight, over: bool, names: &Names) -> Option<Value> {
    let started = fight.started()?;
    let characters = fight.shares().into_iter().filter_map(|share| {
        let Source::Avatar { avatar, team, .. } = share.source else {
            return None;
        };
        let mut entry = character(avatar, names);
        entry["ally"] = json!(!team);
        entry["damage"] = json!(share.damage);
        entry["dps"] = json!(share.damage / fight.seconds());
        entry["hits"] = json!(share.hits);
        entry["crits"] = json!(share.crits);
        entry["best"] = json!(share.best);
        Some(entry)
    });
    let characters: Vec<Value> = characters.collect();
    let enemies = fight.enemies.values().filter_map(|enemy| {
        let Kind::Monster(id) = enemy.kind else {
            return None;
        };
        Some(json!({
            "id": id,
            "name": names.monster(id),
            "level": enemy.level,
            "hp": enemy.hp,
            "max_hp": enemy.max_hp,
            "resistances": enemy.resists.map(fight_file::resistances),
        }))
    });
    let enemies: Vec<Value> = enemies.collect();
    Some(json!({
        "type": "fight",
        "started": started,
        "over": over,
        "mode": fight.endgame.map(fight_file::mode),
        "seconds": fight.seconds(),
        "damage": fight.total(),
        "dps": fight.dps(),
        "characters": characters,
        "enemies": enemies,
    }))
}

fn fight_end(fight: &Fight) -> Option<Value> {
    // Without the gear, which could identify the player.
    let log = fight_file::export(fight, &ENGLISH_NAMES, false).ok()??;
    Some(json!({
        "type": "fight_end",
        "started": fight.started()?,
        "log": serde_json::from_str::<Value>(&log).ok()?,
    }))
}
