//! What other tools receive over the WebSocket, see `docs/websocket.md`.

mod account;
mod events;
mod gear;
#[cfg(test)]
pub mod tests;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread;
use std::time::Duration;

use aaru_core::capture::decoder::Decoded;
use aaru_core::combat::history::Summary;
use aaru_core::combat::{Count, Fight, Kind, Source, fight_store};
use aaru_core::export::{fight_file, good};
use aaru_core::local::access::Access;
use aaru_core::local::access::identity::Master;
use aaru_core::local::server;
use aaru_core::local::server::{Ask, Library, Packets, Server};
use aaru_core::names::Names;
use aaru_core::online::secret;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use self::events::{Follower, Gains, Numbers, Words};
use crate::engine::{Model, Status, lock};
use crate::view::ENGLISH_NAMES;
use crate::{accounts, folders};

/// Its name among the secrets kept by the system.
const MASTER: &str = "tools-identity";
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
    /// Empty until the tools are on for the first time.
    pub key: String,
    /// They are on without the player having chosen it yet.
    pub by_default: bool,
    /// Lets tools in without the key, web pages excepted.
    pub keyless: bool,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            on: true,
            packets: false,
            port: 22780,
            key: String::new(),
            by_default: false,
            keyless: false,
        }
    }
}

impl Tools {
    pub fn off() -> Self {
        Self {
            on: false,
            ..Self::default()
        }
    }

    /// True if they had none and needed it.
    pub fn make_key(&mut self) -> anyhow::Result<bool> {
        let missing = self.on && self.key.is_empty();
        if missing {
            self.key = server::new_key()?;
        }
        Ok(missing)
    }

    pub fn address(&self) -> String {
        server::address(self.port, (!self.keyless).then_some(self.key.as_str()))
    }

    /// To ask for this path over HTTP.
    pub fn http_address(&self, path: &str) -> String {
        let key = (!self.keyless).then_some(self.key.as_str());
        server::http_address(self.port, key, path)
    }

    fn start(&self, library: Library, access: Arc<Access>) -> Result<Option<Arc<Server>>, String> {
        // Without a key, anyone could come in.
        if !self.on || self.key.is_empty() {
            return Ok(None);
        }
        let server = Server::start(
            self.port,
            &self.key,
            self.keyless,
            self.packets,
            library,
            access,
        );
        match server {
            Ok(server) => Ok(Some(Arc::new(server))),
            Err(e) => Err(format!("{e:#}")),
        }
    }
}

/// The secret behind what Aaru proves to tools, made the first time that it is needed.
fn master() -> Option<Master> {
    let folder = folders::data("")?;
    let kept = secret::read(MASTER, &folder).and_then(|text| Master::from_text(&text).ok());
    kept.or_else(|| {
        let made = Master::new().and_then(|master| {
            secret::write(MASTER, &folder, &master.to_text())?;
            Ok(master)
        });
        made.inspect_err(|e| eprintln!("no identity for the tools: {e:#}"))
            .ok()
    })
}

