//! Made-up numbers, with the expected damage worked out by hand.

use fight_engine::{Check, Problem, Tables, Topic};
use serde_json::{Value, json};

/// 150 base ATK, 230 in all, 100% CRIT DMG. Half of the damage is left by DEF.
fn build() -> Value {
    let talent = json!({ "auto": 1, "skill": 1, "burst": 1 });
    json!({
        "characters": [{
            "key": "Skirk", "level": 1, "constellation": 0, "ascension": 0, "talent": talent,
        }],
        "weapons": [{
            "key": "Sword", "level": 1, "ascension": 0, "refinement": 1, "location": "Skirk",
        }],
        "artifacts": [
            {
                "setKey": "Set", "slotKey": "plume", "level": 0, "rarity": 5,
                "mainStatKey": "atk", "location": "Skirk",
                "substats": [{ "key": "critDMG_", "value": 20.0 }],
            },
            {
                "setKey": "Set", "slotKey": "circlet", "level": 0, "rarity": 5,
                "mainStatKey": "critDMG_", "location": "Skirk",
            },
        ],
    })
}

fn tables() -> Value {
    let normal = [1.0, 2.0, 3.0, 0.0, 4.0, 5.0, 6.0, 7.0];
    let skill = |times: f64| normal.map(|param| param * times);
    json!({
        "curves": { "flat": [1.0] },
        "characters": {
            "Skirk": { "element": "cryo", "attack": 100.0, "curve": "flat", "ascensions": [{}] },
            "Furina": { "element": "hydro", "attack": 100.0, "curve": "flat", "ascensions": [{}] },
        },
        "talents": { "Skirk": {
            "auto": [normal],
            "skill": [skill(10.0), skill(1.0)],
            "burst": [[2.0, 4.0, 0.1, 0.2, 0.3, 0.4, 0.5]],
        } },
        "weapons": { "Sword": {
            "stats": { "base_atk": [50.0, "flat"] },
            "ascensions": [{}],
            "refinements": [{ "atk_": 0.1 }],
        } },
        "sets": { "Set": { "atk_": 0.1 } },
        "artifacts": { "5": { "atk": [50.0], "critDMG_": [0.3] } },
    })
}

fn fight(events: Vec<Value>) -> Value {
    json!({
        "format": "genshin-fight",
        "version": 1,
        "team": [{ "ref": "c1", "key": "Skirk" }, { "ref": "c2", "key": "Furina" }],
        "enemies": [{
            "ref": "e1", "level": 1, "resistances": { "physical": 0.1, "cryo": 0.1 },
        }],
        "build": build(),
        "events": events,
    })
}

fn formula(file: &Value) -> Check {
    let file = fight_engine::read(&file.to_string()).expect("a valid file");
    let tables = Tables::read(&tables().to_string()).expect("valid tables");
    let report = fight_engine::check_with(&file, &tables);
    let checks = report.checks.into_iter();
    checks
        .last()
        .filter(|check| check.topic == Topic::Formula)
        .expect("the formula is the last check")
}

fn swap(t: i64, to: &str) -> Value {
    json!({ "t": t, "type": "swap", "to": to })
}

fn normal(t: i64, element: &str, step: u8, crit: bool, damage: f64) -> Value {
    json!({
        "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": crit,
        "element": element, "origin": "attack", "action": "normal", "step": step,
    })
}

fn burst(t: i64, damage: f64) -> Value {
    json!({
        "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": false,
        "element": "cryo", "origin": "burst",
    })
}

fn furina(t: i64) -> Value {
    json!({
        "t": t, "type": "hit", "from": "c2", "to": "e1", "damage": 10.0, "crit": false,
        "element": "hydro", "origin": "skill",
    })
}

fn buff(t: i64, to: &str, stat: &str, value: f64) -> Value {
    json!({
        "t": t, "type": "buff", "from": "c2", "to": to,
        "stats": [{ "stat": stat, "value": value }],
    })
}

