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
    let absorbed = fight.absorbed_shares();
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
        let shield = absorbed.iter().find(|s| s.source == share.source);
        entry["absorbed"] = json!(shield.map_or(0.0, |s| s.damage));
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
        "absorbed": fight.total_absorbed(),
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

#[cfg(test)]
mod tests {
    use aaru_core::combat::{Cast, Distance, Element, Entity, Hit, Move, Triggered};
    use aaru_core::endgame::{Endgame, Stygian};
    use aaru_core::lang::Lang;
    use aaru_core::origins::Origin;
    use aaru_core::protobuf;
    use aaru_core::reactions::Reaction;
    use aaru_core::tracker::Shown;

    use super::*;
    use crate::settings::Settings;

    const AVATAR: u64 = 10_000_089;
    const MONSTER: u64 = 20_011_001;

    fn hit(at: i64, source: Source, target: u64) -> Hit {
        Hit {
            at,
            attacker: 1,
            owner: 1,
            source,
            indirect: true,
            target,
            damage: 1234.5,
            crit: true,
            element: Element::Hydro,
            origin: Origin::Skill,
            ability: Some(4_294_967_295),
            gadget: Some(41_089_001),
        }
    }

    /// With as many fields as possible.
    fn a_fight() -> Fight {
        let own = Source::Avatar {
            entity: 1,
            avatar: AVATAR,
            team: true,
        };
        let enemy = Entity {
            kind: Kind::Monster(MONSTER),
            level: Some(100),
            hp: Some(12.5),
            max_hp: Some(4_000_000.),
            resists: Some([0.1; 8]),
        };
        let cast = |kind| Cast {
            at: 999_000,
            avatar: AVATAR,
            kind,
            paid: false,
            skill: Some(10_892),
            held: false,
        };
        let triggered = |reaction| Triggered {
            at: 1_003_000,
            source: own,
            target: 2,
            reaction,
        };
        Fight {
            hits: vec![
                hit(1_000_000, own, 2),
                hit(1_004_000, Source::Unattributed, 2),
            ],
            absorbed: vec![hit(1_001_500, own, 2)],
            taken: vec![hit(1_002_000, Source::Monster(MONSTER), 1)],
            enemies: [(2, enemy)].into(),
            endgame: Some(Endgame::Abyss {
                floor: 12,
                chamber: 3,
            }),
            team: vec![AVATAR],
            casts: vec![cast(Move::Skill), cast(Move::Normal(2))],
            distances: vec![Distance {
                at: 1_001_000,
                avatar: AVATAR,
                meters: 2.5,
            }],
            reactions: vec![
                triggered(Reaction::StellarConduct),
                triggered(Reaction::Unknown(90)),
            ],
            own: [(1, AVATAR)].into(),
            ..Fight::default()
        }
    }

    fn without_nulls(json: Value) -> Value {
        match json {
            Value::Object(fields) => {
                let known = fields.into_iter().filter(|(_, value)| !value.is_null());
                known.map(|(k, v)| (k, without_nulls(v))).collect()
            }
            Value::Array(items) => items.into_iter().map(without_nulls).collect(),
            other => other,
        }
    }

    /// If this fails after adding a field, add it to `docs/aaru.proto` and to
    /// `docs/websocket.md`.
    #[test]
    fn every_message_is_the_same_in_protobuf() {
        let mut model = Model::new(&Settings::default()).unwrap();
        let names = Names::load(Lang::English).unwrap();
        let empty = state(&model);
        model.since = Some(1_798_390_861);
        model.place = Some(Shown {
            details: "Liyue".into(),
            state: Some("Qingce Village".into()),
            image: None,
            area: Some(5),
        });
        model.combat.on_field = Some(AVATAR);
        model.combat.endgame = Some(Endgame::Stygian(Some(Stygian {
            difficulty: Some(5),
            battle: Some(2),
            boss: 1,
        })));
        let mut full = state(&model);
        full["team"] = json!([character(AVATAR, &names)]);
        let messages = [
            empty,
            full,
            fight(&a_fight(), true, &names).unwrap(),
            fight_end(&a_fight()).unwrap(),
        ];
        for message in messages {
            let bytes = protobuf::encode(&message.to_string(), true).unwrap();
            assert_eq!(protobuf::decode(&bytes).unwrap(), without_nulls(message));
        }
    }
}
