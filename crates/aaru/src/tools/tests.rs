use aaru_core::combat::buffs::{Buff, Stat};
use aaru_core::combat::endgame::{Endgame, Stygian};
use aaru_core::combat::origins::Origin;
use aaru_core::combat::reactions::Reaction;
use aaru_core::combat::{
    Applied, Cast, Cause, Distance, Element, Entity, Gait, Gauge, Heal, Hit, Motion, Move,
    Particle, Position, Shield, Stop, Timer, Triggered, Vital, origins,
};
use aaru_core::lang::Lang;
use aaru_core::local::protobuf;
use aaru_core::map::tracker::Shown;

use super::events::tests::{an_account, every_event, with_gains};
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
        direct: None,
        on_cryo: true,
        event: None,
        step: Some(Move::Normal(2)),
        impact: Some([2.5, 200.25, -3.0]),
    }
}

fn triggered(source: Source, reaction: Reaction) -> Triggered {
    Triggered {
        at: 1_003_000,
        source,
        target: 2,
        reaction,
    }
}

const RUN: Motion = Motion {
    at: 1_001_200,
    avatar: AVATAR,
    gait: Gait::Run,
};

const OWN: Source = Source::Avatar {
    entity: 1,
    avatar: AVATAR,
    team: true,
};

const HEAL: Heal = Heal {
    at: 1_001_000,
    source: OWN,
    food: true,
    target: 1,
    amount: 1500.5,
    gained: 900.25,
    ability: None,
};

const SHIELD: Shield = Shield {
    at: 999_500,
    end: Some(1_003_000),
    source: OWN,
    target: Some(1),
    ability: 4_294_967_295,
};

const ORB: Particle = Particle {
    at: 1_001_000,
    what: Cause::Orb(Some(Element::Cryo)),
    source: OWN,
    maker: Some(1),
    ability: Some(4_294_967_295),
    taken: Some(1_002_000),
};

const THERE: Position = Position {
    at: 1_001_100,
    entity: 2,
    here: [1.5, 200.0, 0.0],
};

