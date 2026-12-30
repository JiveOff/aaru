//! What other tools receive over the WebSocket, see `docs/websocket.md`.

mod events;

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use aaru_core::capture::decoder::Decoded;
use aaru_core::combat::{Fight, Kind, Source};
use aaru_core::export::fight_file;
use aaru_core::export::good;
use aaru_core::local::server::{self, Packets, Server};
use aaru_core::names::Names;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use self::events::{Follower, Gains, Numbers, Words};
use crate::engine::{Model, Status, lock};
use crate::view::ENGLISH_NAMES;

const LOOK_EVERY: Duration = Duration::from_millis(200);
/// Messages kept of each type, to show them in the settings.
const REMEMBERED: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    pub on: bool,
    /// Also gives the game's packets to those who ask. Ignored outside debug builds.
    pub packets: bool,
    pub port: u16,
    /// Empty until the first use.
    pub key: String,
    /// Lets tools in without the key, web pages excepted.
    pub keyless: bool,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            on: false,
            packets: false,
            port: 22780,
            key: String::new(),
            keyless: false,
        }
    }
}

impl Tools {
    pub fn address(&self) -> String {
        server::address(self.port, (!self.keyless).then_some(self.key.as_str()))
    }

    fn start(&self) -> Result<Option<Arc<Server>>, String> {
        // Without a key, anyone could come in.
        if !self.on || self.key.is_empty() {
            return Ok(None);
        }
        match Server::start(self.port, &self.key, self.keyless, self.packets) {
            Ok(server) => Ok(Some(Arc::new(server))),
            Err(e) => Err(format!("{e:#}")),
        }
    }
}

/// A message that went out, or would have if a tool had asked for it.
#[derive(Clone)]
pub struct Passed {
    /// Goes up with each message.
    pub number: u64,
    pub at: DateTime<Local>,
    pub kind: &'static str,
    pub message: Value,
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
    /// The last messages of each type, oldest first.
    passed: BTreeMap<&'static str, VecDeque<Passed>>,
    count: u64,
}

impl Running {
    /// Call for everything the game sends or receives.
    pub fn packet(&mut self, decoded: &Decoded) {
        self.packets.send(self.server.as_deref(), decoded);
    }

    /// How many tools are connected.
    pub fn clients(&self) -> usize {
        self.server.as_ref().map_or(0, |server| server.clients())
    }

    /// The last messages of these types, latest first.
    pub fn passed(&self, kinds: &[&'static str]) -> Vec<&Passed> {
        let kinds = kinds.iter().filter_map(|kind| self.passed.get(kind));
        let mut passed: Vec<&Passed> = kinds.flatten().collect();
        passed.sort_by_key(|p| std::cmp::Reverse(p.number));
        passed.truncate(REMEMBERED);
        passed
    }

    fn remember(&mut self, kind: &'static str, mut message: Value) {
        // Thousands of lines, already seen one by one.
        if let Some(log) = message.get_mut("log") {
            *log = json!("…");
        }
        self.count += 1;
        let number = self.count;
        let at = Local::now();
        let latest = self.passed.entry(kind).or_default();
        // The same fight, a moment later.
        let again = |last: &Passed| {
            kind == "fight"
                && last.number + 1 == number
                && last.message["started"] == message["started"]
        };
        if latest.back().is_some_and(again) {
            latest.pop_back();
        } else if latest.len() == REMEMBERED {
            latest.pop_front();
        }
        latest.push_back(Passed {
            number,
            at,
            kind,
            message,
        });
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
        let mut watch = Watch::default();
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(LOOK_EVERY);
            watch.look(&model);
        }
    });
}

/// What the tools have been told.
#[derive(Default)]
struct Watch {
    /// Generation of the server and version of the model.
    seen: Option<(u64, u64)>,
    finished: Option<(u64, i64, i64)>,
    follower: Follower,
    gains: Gains,
    words: Option<Words>,
}