#[test]
fn works_out_hits_from_the_gear_and_the_buffs() {
    let mut flat = buff(20, "c1", "flat_damage", 100.0);
    flat["hits"] = json!(1);
    flat["stats"][0]["elements"] = json!(["cryo"]);
    let check = formula(&fight(vec![
        swap(-10, "c1"),
        // 230 x 1, 100% CRIT DMG, half by DEF, 10% resisted.
        normal(0, "physical", 1, true, 207.0),
        furina(10),
        flat,
        buff(20, "c1", "damage", 0.5),
        // (230 x 2 x 1.1 + 100) x 1.5 / 2 x 0.9, then without the flat damage.
        normal(100, "cryo", 2, false, 409.05),
        normal(200, "cryo", 2, false, 341.55),
        buff(210, "e1", "cryo_resist", -0.3),
        normal(300, "cryo", 2, false, 417.45),
    ]));
    assert!(check.findings.is_empty(), "{:?}", check.findings);
    assert_eq!((check.confirmed, check.unchecked), (4, 1));
}

#[test]
fn the_burst_grows_with_the_points_it_takes() {
    let spent = json!({
        "t": 0, "type": "special_energy", "of": "c1", "value": 0, "change": -60, "cause": "burst",
    });
    // 230 x (2 + 10 x 0.1) / 2 x 0.9, the last one with 4 instead of 2.
    let mut events = vec![swap(-10, "c1"), spent];
    events.extend((1..=5).map(|slash| burst(slash * 100, 310.5)));
    events.push(burst(600, 517.5));
    let check = formula(&fight(events));
    assert!(check.findings.is_empty(), "{:?}", check.findings);
    assert_eq!((check.confirmed, check.unchecked), (6, 0));
}

fn same_hits(right: i64, wrong: i64) -> Vec<Value> {
    let hit = |at, damage| normal(at * 100, "physical", 1, true, damage);
    let hits = (0..right).map(|at| hit(at, 207.0));
    hits.chain((right..right + wrong).map(|at| hit(at, 210.0)))
        .collect()
}

#[test]
fn a_hit_raised_by_a_little_stands_out() {
    let check = formula(&fight(same_hits(10, 1)));
    assert_eq!((check.confirmed, check.unchecked), (10, 0));
    let [finding] = check.findings.as_slice() else {
        panic!("one finding, not {:?}", check.findings);
    };
    assert_eq!((finding.event, finding.t), (Some(10), Some(1000)));
    assert!(matches!(
        finding.problem,
        Problem::WrongDamage { expected, damage: 210.0 } if (expected - 207.0).abs() < 1e-6
    ));
}

#[test]
fn says_nothing_when_the_formula_does_not_hold() {
    let check = formula(&fight(same_hits(5, 5)));
    assert!(check.findings.is_empty());
    assert_eq!((check.confirmed, check.unchecked), (5, 5));
}

#[test]
fn leaves_out_what_it_cannot_work_out() {
    let mut melted = normal(0, "cryo", 1, false, 500.0);
    melted["reaction"] = json!("melt");
    let mut file = fight(vec![melted, normal(100, "physical", 1, true, 207.0)]);
    let check = formula(&file);
    assert_eq!((check.confirmed, check.unchecked), (1, 1));

    file["build"] = Value::Null;
    let check = formula(&file);
    assert_eq!((check.confirmed, check.unchecked), (0, 2));
}

#[test]
fn goes_by_the_last_attack_when_the_hit_does_not_tell() {
    let mut untold = normal(0, "physical", 1, true, 414.0);
    let fields = untold.as_object_mut().unwrap();
    fields.remove("action");
    fields.remove("step");
    let check = formula(&fight(vec![untold.clone()]));
    assert_eq!((check.confirmed, check.unchecked), (0, 1));

    let started = json!({ "t": 0, "type": "move", "by": "c1", "action": "normal", "step": 2 });
    let check = formula(&fight(vec![started, untold]));
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn a_new_amount_replaces_the_one_before() {
    let atk = |t, value| {
        let mut buff = buff(t, "c1", "atk", value);
        buff["ability"] = json!("Avatar_Vodyanitsa_ElementalArt");
        buff
    };
    // No `swap` in the file: she is on the field because she attacks.
    let mut on_field = buff(0, "c1", "damage", 0.5);
    on_field["on_field"] = json!(true);
    let started = json!({ "t": 0, "type": "move", "by": "c1", "action": "normal", "step": 1 });
    // (230 + 70) x 2 x 1.5 / 2 x 0.9
    let hit = normal(100, "physical", 1, true, 405.0);
    let check = formula(&fight(vec![
        started,
        on_field,
        atk(10, 100.0),
        atk(20, 70.0),
        hit,
    ]));
    assert!(check.findings.is_empty(), "{:?}", check.findings);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}