pub fn a_fight() -> Fight {
    let own = OWN;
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
        maker: Some(1),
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
        positions: vec![THERE],
        motions: vec![RUN],
        reactions: vec![
            triggered(own, Reaction::StellarConduct),
            triggered(own, Reaction::Unknown(90)),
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
        fps: vec![(1_000_000, 60)],
        pings: vec![(1_000_000, 14)],
        vitals: vec![
            vital(1, Gauge::Hp, 20_000.0),
            vital(1, Gauge::Energy, 60.0),
            vital(1, Gauge::Special, 12.5),
            vital(2, Gauge::Hp, 4_000_000.0),
        ],
        bonds: vec![vital(1, Gauge::Bond, 25_090.47)],
        heals: vec![HEAL],
        particles: vec![ORB],
        shields: vec![SHIELD],
        blocked: vec![hit(1_002_100, Source::Monster(MONSTER), 1)],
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

/// With nothing known, then with everything.
fn states(names: &Names) -> [Value; 2] {
    let mut model = Model::new(&Settings::default()).unwrap();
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
    full["team"] = json!([character(AVATAR, names)]);
    [empty, full]
}

/// If this fails after adding a field, add it to `docs/aaru.proto` and to
/// `docs/websocket.md`.
#[test]
fn every_message_is_the_same_in_protobuf() {
    let names = Names::load(Lang::English).unwrap();
    let [empty, full] = states(&names);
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

/// Whether `value` follows a schema of `docs/openapi.json`, without any other field.
fn follows(api: &Value, schema: &Value, value: &Value) -> Result<(), String> {
    if let Some(name) = schema["$ref"].as_str() {
        let schema = api.pointer(&name[1..]).ok_or(name)?;
        return follows(api, schema, value).map_err(|e| format!("{name}: {e}"));
    }
    if let Some(any) = schema["oneOf"].as_array() {
        let tried: Vec<_> = any.iter().map(|one| follows(api, one, value)).collect();
        let first = tried[0].clone();
        return if tried.iter().any(Result::is_ok) {
            Ok(())
        } else {
            first
        };
    }
    let kind = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_f64() => "number",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    let types = &schema["type"];
    let known =
        |name: &str| types == name || types.as_array().is_some_and(|t| t.contains(&json!(name)));
    if !known(kind) && !(kind == "integer" && known("number")) {
        return Err(format!("{value} is not {types}"));
    }
    if schema.get("const").is_some_and(|only| only != value) {
        return Err(format!("{value} is not {}", schema["const"]));
    }
    for item in value.as_array().into_iter().flatten() {
        follows(api, &schema["items"], item)?;
    }
    for (name, field) in value.as_object().into_iter().flatten() {
        let known = schema["properties"].get(name);
        let schema = known.or_else(|| schema.get("additionalProperties"));
        let schema = schema.ok_or(format!("{name} is not in it"))?;
        follows(api, schema, field).map_err(|e| format!("{name}: {e}"))?;
    }
    let required = schema["required"].as_array().into_iter().flatten();
    let mut missing = required.filter(|name| value.get(name.as_str().unwrap()).is_none());
    missing
        .next()
        .map_or(Ok(()), |name| Err(format!("no {name}")))
}

/// If this fails after changing an answer, change `docs/openapi.json` and `docs/http.md`.
#[test]
fn every_answer_over_http_follows_its_description() {
    let api = include_str!("../../../../docs/openapi.json");
    let api: Value = serde_json::from_str(api).unwrap();
    let names = Names::load(Lang::English).unwrap();
    let mut model = with_gains(an_account());
    model.history = vec![Summary::new(&a_fight()).unwrap()];
    model.combat.fights.push_back(a_fight());
    let model = Arc::new(Mutex::new(model));
    let server = Server::start(
        0,
        "key",
        false,
        false,
        library(Arc::downgrade(&model)),
        Arc::default(),
    )
    .unwrap();
    let mut numbers = Numbers::default();
    for state in states(&names) {
        server.publish("state", state.to_string());
        let mut fight = fight(&a_fight(), true, &names, &mut numbers).unwrap();
        fight["mode"] = state["mode"].clone();
        server.publish("fight", fight.to_string());
        for (path, about) in api["paths"].as_object().unwrap() {
            if ["/access", "/identity"].contains(&path.as_str()) {
                continue;
            }
            let answer = server.ask(&path.replace("{started}", "1000000"));
            let answer = answer.unwrap_or_else(|| panic!("nothing at {path}"));
            let answer = serde_json::from_str(&answer).unwrap();
            let content = &about["get"]["responses"]["200"]["content"]["application/json"];
            if let Err(e) = follows(&api, &content["schema"], &answer) {
                panic!("{path}: {e}");
            }
        }
    }
    server.stop();
    for request in Request::ALL {
        let path = request.path(None).replace(['<', '>'], "|");
        let path = path.split('?').next().unwrap();
        let path = path.replacen('|', "{", 1).replacen('|', "}", 1);
        assert!(api["paths"].get(&path).is_some(), "{path}");
    }
}

/// If this fails, one of them has a field that the other does not.
#[test]
fn http_and_events_tell_the_same_of_the_account() {
    let names = Names::load(Lang::English).unwrap();
    let events = every_event(&names);
    let model = Arc::new(Mutex::new(with_gains(an_account())));
    let ask = library(Arc::downgrade(&model));
    let fields = |value: &Value| -> BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    };
    let wishes = Ask::Wishes {
        limit: 1,
        before: None,
    };
    for (kinds, asked, list, only_live, only_asked) in [
        (
            &["character", "gear"][..],
            Ask::Characters,
            "characters",
            &["new"][..],
            &[][..],
        ),
        (&["item"], Ask::Items, "items", &["gained"], &[]),
        (&["wish"], wishes, "wishes", &[], &["number"]),
        (
            &["achievement"],
            Ask::Achievements,
            "achievements",
            &[],
            &["done", "finished"],
        ),
        (&["exploration"], Ask::Exploration, "areas", &[], &[]),
    ] {
        let events = events.iter();
        let events = events.filter(|e| kinds.contains(&e["type"].as_str().unwrap()));
        let mut live: BTreeSet<String> = events.flat_map(&fields).collect();
        live.remove("type");
        for field in only_live {
            assert!(live.remove(*field), "{field}");
        }
        live.extend(only_asked.iter().map(|field| (*field).to_owned()));
        let answer: Value = serde_json::from_str(&ask(asked).unwrap()).unwrap();
        assert_eq!(fields(&answer[list][0]), live, "{list}");
    }
}

#[test]
fn nothing_is_told_of_an_unknown_account() {
    let model = Arc::new(Mutex::new(Model::new(&Settings::default()).unwrap()));
    let ask = library(Arc::downgrade(&model));
    for asked in [
        Ask::Characters,
        Ask::Items,
        Ask::Achievements,
        Ask::Exploration,
    ] {
        assert_eq!(ask(asked), None);
    }
}

#[test]
fn wishes_are_listed_from_the_newest() {
    let mut model = with_gains(an_account());
    let wish = model.wishes.wishes[0].clone();
    model.wishes.wishes = (1..=3)
        .map(|id| aaru_core::wishes::Wish {
            id,
            item: if id == 1 { 0 } else { wish.item },
            name: "Imported".into(),
            ..wish.clone()
        })
        .collect();
    let numbers = |limit, before| -> Vec<i64> {
        let list = account::wishes(&model, limit, before);
        let list = list["wishes"].as_array().unwrap().iter();
        list.map(|wish| wish["number"].as_i64().unwrap()).collect()
    };
    assert_eq!(numbers(2, None), [3, 2]);
    assert_eq!(numbers(2, Some(2)), [1]);
    let unknown = &account::wishes(&model, 1, Some(2))["wishes"][0];
    assert_eq!(unknown["name"], "Imported");
    assert!(unknown["kind"].is_null() && unknown["key"].is_null());
}

/// Kept without its events, a fight can still be copied whole.
#[test]
fn past_fights_are_read_again() {
    let mut model = Model::new(&Settings::default()).unwrap();
    let message = fight_end(&a_fight()).unwrap();
    model.tools.remember("fight_end", message.clone());
    let kept = model.tools.passed(&["fight_end"])[0].message.clone();
    assert_eq!(kept["log"]["events"], "…");
    assert_eq!(kept["log"]["enemies"], message["log"]["enemies"]);
    let other = json!({ "type": "hit", "started": 1_000_000 });

    model.combat.fights.push_back(a_fight());
    let model = Arc::new(Mutex::new(model));
    assert_eq!(whole(&model, &kept), format!("{message:#}"));
    assert_eq!(whole(&model, &other), format!("{other:#}"));
    let ask = library(Arc::downgrade(&model));
    let file: Value = serde_json::from_str(&ask(Ask::Fight(1_000_000)).unwrap()).unwrap();
    assert_eq!(file, message["log"]);
    lock(&model).marks.deleted.insert(1_000_000, 0);
    assert_eq!(ask(Ask::Fight(1_000_000)), None);
}

#[test]
fn past_fights_are_listed_from_the_newest() {
    let mut model = Model::new(&Settings::default()).unwrap();
    let first = Summary::new(&a_fight()).unwrap();
    let later = |at| Summary {
        at,
        ..first.clone()
    };
    model.history = [1_000_000, 2_000_000, 3_000_000, 4_000_000]
        .map(later)
        .into();
    model.marks.deleted.insert(3_000_000, 0);
    model.combat.fights.push_back(a_fight());
    let model = Arc::new(Mutex::new(model));
    let list = |limit, before| {
        let fights = fights(&model, limit, before);
        fights["fights"].as_array().unwrap().clone()
    };
    let started = |fights: &[Value]| -> Vec<i64> {
        let started = fights.iter().map(|f| f["started"].as_i64().unwrap());
        started.collect()
    };
    assert_eq!(started(&list(10, None)), [4_000_000, 2_000_000, 1_000_000]);
    assert_eq!(started(&list(1, None)), [4_000_000]);
    assert_eq!(started(&list(10, Some(2_000_000))), [1_000_000]);
    let fight = &list(10, None)[2];
    assert_eq!(fight["whole"], true);
    assert_eq!(fight["enemies"][0]["count"], 1);
    assert_eq!(fight["damage"], json!(first.total));
}

#[test]
fn tools_get_the_time_that_the_game_shows() {
    let names = Names::load(Lang::English).unwrap();
    let told = |of: &Fight| {
        let past = summary(&Summary::new(of).unwrap(), true, &names);
        let live = fight(of, true, &names, &mut Numbers::default()).unwrap();
        assert_eq!(past["timer"], live["timer"]);
        live
    };
    let timed = told(&a_fight());
    let timer = &timed["timer"];
    assert_eq!(timer["seconds"], 5.5);
    assert_eq!(timer["damage"], timed["damage"]);
    let damage = timed["damage"].as_f64().unwrap();
    assert_eq!(timer["dps"], damage / 5.5);
    let without = told(&Fight {
        timer: None,
        ..a_fight()
    });
    assert_eq!(without["timer"], Value::Null);
    assert_eq!(without["dps"], timed["dps"]);
}