impl Watch {
    fn look(&mut self, shared: &Mutex<Model>) {
        let model = lock(shared);
        let Some(server) = model.tools.server.clone() else {
            return;
        };
        let generation = model.tools.generation;
        let now = (generation, model.version);
        let seen = self.seen.replace(now);
        if seen == Some(now) && !self.follower.waiting {
            return;
        }
        // What happened before the server started is not told.
        let started = seen.is_none_or(|(before, _)| before != generation);
        if started {
            (self.follower, self.gains) = Default::default();
        }
        let lang = model.lang();
        if self.words.as_ref().is_none_or(|words| words.lang != lang) {
            self.words = Words::load(lang).ok();
        }

        let state = state(&model);
        let fights = &model.combat.fights;
        let mut events = self.follower.look(
            fights.iter(),
            (&model.names, lang),
            Local::now().timestamp_millis(),
        );
        if let Some(words) = &self.words {
            events.extend(self.gains.look(&model, words));
        }
        if started {
            events.clear();
        }
        let over = model.live_fight().is_none();
        let numbers = &mut self.follower.numbers;
        let current = fights.back();
        let current = current.and_then(|f| fight(f, over, &model.names, numbers));
        // A fight may resume after its end, and then ends again.
        let end = fights.iter().rev().skip(usize::from(!over)).find_map(|f| {
            let end = (generation, f.started()?, f.last_at()?);
            Some((end, f))
        });
        let end = end.filter(|(end, _)| self.finished.replace(*end) != Some(*end));
        let end = end.map(|(_, fight)| fight.clone());
        drop(model);

        let mut passed = Vec::new();
        for (kind, event) in events {
            server.tell(kind, event.to_string());
            passed.push((kind, event));
        }
        let end = end.and_then(|fight| fight_end(&fight));
        let states = [
            ("state", Some(state)),
            ("fight", current),
            ("fight_end", end),
        ];
        for (kind, message) in states {
            if let Some(message) = message
                && server.publish(kind, message.to_string())
            {
                passed.push((kind, message));
            }
        }
        if !passed.is_empty() {
            let mut model = lock(shared);
            for (kind, message) in passed {
                model.tools.remember(kind, message);
            }
            // For the settings page. Nothing new will come out of the next look.
            model.touch();
        }
    }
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
        Status::Incomplete => "incomplete",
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
fn fight(fight: &Fight, over: bool, names: &Names, numbers: &mut Numbers) -> Option<Value> {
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
    let enemies = fight.enemies.iter().filter_map(|(entity, enemy)| {
        let Kind::Monster(id) = enemy.kind else {
            return None;
        };
        Some(json!({
            "number": numbers.of(*entity),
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
pub mod tests {
    use aaru_core::combat::buffs::{Buff, Stat};
    use aaru_core::combat::endgame::{Endgame, Stygian};
    use aaru_core::combat::origins::{self, Origin};
    use aaru_core::combat::reactions::Reaction;
    use aaru_core::combat::{
        Applied, Cast, Cause, Distance, Element, Entity, Gait, Gauge, Hit, Motion, Move, Stop,
        Timer, Triggered, Vital,
    };
    use aaru_core::lang::Lang;
    use aaru_core::local::protobuf;
    use aaru_core::map::tracker::Shown;

    use super::events::tests::every_event;
    use super::*;
    use crate::settings::Settings;

    pub const AVATAR: u64 = 10_000_089;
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
            boost: Some(Reaction::Vaporize),
            on_cryo: true,
            event: None,
        }
    }

    const RUN: Motion = Motion {
        at: 1_001_200,
        avatar: AVATAR,
        gait: Gait::Run,
    };

    /// With as many fields as possible.
    pub fn a_fight() -> Fight {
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
        let vital = |entity, gauge, value| Vital {
            at: 1_000_000,
            entity,
            gauge,
            value,
            max: Some(value),
            change: Some(1.5),
            cause: Some(Cause::Particle(Some(Element::Cryo))),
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
            motions: vec![RUN],
            reactions: vec![
                triggered(Reaction::StellarConduct),
                triggered(Reaction::Unknown(90)),
            ],
            applications: vec![Applied {
                at: 1_002_500,
                source: own,
                target: 2,
                element: Element::Hydro,
            }],
            buffs: vec![Buff {
                at: 1_001_000,
                end: Some(1_006_000),
                target: 2,
                number: 3,
                source: own,
                effect: Some(origins::hash("Ability_Fischl_Skill_E_CrowQueen")),
                step: 12,
                stats: vec![
                    (Stat::ElementResist(Element::Electro), Some(-0.25)),
                    (Stat::AtkRatio, None),
                ],
                bonus: None,
                lasts: None,
            }],
            own: [(1, AVATAR)].into(),
            field: vec![(999_500, 1)],
            vitals: vec![
                vital(1, Gauge::Hp, 20_000.0),
                vital(1, Gauge::Energy, 60.0),
                vital(1, Gauge::Special, 12.5),
                vital(2, Gauge::Hp, 4_000_000.0),
            ],
            timer: Some(Timer {
                start: 999_000,
                stop: Some(Stop {
                    elapsed: 5_500,
                    last_hit: 1_004_000,
                }),
                now: None,
            }),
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
            fight(&a_fight(), true, &names, &mut Numbers::default()).unwrap(),
            fight_end(&a_fight()).unwrap(),
        ];
        for message in messages.into_iter().chain(every_event(&names)) {
            let bytes = protobuf::encode(&message.to_string(), true).unwrap();
            assert_eq!(protobuf::decode(&bytes).unwrap(), without_nulls(message));
        }
    }
}