pub fn forget_identity(folder: &Path) -> anyhow::Result<()> {
    secret::delete(MASTER, folder)
}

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
    /// The tools that the player let in, and those that ask.
    pub access: Arc<Access>,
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
    pub fn packet(&mut self, decoded: &Decoded) {
        self.packets.send(self.server.as_deref(), decoded);
    }

    pub fn is_connected(&self, tool: &str) -> bool {
        let server = self.server.as_ref();
        server.is_some_and(|server| server.is_connected(tool))
    }

    /// Takes the access back from this tool, known by its hash.
    pub fn revoke(&self, tool: &str) {
        self.access.revoke(tool);
        if let Some(server) = &self.server {
            server.disconnect(tool);
        }
    }

    pub fn clients(&self) -> usize {
        self.server.as_ref().map_or(0, |server| server.clients())
    }

    pub fn passed(&self, kinds: &[&'static str]) -> Vec<&Passed> {
        let kinds = kinds.iter().filter_map(|kind| self.passed.get(kind));
        let mut passed: Vec<&Passed> = kinds.flatten().collect();
        passed.sort_by_key(|p| std::cmp::Reverse(p.number));
        passed.truncate(REMEMBERED);
        passed
    }

    fn remember(&mut self, kind: &'static str, mut message: Value) {
        // Thousands of lines, already seen one by one.
        if let Some(events) = message.pointer_mut("/log/events") {
            *events = json!("…");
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

/// Reads the tools that the player let in.
pub fn open(model: &Mutex<Model>) {
    let mut model = lock(model);
    if model.persistent {
        model.tools.access = Arc::new(Access::open(
            folders::config("tools.toml"),
            Box::new(master),
        ));
    }
}

pub fn apply(model: &Arc<Mutex<Model>>, tools: &Tools) {
    // Unlocked meanwhile: stopping waits for a thread.
    let (old, access) = {
        let running = &mut lock(model).tools;
        (running.server.take(), running.access.clone())
    };
    if let Some(old) = old {
        old.stop();
    }
    if !tools.on {
        access.forget_requests();
    }
    let started = tools.start(library(Arc::downgrade(model)), access);
    let mut model = lock(model);
    let running = &mut model.tools;
    running.generation += 1;
    running.error = started.as_ref().err().cloned();
    running.server = started.ok().flatten();
    model.touch();
}

/// Answers what the tools ask over HTTP.
fn library(model: Weak<Mutex<Model>>) -> Library {
    let words = Mutex::new(None);
    Box::new(move |ask| {
        let model = model.upgrade()?;
        let named = |list: fn(&Model, &Words) -> Option<Value>| {
            let mut words = words.lock().unwrap_or_else(PoisonError::into_inner);
            let model = lock(&model);
            Some(list(&model, Words::of(model.lang(), &mut words)?)?.to_string())
        };
        match ask {
            Ask::Fights { limit, before } => Some(fights(&model, limit, before).to_string()),
            Ask::Fight(at) => past_fight(&model, at),
            Ask::Wishes { limit, before } => {
                Some(account::wishes(&lock(&model), limit, before).to_string())
            }
            Ask::Characters => Some(account::characters(&lock(&model))?.to_string()),
            Ask::Items => Some(account::items_held(&lock(&model))?.to_string()),
            Ask::Achievements => named(account::achievements),
            Ask::Exploration => named(account::exploration),
        }
    })
}

/// Finished fights, newest first, with their totals.
fn fights(model: &Mutex<Model>, limit: usize, before: Option<i64>) -> Value {
    let model = lock(model);
    let saved = accounts::file(model.uid, accounts::FIGHTS);
    let saved = saved.map_or_else(BTreeSet::new, |folder| fight_store::list(&folder));
    let kept = model.kept().rev();
    let kept = kept.filter(|f| before.is_none_or(|before| f.at < before));
    let fights = kept.take(limit).map(|fight| {
        let whole = saved.contains(&fight.at) || model.fight(fight.at).is_some();
        summary(fight, whole, &model.names)
    });
    json!({ "fights": fights.collect::<Vec<_>>() })
}

const ON_TIMER: Count = Count {
    shields: false,
    timer: true,
};

/// A DPS test of the Miliastra Wonderland, as the game counts it.
fn on_timer(seconds: f64, damage: f64, dps: f64) -> Value {
    json!({ "seconds": seconds, "damage": damage, "dps": dps })
}

fn summary(fight: &Summary, whole: bool, names: &Names) -> Value {
    let tally = fight.tally(Count::default());
    let timer = fight.tally(ON_TIMER);
    let characters = tally.characters.iter().map(|part| {
        let mut entry = character(part.avatar, names);
        entry["damage"] = json!(part.damage);
        entry["dps"] = json!(part.damage / tally.seconds.max(1.0));
        entry["hits"] = json!(part.hits);
        entry["crits"] = json!(part.crits);
        entry["best"] = json!(part.best);
        entry
    });
    let enemies = fight.enemies.iter();
    let enemies =
        enemies.map(|(id, count)| json!({ "id": id, "name": names.monster(*id), "count": count }));
    json!({
        "started": fight.at,
        "mode": fight.endgame.map(fight_file::mode),
        "seconds": tally.seconds,
        "damage": tally.total,
        "dps": tally.dps(),
        "timer": timer.timed.then(|| on_timer(timer.seconds, timer.total, timer.dps())),
        "characters": characters.collect::<Vec<_>>(),
        "enemies": enemies.collect::<Vec<_>>(),
        "whole": whole,
    })
}

/// In the format of `fight_file`. Not one that the player deleted.
fn past_fight(model: &Mutex<Model>, at: i64) -> Option<String> {
    let (fight, folder) = {
        let model = lock(model);
        if model.marks.is_deleted(at) {
            return None;
        }
        let folder = accounts::file(model.uid, accounts::FIGHTS);
        (model.fight(at).cloned(), folder)
    };
    let fight = fight.or_else(|| fight_store::load(&folder?, at).ok())?;
    log(&fight)
}

/// Without the gear, which could identify the player.
fn log(fight: &Fight) -> Option<String> {
    fight_file::export(fight, &ENGLISH_NAMES, false).ok()?
}

/// The examples of the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Request {
    #[default]
    Fights,
    Whole,
    Fight,
    State,
    Characters,
    Items,
    Wishes,
    Achievements,
    Exploration,
    About,
}

impl Request {
    pub const ALL: [Self; 10] = [
        Self::Fights,
        Self::Whole,
        Self::Fight,
        Self::State,
        Self::Characters,
        Self::Items,
        Self::Wishes,
        Self::Achievements,
        Self::Exploration,
        Self::About,
    ];

    /// `last`: a fight that can be asked whole.
    pub fn path(self, last: Option<i64>) -> String {
        match self {
            Self::Fights => "/fights?limit=10".into(),
            Self::Whole => match last {
                Some(started) => format!("/fights/{started}"),
                None => "/fights/<started>".into(),
            },
            Self::Fight => "/fight".into(),
            Self::State => "/state".into(),
            Self::Characters => "/characters".into(),
            Self::Items => "/items".into(),
            Self::Wishes => "/wishes?limit=10".into(),
            Self::Achievements => "/achievements".into(),
            Self::Exploration => "/exploration".into(),
            Self::About => "/".into(),
        }
    }
}

/// What a tool gets over HTTP for this path.
pub fn ask(model: &Mutex<Model>, path: &str) -> Option<String> {
    // Unlocked first: the answer may need the model.
    let server = lock(model).tools.server.clone();
    server?.ask(path)
}

/// The last fight whose details are still there.
pub fn last_whole(model: &Mutex<Model>) -> Option<i64> {
    let list = fights(model, 50, None);
    let whole = list["fights"]
        .as_array()?
        .iter()
        .find(|f| f["whole"] == true);
    whole?["started"].as_i64()
}

/// A message as the tools got it, with what `remember` left out.
pub fn whole(model: &Mutex<Model>, message: &Value) -> String {
    let at = message["started"].as_i64();
    let at = at.filter(|_| message["type"] == "fight_end");
    let log = at.and_then(|at| past_fight(model, at));
    let log = log.and_then(|log| serde_json::from_str::<Value>(&log).ok());
    let mut message = message.clone();
    if let Some(log) = log {
        message["log"] = log;
    }
    format!("{message:#}")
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

#[derive(Default)]
struct Watch {
    /// Generation of the server and version of the model.
    seen: Option<(u64, u64)>,
    finished: Option<(u64, i64, i64)>,
    clients: usize,
    access: u64,
    follower: Follower,
    gains: Gains,
    words: Option<Words>,
}

impl Watch {
    fn look(&mut self, shared: &Mutex<Model>) {
        let mut model = lock(shared);
        let access = model.tools.access.version();
        if std::mem::replace(&mut self.access, access) != access {
            model.touch();
        }
        let Some(server) = model.tools.server.clone() else {
            return;
        };
        let clients = server.clients();
        if std::mem::replace(&mut self.clients, clients) != clients {
            // For the settings page.
            model.touch();
        }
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

        let state = state(&model);
        let fights = &model.combat.fights;
        let mut events = self.follower.look(
            fights.iter(),
            (&model.names, lang),
            Local::now().timestamp_millis(),
        );
        if let Some(words) = Words::of(lang, &mut self.words) {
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
    let timer = fight.tally(ON_TIMER);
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
            "max_hp": fight.max_hp(*entity),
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
        "timer": timer.timed().then(|| on_timer(timer.seconds(), timer.total(), timer.dps())),
        "absorbed": fight.total_absorbed(),
        "characters": characters,
        "enemies": enemies,
    }))
}

fn fight_end(fight: &Fight) -> Option<Value> {
    Some(json!({
        "type": "fight_end",
        "started": fight.started()?,
        "log": serde_json::from_str::<Value>(&log(fight)?).ok()?,
    }))
}
