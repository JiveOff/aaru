//! Made-up numbers, with the expected damage worked out by hand.

use std::slice;

use fight_engine::{Check, Problem, Reason, Tables, Topic};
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

const NORMAL: &str = "Avatar_SkirkNew_NormalAttack";
const CHARGED: &str = "Avatar_SkirkNew_ExtraAttack";
const BURST: &str = "Avatar_SkirkNew_ElementalBurst";

fn hash(name: &str) -> String {
    let hash = |hash: u32, byte| hash.wrapping_mul(131).wrapping_add(u32::from(byte));
    name.bytes().fold(0, hash).to_string()
}

/// A parameter that is a number of one of her talents.
fn param(talent: &str, number: usize) -> Value {
    json!({ "changes": [["Skirk", talent, null, [format!("%{number}")]]] })
}

/// One attack of 100% of a parameter, by kind, step and element.
fn attack(kind: &str, step: usize, element: &str, param: &str) -> Value {
    let formula = json!([param, "@atk", "*"]);
    json!({ "kind": kind, "step": step, "element": element, "formula": formula })
}

fn tables() -> Value {
    let skill = |times: f64| [1.0, 2.0, 0.5].map(|param| param * times);
    let crossing = "SkirkNew_PermanentSkill_2_NormalAttack_BonusRatio";
    let points = "SkirkNew_ElementalBurst_Num_Sum";
    let talents = json!({
        "auto": { "levels": [[1.0, 2.0]] },
        "skill": { "levels": [skill(10.0), skill(1.0)] },
        "burst": { "levels": [[2.0, 4.0, 0.1, 0.2, 0.3, 0.4, 0.5]] },
        "a2": { "levels": [[0.1, 0.2, 0.7]] },
    });
    let character = |element: &str, talents: Value| {
        json!({
            "element": element, "stats": { "base_atk": [100.0, "flat"] }, "ascensions": [{}],
            "talents": talents, "raised": {},
        })
    };
    let stance = json!(["s2", "s2", crossing, "*", "+", "@atk", "*"]);
    let burst = |own: &str| json!([own, points, "per", "*", "+", "@atk", "*"]);
    json!({
        "curves": { "flat": [1.0] },
        "characters": {
            "Skirk": character("cryo", talents),
            "Furina": character("hydro", json!({})),
        },
        "abilities": {
            hash(NORMAL): {
                "attacks": [
                    attack("normal", 1, "physical", "n1"),
                    attack("normal", 2, "physical", "n2"),
                    { "kind": "normal", "step": 2, "element": "cryo", "formula": stance },
                ],
                "params": {
                    "n1": param("auto", 1), "n2": param("auto", 2), "s2": param("skill", 2),
                    crossing: { "values": [
                        [1, [0.0], []], [1, ["one"], []], [1, ["two"], []], [1, ["three"], []],
                    ] },
                },
            },
            "1": { "attacks": [], "params": {
                "one": param("a2", 1), "two": param("a2", 2), "three": param("a2", 3),
            } },
            hash(CHARGED): {
                "attacks": [attack("charged", 1, "cryo", "c")],
                "params": { "c": param("skill", 3) },
            },
            hash(BURST): {
                "attacks": [
                    { "kind": "burst", "element": "cryo", "formula": burst("slash") },
                    { "kind": "burst", "element": "cryo", "formula": burst("last") },
                    // She does not have that constellation.
                    { "kind": "burst", "element": "cryo", "formula": ["six", "@atk", "*"] },
                ],
                "params": {
                    "slash": param("burst", 1), "last": param("burst", 2), "six": param("c6", 1),
                    "per": param("burst", 3), points: { "values": [null] },
                },
            },
        },
        "gadgets": {},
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
    formula_with(file, &tables())
}

fn formula_with(file: &Value, tables: &Value) -> Check {
    let file = fight_engine::read(&file.to_string()).expect("a valid file");
    let tables = Tables::read(&tables.to_string()).expect("valid tables");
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
        "ability": NORMAL,
    })
}

fn burst(t: i64, damage: f64) -> Value {
    json!({
        "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": false,
        "element": "cryo", "origin": "burst", "ability": BURST,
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
    let check = formula(&fight(events.clone()));
    assert!(check.findings.is_empty(), "{:?}", check.findings);
    // Two attacks have that name: nothing tells which one it is.
    assert_eq!((check.inferred, check.unchecked), (6, 0));

    events.extend((7..=12).map(|slash| burst(slash * 100, 310.5)));
    events.push(burst(1300, 315.0));
    let check = formula(&fight(events));
    assert_eq!((check.inferred, check.findings.len()), (12, 1));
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
fn a_hit_during_a_change_of_buffs_is_no_finding() {
    let findings = |t, stat| {
        let mut events = same_hits(10, 1);
        events.push(buff(t, "c1", stat, 10.0));
        let check = formula(&fight(events));
        assert_eq!(check.confirmed, 10);
        assert_eq!(
            check.reasons.contains_key(&Reason::Changing),
            check.findings.is_empty()
        );
        check.findings.len()
    };
    assert_eq!(findings(1050, "atk"), 0);
    assert_eq!(findings(1200, "atk"), 1);
    // Nothing to do with a physical hit.
    assert_eq!(findings(1050, "hydro_damage"), 1);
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
    assert_eq!((check.confirmed, check.inferred), (0, 1));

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

#[test]
fn a_charged_attack_keeps_the_atk_of_its_launch() {
    let hit = |t, damage| {
        json!({
            "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": false,
            "element": "cryo", "origin": "attack", "action": "charged", "ability": CHARGED,
        })
    };
    let started = json!({ "t": 0, "type": "move", "by": "c1", "action": "charged" });
    let check = formula(&fight(vec![
        started,
        buff(100, "c1", "atk", 70.0),
        buff(100, "c1", "damage", 1.0),
        // 230 x 0.5 x 2 / 2 x 0.9, then (230 + 70): launched too long ago.
        hit(200, 103.5),
        hit(2000, 135.0),
    ]));
    assert!(check.findings.is_empty(), "{:?}", check.findings);
    assert_eq!((check.confirmed, check.unchecked), (2, 0));
}

/// Ten hits confirmed, then those.
fn after_ten(mut events: Vec<Value>) -> Vec<Value> {
    let mut all = same_hits(10, 0);
    all.append(&mut events);
    all
}

#[test]
fn a_burst_gives_a_bonus_that_the_file_may_not_date() {
    let pressed = json!({
        "t": 1000, "type": "press", "by": "c1", "action": "burst", "skill": 11147,
    });
    // 230 x 2 x (1 + 0.2) / 2 x 0.9, then with 0.25, which is none of the burst's.
    let hits = [248.4, 258.75].map(|damage| normal(1200, "cryo", 2, false, damage));
    let mut events = vec![pressed];
    events.extend(hits);
    let check = formula(&fight(after_ten(events.clone())));
    assert!(check.findings.is_empty(), "{:?}", check.findings);
    let counts = |check: &Check| (check.confirmed, check.inferred, check.unchecked);
    assert_eq!(counts(&check), (10, 1, 1));

    // The buff of her second constellation dates it: 0.2 without a blade.
    let mut dated = buff(1050, "c1", "def", 0.0);
    dated["ability"] = json!(BURST);
    events.insert(1, dated);
    let mut file = fight(after_ten(events.clone()));
    file["build"]["characters"][0]["constellation"] = json!(2);
    let check = formula(&file);
    assert_eq!(counts(&check), (11, 0, 0));
    assert_eq!(check.findings.len(), 1);

    // Later files tell it at any constellation, without its amount.
    events[1]["stats"] = json!([{ "stat": "damage", "attacks": ["normal"] }]);
    let check = formula(&fight(after_ten(events)));
    assert_eq!(counts(&check), (11, 0, 0));
    assert_eq!(check.findings.len(), 1);
}

#[test]
fn says_nothing_with_a_team_whose_buffs_are_not_all_told() {
    let mut file = fight(same_hits(10, 1));
    file["team"][1]["key"] = json!("Candace");
    let check = formula(&file);
    assert!(check.findings.is_empty());
    assert_eq!((check.confirmed, check.unchecked), (10, 1));
}

#[test]
fn stellar_damage_ignores_def() {
    let mut tables = tables();
    tables["characters"]["Danica"] = tables["characters"]["Skirk"].clone();
    tables["characters"]["Danica"]["talents"]["a2"]["base"] =
        json!({ "stellar_conduct": { "stat": "@atk", "share": 0.00007, "most": 0.14 } });
    let mut blow = attack("skill", 0, "cryo", "star");
    blow["direct"] = json!("stellar_conduct");
    tables["abilities"]["2"] = json!({ "attacks": [blow], "params": { "star": { "start": 2.0 } } });
    let build = build().to_string().replace("Skirk", "Danica");
    let mut file = fight(vec![
        buff(0, "c1", "em", 1000.0),
        buff(0, "c1", "stellar_conduct_reaction", 0.5),
        buff(0, "c1", "stellar_conduct_multiplier", 1.5),
        json!({
            // 230 x 2 x 1.5 x (1 + 2 + 0.5) x 0.9, and 230 x 0.00007 from Danica's passive.
            "t": 100, "type": "hit", "from": "c1", "to": "e1", "damage": 2208.49, "crit": false,
            "element": "cryo", "origin": "skill", "ability_hash": 2,
        }),
    ]);
    file["build"] = serde_json::from_str(&build).unwrap();
    file["team"] = json!([{ "ref": "c1", "key": "Danica" }]);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn what_the_file_tells_is_not_added_again() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["direct"] = json!("stellar_conduct");
    let check = |buffs: Vec<Value>| {
        let mut blow = hit(100, 1490.4);
        blow["crit"] = json!(true);
        let multiplier = buff(0, "c1", "stellar_conduct_multiplier", 1.5);
        let events = buffs.into_iter().chain([multiplier, blow]);
        let mut file = fight(events.collect());
        file["team"] = json!([{ "ref": "c1", "key": "Skirk" }]);
        formula_with(&file, &tables)
    };
    let of_the_bow = |stat: &str, value: f64| {
        let mut buff = buff(0, "c1", stat, value);
        buff["from"] = json!("c1");
        buff["ability"] = json!("Weapon_Bow_Ullr");
        buff
    };
    // 230 x 2 x 1.5 x 0.9 x (1 + 1 + 0.4): the 0.4 is in a file, or known from the weapon.
    let mut told = of_the_bow("crit_damage", 0.4);
    told["stats"][0]["reactions"] = json!(["stellar_conduct"]);
    let atk = of_the_bow("atk%", 0.0);
    for buffs in [vec![atk.clone()], vec![atk, told]] {
        let check = check(buffs);
        assert_eq!((check.confirmed, check.unchecked), (1, 0));
    }
}

#[test]
fn a_normal_attack_can_be_stellar() {
    let mut tables = tables();
    let mut blow = attack("normal", 1, "cryo", "star");
    blow["direct"] = json!("stellar_conduct");
    blow.as_object_mut().expect("an attack").remove("kind");
    let attacks = json!([attack("normal", 1, "cryo", "usual"), blow]);
    tables["abilities"]["2"] = json!({
        "attacks": attacks, "params": { "usual": { "start": 1.0 }, "star": { "start": 2.0 } },
    });
    let mut file = fight(vec![
        buff(0, "c1", "stellar_conduct_multiplier", 1.5),
        // 230 x 2 x 1.5 x 0.9, then 230 / 2 x 0.9.
        normal(100, "cryo", 1, false, 621.0),
        normal(200, "cryo", 1, false, 103.5),
    ]);
    for place in [1, 2] {
        let hit = file["events"][place].as_object_mut().expect("a hit");
        hit.remove("ability");
        hit.insert("ability_hash".to_owned(), json!(2));
    }
    file["team"] = json!([{ "ref": "c1", "key": "Skirk" }]);
    let check = formula_with(&file, &tables);
    assert_eq!((check.inferred, check.unchecked), (2, 0));
}

#[test]
fn another_hit_tells_which_ones_a_passive_raises() {
    const SAKURA: &str = "Avatar_Yae_FoxTower_ThunderFall_Level3";
    let (mut tables, hit) = with_skill("cryo");
    let sakura = tables["abilities"]["2"].clone();
    tables["abilities"][hash(SAKURA)] = sakura;
    tables["characters"]["Skirk"]["talents"]["extra"] = json!({ "levels": [[0.8]], "quest": true });
    let sakura = |t: i64, damage: f64| {
        let mut hit = hit(t, damage);
        hit["ability"] = json!(SAKURA);
        hit
    };
    let mut after = hit(200, 1.0);
    after["ability"] = json!("Avatar_Yae_PermanentSkill_3");
    // 230 x (2 + 0.8) / 2 x 0.9 with the sign, or without it, but not twice within 2.5 s;
    // 230 x 2 / 2 x 0.9.
    let events = vec![
        sakura(100, 289.8),
        after,
        sakura(1000, 207.0),
        sakura(2000, 289.8),
        sakura(4000, 289.8),
    ];
    let (file, tables) = played_by("YaeMiko", &fight(events), &tables);
    let check = formula_with(&file, &tables);
    // The passive's own hit is not in these tables.
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (2, 1, 2)
    );
}

/// The same fight and tables with another character.
/// Gives Furina what Skirk has.
fn dress_the_second(file: &mut Value) {
    for (list, key) in [("characters", "key"), ("weapons", "location")] {
        let mut other = file["build"][list][0].clone();
        other[key] = json!("Furina");
        let list = file["build"][list].as_array_mut().expect("a list");
        list.push(other);
    }
}

fn played_by(key: &str, file: &Value, tables: &Value) -> (Value, Value) {
    let renamed = |value: &Value| {
        let text = value
            .to_string()
            .replace("\"Skirk\"", &format!("\"{key}\""));
        serde_json::from_str::<Value>(&text).expect("still JSON")
    };
    (renamed(file), renamed(tables))
}

#[test]
fn a_passive_raises_the_base_of_lunar_damage() {
    let (mut tables, hit) = with_skill("electro");
    tables["abilities"]["2"]["attacks"][0]["direct"] = json!("lunar_charged");
    tables["characters"]["Skirk"]["talents"]["a2"]["base"] =
        json!({ "lunar_charged": { "stat": "@atk", "share": 0.001, "most": 0.2 } });
    let mut flat = buff(0, "c1", "flat_damage", 100.0);
    flat["stats"][0]["reactions"] = json!(["lunar_charged"]);
    flat["until"] = json!(150);
    // (230 x 2 x 1.2 x 3 + 100) x 0.9, then without the 100.
    let events = vec![flat, hit(100, 1580.4), hit(200, 1490.4)];
    let mut file = fight(events);
    file["enemies"][0]["resistances"]["electro"] = json!(0.1);
    file["team"].as_array_mut().unwrap().truncate(1);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (2, 0));
}

#[test]
fn some_attacks_only_keep_the_atk_of_their_start() {
    let (mut tables, hit) = with_skill("electro");
    tables["abilities"]["2"]["attacks"][0]["direct"] = json!("lunar_charged");
    let mut short = buff(0, "c1", "atk", 230.0);
    short["until"] = json!(900);
    // 460 x 2 x 3 x 0.9, then twice as much with the bonus of the start, gone at the hit.
    let check = |cached: bool, damage: f64| {
        let mut tables = tables.clone();
        tables["abilities"]["2"]["attacks"][0]["cached"] = json!(cached);
        let mut more = buff(0, "c1", "lunar_charged_reaction", 1.0);
        more["until"] = json!(900);
        let mut file = fight(vec![short.clone(), more, hit(1000, damage)]);
        file["enemies"][0]["resistances"]["electro"] = json!(0.1);
        file["team"].as_array_mut().unwrap().truncate(1);
        formula_with(&file, &tables).inferred
    };
    assert_eq!((check(true, 2484.0), check(true, 4968.0)), (1, 0));
    assert_eq!((check(false, 2484.0), check(false, 4968.0)), (0, 1));
}

#[test]
fn bonuses_for_a_reaction_only_raise_its_own_damage() {
    let mut blow = attack("skill", 0, "cryo", "star");
    blow["direct"] = json!("stellar_conduct");
    let usual = attack("skill", 0, "cryo", "star");
    let mut tables = tables();
    let params = json!({ "star": { "start": 2.0 } });
    tables["abilities"]["2"] = json!({ "attacks": [blow], "params": params });
    tables["abilities"]["3"] = json!({ "attacks": [usual], "params": params });
    let mut scoped = buff(0, "c1", "crit_damage", 1.0);
    scoped["stats"][0]["reactions"] = json!(["stellar_conduct"]);
    let hit = |ability: u32, damage: f64| {
        json!({
            "t": 100, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": true,
            "element": "cryo", "origin": "skill", "ability_hash": ability,
        })
    };
    let mut file = fight(vec![
        scoped,
        buff(0, "c1", "stellar_conduct_elevation", 0.1),
        // 230 x 2 x (2 + 1) x 1.1 x 0.9, then 230 x 2 x 2 / 2 x 0.9.
        hit(2, 1366.2),
        hit(3, 414.0),
    ]);
    // Another member could raise it: its gear would be needed.
    file["team"].as_array_mut().unwrap().truncate(1);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (2, 0));
}

#[test]
fn gear_gives_bonuses_that_no_event_tells() {
    let mut tables = tables();
    let bonus = json!({ "stat": "damage", "value": 0.2, "attacks": ["normal"] });
    let other = json!({ "stat": "damage", "value": 5.0, "holders": ["BOW"] });
    tables["weapons"]["Sword"]["type"] = json!("SWORD");
    tables["weapons"]["Sword"]["always"] = json!({ "ability": 9, "levels": [[bonus, other]] });
    let untold = json!({ "stat": "damage", "value": null, "attacks": ["burst"] });
    tables["set_effects"] = json!({ "Set": {
        "2": { "ability": 8, "levels": [[untold]] },
        "4": { "ability": 7, "levels": [[{ "stat": "damage", "value": 5.0 }]] },
    } });
    // 230 x 1.2 / 2 x 0.9.
    let hit = normal(100, "physical", 1, false, 124.2);
    let check = formula_with(&fight(vec![hit.clone(), burst(200, 300.0)]), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 1));
    assert_eq!(check.reasons[&Reason::Amount], 1);
    // The file tells it: not twice.
    let mut told = buff(0, "c1", "damage", 0.2);
    told["ability_hash"] = json!(9);
    let check = formula_with(&fight(vec![told, hit]), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn a_summon_keeps_the_stats_and_the_buffs_of_its_launch() {
    let hit = |t, damage| {
        let mut hit = burst(t, damage);
        hit["ability"] = json!("Avatar_Alyosha_ElementalBurst");
        hit
    };
    let mut tables = tables();
    let params = json!({ "hound": { "start": 2.0 } });
    let hound = json!({ "kind": "burst", "element": "cryo", "formula": ["hound", "@atk", "*"] });
    tables["abilities"][hash("Avatar_Alyosha_ElementalBurst")] =
        json!({ "attacks": [hound], "params": params });
    let events = vec![
        hit(-500, 207.0),
        json!({ "t": 0, "type": "press", "by": "c1", "action": "burst" }),
        buff(100, "c1", "damage", 1.0),
        buff(1000, "c1", "damage", 1.0),
        buff(1000, "c1", "atk", 70.0),
        // 230 x 2 x 2 / 2 x 0.9.
        hit(8000, 414.0),
    ];
    let (file, tables) = played_by("Alyosha", &fight(events), &tables);
    let check = formula_with(&file, &tables);
    // The press of the first one is not in the file.
    assert_eq!((check.confirmed, check.unchecked), (1, 1));
}

#[test]
fn whoever_gives_a_shared_effect_gets_what_the_others_leave() {
    let given = |t: i64, until: i64, to: &str, value: Option<f64>| {
        json!({
            "t": t, "until": until, "type": "buff", "from": "c1", "to": to,
            "ability": "Avatar_Anastasya_PermanentSkill_1",
            "stats": [{ "stat": "crit_damage", "value": value }],
        })
    };
    let events = vec![
        given(0, 9000, "c1", None),
        given(0, 1000, "c2", Some(0.12)),
        // 230 x (2 + 0.12) / 2 x 0.9.
        normal(500, "physical", 1, true, 219.42),
        given(1000, 1000, "c3", Some(0.16)),
        given(1000, 1000, "c4", Some(0.24)),
        given(1000, 5000, "c2", Some(0.12)),
        // Four times the share.
        normal(3000, "physical", 1, true, 256.68),
        given(5000, 5000, "c2", Some(0.24)),
        given(5000, 5000, "c3", Some(0.16)),
        normal(6000, "physical", 1, true, 219.42),
    ];
    let (mut file, tables) = played_by("Anastasya", &fight(events), &tables());
    for ally in ["c3", "c4"] {
        let team = file["team"].as_array_mut().unwrap();
        team.push(json!({ "ref": ally, "key": "Furina" }));
    }
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (3, 0));
}

/// Tables with a skill of 200% ATK, as ability 2, and a hit of it.
fn with_skill(element: &str) -> (Value, impl Fn(i64, f64) -> Value) {
    let mut tables = tables();
    let skill = attack("skill", 0, element, "star");
    tables["abilities"]["2"] =
        json!({ "attacks": [skill], "params": { "star": { "start": 2.0 } } });
    let element = element.to_owned();
    let hit = move |t: i64, damage: f64| {
        json!({
            "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": false,
            "element": element, "origin": "skill", "ability_hash": 2,
        })
    };
    (tables, hit)
}

#[test]
fn a_buff_that_ends_with_a_hit_can_be_gone() {
    let (tables, hit) = with_skill("cryo");
    let check = |until: i64, damage: f64| {
        let mut buff = buff(-5000, "c1", "atk", 23.0);
        buff["until"] = json!(until);
        let check = formula_with(&fight(vec![buff, hit(100, damage)]), &tables);
        (check.confirmed, check.inferred)
    };
    // 230 x 2 / 2 x 0.9, then with 253.
    assert_eq!(check(150, 227.7), (1, 0));
    assert_eq!(check(150, 207.0), (0, 0));
    assert_eq!(check(100, 227.7), (0, 1));
    assert_eq!(check(100, 207.0), (0, 1));
}

#[test]
fn a_hit_on_its_way_does_not_have_what_was_just_given() {
    let (tables, hit) = with_skill("cryo");
    let check = |t: i64, summon: bool, damage: f64| {
        let mut hit = hit(t, damage);
        hit["summon"] = json!(summon);
        let events = vec![buff(0, "c1", "damage", 0.1), hit];
        let check = formula_with(&fight(events), &tables);
        (check.confirmed, check.inferred)
    };
    assert_eq!(
        (check(60, true, 227.7), check(60, true, 207.0)),
        ((1, 0), (0, 1))
    );
    assert_eq!(
        (check(150, true, 207.0), check(60, false, 207.0)),
        ((0, 0), (0, 0))
    );
}

#[test]
fn a_buff_can_be_off_for_an_instant() {
    let (tables, hit) = with_skill("cryo");
    let given = |t: i64, to: &str, ability: &str| {
        let mut buff = buff(t, to, "atk", 23.0);
        buff["ability"] = json!(ability);
        buff["origin"] = json!("burst");
        buff
    };
    let without = |more: Vec<Value>, t: i64| {
        let mut events = more;
        events.push(hit(t, 207.0));
        events.sort_by_key(|event| event["t"].as_i64());
        formula_with(&fight(events), &tables).inferred
    };
    // Given back to a teammate 0.2 s after the hit, or too long after it.
    let again = |t: i64| vec![given(-5000, "c1", "Gift"), given(t, "c2", "Gift")];
    assert_eq!(
        (without(again(3200), 3000), without(again(3400), 3000)),
        (1, 0)
    );
    // The burst of its giver replaces it.
    let burst = json!({ "t": 2000, "type": "press", "by": "c2", "action": "burst" });
    let cast = || vec![given(-5000, "c1", "Gift"), burst.clone()];
    assert_eq!((without(cast(), 3000), without(cast(), 4500)), (1, 0));
    // Three seconds after the last skill of its giver, and a little before the next one.
    let tenacity = "Relic_ShieldCostUpWhenElementalArtHit";
    let skills = |next: i64| {
        let first = given(-5000, "c1", tenacity);
        vec![first, furina(0), furina(next)]
    };
    assert_eq!(
        (without(skills(3300), 3100), without(skills(2900), 3100)),
        (1, 0)
    );
    assert_eq!(without(skills(3500), 3100), 0);
}

#[test]
fn melt_multiplies_the_hit() {
    let (tables, hit) = with_skill("cryo");
    // 230 x 2 / 2 x 0.9 x 1.5 x (1 + 2.78 x 1400 / 2800).
    let mut melted = hit(100, 742.095);
    melted["reaction"] = json!("melt");
    let em = buff(0, "c1", "em", 1400.0);
    let check = formula_with(&fight(vec![em.clone(), melted, hit(200, 207.0)]), &tables);
    assert_eq!((check.confirmed, check.unchecked), (2, 0));

    // Older files only have the reaction beside the hit.
    let reaction = json!({
        "t": 101, "type": "reaction", "from": "c1", "to": "e1", "reaction": "melt",
    });
    let check = formula_with(&fight(vec![em, hit(100, 742.095), reaction]), &tables);
    assert_eq!((check.confirmed, check.inferred), (0, 1));
}

#[test]
fn spread_adds_to_the_hit_by_level() {
    let (mut tables, hit) = with_skill("dendro");
    tables["reaction_levels"] = json!([100.0]);
    // (230 x 2 + 1.25 x 100 x (1 + 5 x 1200 / 2400)) / 2 x 0.9.
    let mut spread = hit(100, 403.875);
    spread["reaction"] = json!("spread");
    let mut file = fight(vec![buff(0, "c1", "em", 1200.0), spread]);
    file["enemies"][0]["resistances"]["dendro"] = json!(0.1);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn a_passive_can_follow_a_stat_up_to_a_limit() {
    let (mut tables, hit) = with_skill("cryo");
    let given = |reach: &str| {
        json!({ "ability": 9, "levels": [[{
            "stat": "damage", "value": null, "formula": ["@atk", 0.001, "*"], "most": 0.2,
            "reach": reach,
        }]] })
    };
    tables["abilities"]["2"]["attacks"][0]["reach"] = json!("range");
    tables["characters"]["Skirk"]["talents"]["a2"]["always"] = given("range");
    // 230 x 2 x 1.2 / 2 x 0.9.
    let check = formula_with(&fight(vec![hit(100, 248.4)]), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
    // For the other attacks only.
    tables["characters"]["Skirk"]["talents"]["a2"]["always"] = given("default");
    let check = formula_with(&fight(vec![hit(100, 207.0)]), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
    // An attack whose type is not known.
    tables["abilities"]["2"]["attacks"][0]["reach"] = json!(null);
    let check = formula_with(&fight(vec![hit(100, 207.0)]), &tables);
    assert_eq!(check.reasons[&Reason::Amount], 1);
}

#[test]
fn a_passive_can_add_to_the_stats_for_good() {
    let (mut tables, hit) = with_skill("cryo");
    let passive = json!({ "levels": [[]], "ascension": 1, "stats": { "cryo_dmg_": 0.2 } });
    tables["characters"]["Skirk"]["talents"]["a3"] = passive;
    tables["characters"]["Skirk"]["ascensions"] = json!([{}, {}]);
    // 230 x 2 / 2 x 0.9, then with 20% more.
    let mut file = fight(vec![hit(100, 207.0)]);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
    file["build"]["characters"][0]["ascension"] = json!(1);
    file["events"] = json!([hit(100, 248.4)]);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn a_passive_from_a_quest_may_be_there() {
    let (mut tables, hit) = with_skill("cryo");
    tables["characters"]["Skirk"]["talents"]["extra"] = json!({ "levels": [[0.5]], "quest": true });
    tables["abilities"]["2"]["params"]["star"]["changes"] =
        json!([["Skirk", "extra", null, ["%1"]]]);
    // 230 x 2 / 2 x 0.9, then with 250%.
    let check = formula_with(&fight(vec![hit(100, 207.0), hit(200, 258.75)]), &tables);
    assert_eq!((check.inferred, check.unchecked), (2, 0));
}

#[test]
fn a_bonus_told_without_its_amount_keeps_the_one_of_the_tables() {
    let (mut tables, hit) = with_skill("cryo");
    let change = json!({ "stat": "damage", "value": null, "formula": ["@atk", 0.001, "*"] });
    tables["characters"]["Skirk"]["talents"]["a2"]["always"] =
        json!({ "ability": 9, "levels": [[change]] });
    let mut told = buff(0, "c1", "damage", 0.0);
    told["ability_hash"] = json!(9);
    told["stats"] = json!([{ "stat": "damage", "attacks": ["skill"] }]);
    // 230 x 2 x 1.23 / 2 x 0.9.
    let check = formula_with(&fight(vec![told, hit(100, 254.61)]), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn yelan_gets_hp_by_the_elements_of_her_team() {
    let (mut tables, hit) = with_skill("hydro");
    tables["abilities"]["2"]["attacks"][0]["formula"] = json!(["star", "@hp", "*"]);
    tables["characters"]["Skirk"]["stats"]["base_hp"] = json!([1000.0, "flat"]);
    tables["characters"]["Skirk"]["ascensions"] = json!([{}, {}]);
    let mut file = fight(vec![hit(100, 1008.0)]);
    file["build"]["characters"][0]["ascension"] = json!(1);
    file["enemies"][0]["resistances"]["hydro"] = json!(0.1);
    // Cryo in the tables, and Furina is Hydro: 1000 x 1.12 x 2 / 2 x 0.9.
    let (file, tables) = played_by("Yelan", &file, &tables);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn less_def_lets_more_damage_through() {
    let (tables, hit) = with_skill("cryo");
    let weaker = buff(0, "e1", "def%", -0.3);
    let mut ignores = buff(150, "c1", "ignored_def", 0.5);
    ignores["stats"][0]["attacks"] = json!(["skill"]);
    // 230 x 2 x 0.9 / (1 + 0.7), then / (1 + 0.7 x 0.5), at the level of the enemy.
    let events = vec![weaker, hit(100, 243.53), ignores, hit(200, 306.67)];
    let check = formula_with(&fight(events), &tables);
    assert_eq!((check.confirmed, check.unchecked), (2, 0));
}

#[test]
fn two_of_an_element_raise_a_full_team() {
    let (mut tables, hit) = with_skill("cryo");
    tables["characters"]["Bennett"] = json!({
        "element": "pyro", "stats": {}, "ascensions": [{}], "talents": {}, "raised": {},
    });
    // (230 + 0.25 x 150) x 2 / 2 x 0.9.
    let mut file = fight(vec![hit(100, 240.75)]);
    for ally in ["c3", "c4"] {
        let team = file["team"].as_array_mut().unwrap();
        team.push(json!({ "ref": ally, "key": "Bennett" }));
    }
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
    file["team"].as_array_mut().unwrap().remove(1);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (0, 1));
}

#[test]
fn skirk_raises_the_skill_of_her_team() {
    // At the second level: 230 x 2 / 2 x 0.9.
    let hit = normal(100, "cryo", 2, false, 207.0);
    let (mut file, mut renamed) = played_by("Escoffier", &fight(vec![hit]), &tables());
    let check = formula_with(&file, &renamed);
    assert_eq!((check.confirmed, check.unchecked), (0, 1));
    renamed["characters"]["Skirk"] = tables()["characters"]["Skirk"].clone();
    let team = file["team"].as_array_mut().unwrap();
    team.push(json!({ "ref": "c3", "key": "Skirk" }));
    let check = formula_with(&file, &renamed);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn what_the_game_counts_is_inferred() {
    let (mut tables, hit) = with_skill("cryo");
    let skill = &mut tables["abilities"]["2"];
    skill["attacks"][0]["formula"] = json!(["star", "@atk", "*", "more", "*"]);
    skill["params"]["more"] = json!({ "values": [[2, [1.0, 0.1, "LoseHP_Count", "*", "+"], []]] });
    skill["params"]["LoseHP_Count"] = json!({ "counted": [[2, [4.0], [], [1.0]]] });
    // 230 x 2 / 2 x 0.9 x 1.3, then with five of them, for a team of four.
    let check = formula_with(&fight(vec![hit(100, 269.1), hit(200, 310.5)]), &tables);
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (0, 1, 1)
    );
}

#[test]
fn a_bonus_can_end_a_while_after_coming_back() {
    let mut told = buff(0, "c1", "damage", 0.0);
    told["ability_hash"] = json!(hash("Relic_OffStageArtDamageUp").parse::<u64>().unwrap());
    told["stats"] = json!([{ "stat": "damage", "attacks": ["normal"] }]);
    // 230 x 1.25 / 2 x 0.9, then without the bonus.
    let check = formula(&fight(vec![
        swap(0, "c2"),
        told.clone(),
        swap(1000, "c1"),
        normal(1500, "physical", 1, false, 129.375),
        normal(3500, "physical", 1, false, 103.5),
    ]));
    assert_eq!((check.confirmed, check.unchecked), (2, 0));
    // It can go a little later than that.
    let late = |t: i64| {
        let hit = normal(t, "physical", 1, false, 129.375);
        formula(&fight(vec![
            swap(0, "c2"),
            told.clone(),
            swap(1000, "c1"),
            hit,
        ]))
        .inferred
    };
    assert_eq!((late(3150), late(3250)), (1, 0));
}

#[test]
fn a_hit_can_be_told_with_a_swap() {
    let (tables, hit) = with_skill("cryo");
    let check = |from: &str, swapped: &str, damage: f64| {
        let mut gift = buff(-5000, "c1", "atk", 23.0);
        gift["from"] = json!(from);
        gift["on_field"] = json!(true);
        let first = if swapped == "c1" { "c2" } else { "c1" };
        let events = vec![
            swap(-6000, first),
            gift,
            hit(100, damage),
            swap(102, swapped),
        ];
        let check = formula_with(&fight(events), &tables);
        (check.confirmed, check.inferred)
    };
    // Who leaves the field has nothing of it left.
    assert_eq!(check("c2", "c2", 227.7), (1, 0));
    assert_eq!(check("c2", "c2", 207.0), (0, 1));
    // Who comes on it has their own effects already, not those of the others.
    assert_eq!(check("c1", "c1", 207.0), (1, 0));
    assert_eq!(check("c1", "c1", 227.7), (0, 1));
    assert_eq!(check("c2", "c1", 227.7), (0, 0));
}

#[test]
fn a_summon_can_attack_as_another_talent() {
    let (mut tables, _) = with_skill("cryo");
    tables["gadgets"] = json!({ "5": [2] });
    let mut told = buff(0, "c1", "damage", 0.2);
    told["stats"][0]["attacks"] = json!(["skill"]);
    let mut hit = normal(100, "cryo", 1, false, 248.4);
    hit["ability"] = json!("Untold");
    hit["gadget"] = json!(5);
    // 230 x 2 x 1.2 / 2 x 0.9.
    let check = formula_with(&fight(vec![told, hit]), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn a_weapon_can_raise_damage_near_an_enemy() {
    let mut tables = tables();
    tables["weapons"]["AquaSimulacra"] = tables["weapons"]["Sword"].clone();
    let hit = |t, damage| normal(t, "physical", 1, false, damage);
    let mut file = fight(vec![hit(100, 124.2), hit(200, 103.5)]);
    file["build"]["weapons"][0]["key"] = json!("AquaSimulacra");
    // 230 x 1.2 / 2 x 0.9, then too far for the bonus.
    let check = formula_with(&file, &tables);
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (1, 1, 0)
    );
}

#[test]
fn a_share_of_a_stat_leaves_out_what_another_share_gave() {
    let mut tables = tables();
    tables["extra"] = json!({ "9": ["em"] });
    let mut shared = buff(0, "c1", "em", 1000.0);
    shared["ability_hash"] = json!(9);
    let mut told = buff(50, "c1", "physical_damage", 0.0);
    told["from"] = json!("c1");
    let ability = hash("Avatar_Kazuha_PermanentSkill_2")
        .parse::<u64>()
        .unwrap();
    told["ability_hash"] = json!(ability);
    told["stats"] = json!([{ "stat": "physical_damage" }]);
    // 0.04% of 100 EM: 230 x 1.04 / 2 x 0.9.
    let hit = normal(100, "physical", 1, false, 107.64);
    let file = fight(vec![shared, buff(0, "c1", "em", 100.0), told, hit]);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 0));
}

#[test]
fn a_fight_can_raise_base_stats() {
    // (150 x 1.4 + 50) / 2 x 0.9.
    let hits = |damage: f64| (1..=3).map(move |n| normal(n * 100, "physical", 1, false, damage));
    let check = formula(&fight(hits(117.0).collect()));
    assert_eq!((check.confirmed, check.inferred), (0, 3));
    let check = formula(&fight(hits(118.2).collect()));
    assert_eq!((check.inferred, check.unchecked), (0, 3));
}

#[test]
fn a_boss_can_change_its_resistances() {
    let hits = |from: i64, times: f64| {
        (0..10).map(move |n| normal(from + n * 100, "physical", 1, false, 103.5 * times))
    };
    // 210% of resistance instead of 10%: 1 / (1 + 4 x 2.1) instead of 0.9.
    let phase = 1.0 / 9.4 / 0.9;
    let check = |hits: Vec<Value>, id: u64| {
        let mut file = fight(hits);
        file["enemies"][0]["id"] = json!(id);
        let check = formula(&file);
        (check.confirmed, check.inferred)
    };
    let all: Vec<_> = hits(0, 1.0).chain(hits(2000, phase)).collect();
    assert_eq!(check(all.clone(), 25_135_207), (0, 20));
    // Not known for that: its usual resistance is then sure.
    assert_eq!(check(all, 1), (10, 0));
    // Weaker, by 50%: 1.2 instead of 0.9. Only after something else.
    let weak = 1.2 / 0.9;
    let all = hits(0, 1.0).chain(hits(2000, weak)).collect();
    assert_eq!(check(all, 25_135_207), (0, 20));
    assert_eq!(check(hits(0, weak).collect(), 25_135_207), (0, 0));
    // One is not enough to change by itself, but is when the raised ones are over.
    let short = |first: f64| hits(0, first).chain(hits(2000, weak).take(1)).collect();
    assert_eq!(check(short(1.0), 25_135_207), (0, 10));
    assert_eq!(check(short(phase), 25_135_207), (0, 11));
    // A few hits before it fights, and one between its defence and its weakness.
    let few = hits(0, phase).take(4);
    let all = few.chain(hits(2000, 1.0)).collect();
    assert_eq!(check(all, 25_135_207), (0, 14));
    let between = normal(1500, "physical", 1, false, 103.5);
    let broken = || {
        hits(0, phase)
            .chain([between.clone()])
            .chain(hits(2000, weak))
    };
    assert_eq!(check(broken().collect(), 25_135_207), (0, 21));
    let other = normal(1600, "physical", 1, false, 103.5);
    assert_eq!(
        check(broken().chain([other]).collect(), 25_135_207),
        (0, 21)
    );
}

#[test]
fn a_weapon_and_a_place_can_strike() {
    let mut tables = tables();
    tables["weapons"]["Sword"]["attacks"] = json!([[
        { "formula": [2.0, "@atk", "*"], "element": "physical", "ability": 77 },
    ]]);
    tables["places"] = json!({ "88": [5.0] });
    tables["enemy_levels"] = json!([10.0]);
    let check = |ability: u64, damage: f64| {
        let hit = json!({
            "t": 100, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": false,
            "element": "physical", "origin": "other", "ability_hash": ability,
        });
        formula_with(&fight(vec![hit]), &tables).unchecked
    };
    assert_eq!((check(77, 207.0), check(77, 210.0)), (0, 1));
    // By the level of the enemy only, without its DEF nor its resistance.
    assert_eq!((check(88, 50.0), check(88, 45.0)), (0, 1));
}

#[test]
fn a_reaction_deals_damage_by_itself() {
    let mut tables = tables();
    tables["reaction_levels"] = json!([10.0]);
    let hit = |damage: f64, crit: bool| {
        let mut hit = normal(100, "pyro", 1, crit, damage);
        for key in ["ability", "ability_hash", "action", "step"] {
            hit.as_object_mut().expect("a hit").remove(key);
        }
        let mut file = fight(vec![hit]);
        file["enemies"][0]["resistances"]["pyro"] = json!(0.1);
        formula_with(&file, &tables)
    };
    // Overloaded without Elemental Mastery: 2.75 x 10 x 0.9.
    assert_eq!(hit(24.75, false).unchecked, 0);
    assert_eq!(hit(25.0, false).unchecked, 1);
    // No CRIT Hit without Nahida.
    assert_eq!(hit(24.75, true).unchecked, 1);
}

#[test]
fn a_reaction_can_be_the_one_of_a_teammate() {
    let mut tables = tables();
    tables["reaction_levels"] = json!([10.0]);
    let check = |triggered: bool| {
        let mut hit = normal(100, "pyro", 1, false, 222.75);
        for key in ["ability", "action", "step"] {
            hit.as_object_mut().expect("a hit").remove(key);
        }
        // 2.75 x 10 x (1 + 16 x 2000 / 4000) x 0.9.
        let mut events = vec![buff(-5000, "c2", "em", 2000.0), hit];
        events.extend(triggered.then(|| {
            json!({ "t": 90, "type": "reaction", "from": "c2", "to": "e1", "reaction": "overloaded" })
        }));
        events.sort_by_key(|event| event["t"].as_i64());
        let mut file = fight(events);
        file["enemies"][0]["resistances"]["pyro"] = json!(0.1);
        let mut second = file["build"]["characters"][0].clone();
        second["key"] = json!("Furina");
        let characters = file["build"]["characters"].as_array_mut();
        characters.expect("characters").push(second);
        for (list, slot) in [("weapons", 0), ("artifacts", 0)] {
            let mut item = file["build"][list][slot].clone();
            item["location"] = json!("Furina");
            file["build"][list]
                .as_array_mut()
                .expect("a list")
                .push(item);
        }
        formula_with(&file, &tables).unchecked
    };
    assert_eq!((check(true), check(false)), (0, 1));
}

#[test]
fn a_mark_raises_the_next_swirl() {
    let mut tables = tables();
    tables["reaction_levels"] = json!([10.0]);
    tables["characters"]["Skirk"]["element"] = json!("anemo");
    tables["characters"]["Skirk"]["ascensions"][0]["eleMas"] = json!(100.0);
    tables["characters"]["Skirk"]["talents"]["c1"] =
        json!({ "levels": [[11.0]], "constellation": 1 });
    let check = |constellation: u32, crit: bool, damage: f64| {
        let mut hit = normal(100, "pyro", 1, crit, damage);
        for key in ["ability", "ability_hash", "action", "step"] {
            hit.as_object_mut().expect("a hit").remove(key);
        }
        let mut file = fight(vec![hit]);
        file["enemies"][0]["resistances"]["pyro"] = json!(0.1);
        file["build"]["characters"][0]["constellation"] = json!(constellation);
        let (file, tables) = played_by("YumemizukiMizuki", &file, &tables);
        formula_with(&file, &tables).unchecked
    };
    // (0.6 x 10 x (1 + 16 x 100 / 2100) + 11 x 100) x 0.9
    let plain = 0.6 * 10.0 * (1.0 + 1600.0 / 2100.0) * 0.9;
    let marked = plain + 990.0;
    assert_eq!(check(0, false, plain), 0);
    assert_eq!(check(0, false, marked), 1);
    assert_eq!(check(1, false, plain), 0);
    assert_eq!(check(1, false, marked), 0);
    // A CRIT Hit takes her last constellation.
    assert_eq!(check(1, true, 2.0 * plain), 1);
    assert_eq!(check(6, true, 2.0 * plain), 0);
    assert_eq!(check(6, true, 2.0 * marked), 0);
}

#[test]
fn an_action_can_give_what_the_file_does_not_tell() {
    let mut tables = tables();
    tables["reaction_levels"] = json!([10.0]);
    tables["characters"]["Skirk"]["element"] = json!("dendro");
    tables["characters"]["Skirk"]["ascensions"][0]["eleMas"] = json!(100.0);
    tables["characters"]["Skirk"]["talents"]["burst"] =
        json!({ "levels": vec![[0.0, 0.0, 2.0, 1.0]; 10] });
    let check = |t: i64, told: bool, damage: f64| {
        let mut hit = normal(t, "dendro", 1, false, damage);
        for key in ["ability", "ability_hash", "action", "step"] {
            hit.as_object_mut().expect("a hit").remove(key);
        }
        let press = json!({ "t": 0, "type": "press", "by": "c1", "action": "burst" });
        let mut events = vec![press];
        if told {
            let mut buff = buff(30_000, "c1", "flat_damage", 1.0);
            buff["ability"] = json!("Avatar_Lauma_ElementalBurst");
            buff["stats"][0]["reactions"] = json!(["bloom"]);
            events.push(buff);
        }
        events.push(hit);
        let mut file = fight(events);
        file["enemies"][0]["resistances"]["dendro"] = json!(0.1);
        let (file, tables) = played_by("Lauma", &file, &tables);
        formula_with(&file, &tables).unchecked
    };
    // A Bloom: (2 x 10 x (1 + 16 x 100 / 2100) + 2 x 100) x 0.9
    let plain = 2.0 * 10.0 * (1.0 + 1600.0 / 2100.0) * 0.9;
    let raised = plain + 180.0;
    assert_eq!(check(1000, false, raised), 0);
    assert_eq!(check(1000, false, plain), 0);
    assert_eq!(check(20_000, false, raised), 1);
    // A file that has it at another time is right about this one.
    assert_eq!(check(1000, true, raised), 1);
}

#[test]
fn a_talent_can_replace_an_attack() {
    let (mut tables, hit) = with_skill("cryo");
    let plain = tables["abilities"]["2"]["attacks"][0].clone();
    let attack = |needs: &str, times: f64| {
        let mut attack = plain.clone();
        attack["needs"] = json!([needs]);
        attack["formula"] = json!(["star", "@atk", "*", times, "*"]);
        attack
    };
    // She has the passive, not the constellation.
    let attacks = [attack("!a2", 2.0), attack("c6", 3.0), attack("a2", 1.0)];
    tables["abilities"]["2"]["attacks"] = json!(attacks);
    // 230 x 2 / 2 x 0.9.
    let hits = vec![hit(100, 207.0), hit(200, 414.0), hit(300, 621.0)];
    let check = formula_with(&fight(hits), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 2));
}

#[test]
fn an_effect_can_raise_some_attacks_only() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["tags"] = json!(["Star"]);
    let mut own = json!({
        "ability": 2, "stat": "damage", "formula": [0.5], "tags": ["Star"], "needs": ["a2"],
        "health": [true, [0.5]], "certain": true,
    });
    let check = |own: &Value, damage: f64, hp: f64| {
        let mut tables = tables.clone();
        tables["characters"]["Skirk"]["own"] = json!([own]);
        let hp = json!({ "t": 0, "type": "hp", "of": "e1", "value": hp, "max": 1000.0 });
        let check = formula_with(&fight(vec![hp, hit(100, damage)]), &tables);
        (check.confirmed, check.inferred)
    };
    // 230 x 2 x 1.5 / 2 x 0.9.
    assert_eq!(check(&own, 310.5, 800.0), (1, 0));
    assert_eq!(check(&own, 207.0, 800.0), (0, 0));
    assert_eq!(check(&own, 207.0, 300.0), (1, 0));
    own["certain"] = json!(false);
    assert_eq!(check(&own, 310.5, 800.0), (0, 1));
    own["tags"] = json!(["Other"]);
    assert_eq!(check(&own, 310.5, 800.0), (0, 0));
}

#[test]
fn a_hit_has_the_resistance_that_it_lowers() {
    let mut tables = tables();
    let mut lowered = buff(150, "e1", "physical_resist", -0.1);
    lowered["ability_hash"] = json!(3);
    lowered["from"] = json!("c1");
    // 230 / 2, without resistance.
    let file = fight(vec![normal(100, "physical", 1, false, 115.0), lowered]);
    assert_eq!(formula_with(&file, &tables).confirmed, 0);
    tables["at_once"] = json!([3]);
    assert_eq!(formula_with(&file, &tables).confirmed, 1);
}

#[test]
fn an_enemy_can_take_more_damage() {
    let omen = buff(0, "e1", "resist", -0.4);
    // 230 x (1 + 0.2 + 0.4) / 2 x 0.9.
    let hit = normal(100, "physical", 1, false, 165.6);
    let file = fight(vec![omen, buff(0, "c1", "damage", 0.2), hit]);
    assert_eq!(formula(&file).confirmed, 1);
}

#[test]
fn what_never_ends_was_there_before_the_file_tells_it() {
    let mut tables = tables();
    let always = json!({ "ability": 9, "levels": [[{ "stat": "atk%", "value": 0.5 }]] });
    tables["weapons"]["Sword"]["always"] = always;
    let mut told = buff(150, "c1", "atk%", 0.2);
    told["ability_hash"] = json!(9);
    // 230 + 150 x 0.5, then 230 + 150 x 0.2, by 0.45.
    let hit = |t, damage| normal(t, "physical", 1, false, damage);
    let file = fight(vec![hit(100, 137.25), told, hit(200, 117.0)]);
    assert_eq!(formula_with(&file, &tables).confirmed, 2);
}

#[test]
fn a_weapon_can_turn_a_stat_into_atk() {
    let mut tables = tables();
    tables["weapons"]["StaffOfTheScarletSands"] = tables["weapons"]["Sword"].clone();
    let hit = normal(100, "physical", 1, false, 126.9);
    let mut file = fight(vec![buff(0, "c1", "em", 100.0), hit]);
    file["build"]["weapons"][0]["key"] = json!("StaffOfTheScarletSands");
    // 230 + 100 x 0.52, by 0.45.
    assert_eq!(formula_with(&file, &tables).confirmed, 1);
}

#[test]
fn a_thundercloud_shares_its_damage() {
    let mut tables = tables();
    tables["reaction_levels"] = json!([10.0]);
    let brought = |t: i64, from: &str| {
        json!({
            "t": t, "type": "application", "from": from, "to": "e1", "element": "hydro",
        })
    };
    let check = |events: Vec<Value>, damage: f64| {
        let hit = json!({
            "t": 6000, "type": "hit", "from": "c1", "to": "e1", "element": "electro",
            "ability_hash": 19_702_187, "damage": damage, "crit": true,
        });
        let mut file = fight(events.into_iter().chain([hit]).collect());
        file["enemies"][0]["resistances"]["electro"] = json!(0.1);
        dress_the_second(&mut file);
        let check = formula_with(&file, &tables);
        check.confirmed + check.inferred
    };
    // 18 each, and twice as much for the one with a CRIT: 36 + 18 / 2, by 0.9.
    assert_eq!(
        check(vec![brought(5000, "c1"), brought(5500, "c2")], 40.5),
        1
    );
    // The other one came too long ago.
    assert_eq!(check(vec![brought(0, "c2"), brought(5000, "c1")], 40.5), 0);
    assert_eq!(check(vec![brought(0, "c2"), brought(5000, "c1")], 32.4), 1);
}

#[test]
fn who_shares_a_lunar_crystallize_is_settled_by_the_reaction() {
    let mut tables = tables();
    tables["reaction_levels"] = json!([100.0]);
    let reacts = |t: i64, from: &str| {
        json!({
            "t": t, "type": "reaction", "from": from, "to": "e1", "reaction": "lunar_crystallize",
        })
    };
    let hit = |t: i64, damage: f64| {
        json!({
            "t": t, "type": "hit", "from": "c1", "to": "e1", "element": "geo",
            "ability_hash": 1_270_591_090, "damage": damage, "crit": true,
        })
    };
    let check = |events: Vec<Value>, damage: f64| {
        let mut file = fight(events.into_iter().chain([hit(6000, damage)]).collect());
        file["enemies"][0]["resistances"]["geo"] = json!(0.1);
        dress_the_second(&mut file);
        let check = formula_with(&file, &tables);
        check.confirmed + check.inferred
    };
    // 96 each, and twice as much for the one with a CRIT: 192 + 96 / 2, by 0.9.
    let both = || vec![reacts(5000, "c2"), reacts(5500, "c1")];
    assert_eq!(check(both(), 216.0), 1);
    // What they brought before the fight would count too.
    assert_eq!(check(vec![reacts(5500, "c1")], 216.0), 1);
    // The hits of the reaction before took everyone who had brought an element until then.
    let after = |t: i64| {
        let events = [reacts(2000, "c1"), hit(2300, 1.0), reacts(5500, "c1")];
        let mut events = Vec::from(events);
        let place = events.iter().filter(|e| e["t"].as_i64() < Some(t)).count();
        events.insert(place, reacts(t, "c2"));
        events
    };
    assert_eq!(check(after(1500), 172.8), 1);
    assert_eq!(check(after(1500), 216.0), 0);
    assert_eq!(check(after(2100), 216.0), 1);
    assert_eq!(check(after(1500), 237.6), 0);
    assert_eq!(check(after(2100), 237.6), 1);
    // Too late for these hits.
    assert_eq!(check(after(5600), 216.0), 0);
}

#[test]
fn a_clam_gathers_what_its_wearer_heals() {
    let mut tables = tables();
    tables["sets"]["OceanHuedClam"] = json!({});
    let heal = |before: i64, from: &str, amount: f64| {
        json!({
            "t": 5000 - before, "type": "heal", "from": from, "to": "c2", "amount": amount,
            "gained": 0,
        })
    };
    let check_with = |pieces: usize, heals: &[Value], damage: f64| {
        let hit = json!({
            "t": 5000, "type": "hit", "from": "c1", "to": "e1", "element": "physical",
            "ability": "Relic_HealAndHolyNova", "damage": damage, "crit": false,
        });
        let mut file = fight(heals.iter().cloned().chain([hit]).collect());
        let mut piece = file["build"]["artifacts"][0].clone();
        piece["setKey"] = json!("OceanHuedClam");
        let slots = ["plume", "circlet", "flower", "sands"];
        let worn = slots.iter().take(pieces).map(|slot| {
            piece["slotKey"] = json!(slot);
            piece.clone()
        });
        file["build"]["artifacts"] = worn.collect();
        let check = formula_with(&file, &tables);
        assert_eq!(check.findings, []);
        check.confirmed + check.inferred
    };
    let check = |heals: &[Value], damage: f64| check_with(4, heals, damage);
    // 0.9 x 0.9 of 3,000. Not those of the other one, nor those of the bubble before.
    let heals = [
        heal(4000, "c1", 500.0),
        heal(3100, "c1", 1000.0),
        heal(2000, "c2", 4000.0),
        heal(1000, "c1", 2000.0),
    ];
    assert_eq!(check(&heals, 2430.0), 1);
    for wrong in [2454.3, 2835.0, 5670.0] {
        assert_eq!(check(&heals, wrong), 0);
    }
    assert_eq!(check(&[], 2430.0), 0);
    assert_eq!(check_with(3, &heals, 2430.0), 0);
    let most = [heal(3100, "c1", 29_000.0), heal(1000, "c1", 2000.0)];
    assert_eq!(check(&most, 24_300.0), 1);
    // One that comes with the burst may count or not.
    let late = [
        heal(3100, "c1", 1000.0),
        heal(1000, "c1", 2000.0),
        heal(100, "c1", 500.0),
    ];
    assert_eq!(check(&late, 2430.0), 1);
    assert_eq!(check(&late, 2835.0), 1);
    assert_eq!(check(&late, 810.0), 0);
}

#[test]
fn nightsoul_gives_base_atk() {
    let mut tables = tables();
    tables["characters"]["Mavuika"] = tables["characters"]["Skirk"].clone();
    let params = tables["abilities"][hash(NORMAL)]["params"].as_object_mut();
    for param in params.expect("parameters").values_mut() {
        if let Some(of) = param.pointer_mut("/changes/0/0") {
            *of = json!("Mavuika");
        }
    }
    let check = |constellation: u32, told: bool, damage: f64| {
        let mut base = buff(0, "c1", "base_atk", 200.0);
        base["ability"] = json!("Avatar_Mavuika_Constellation_2");
        let hit = normal(100, "physical", 1, false, damage);
        let mut events = vec![hit];
        events.splice(..0, told.then_some(base));
        let mut file = fight(events);
        file["team"][0]["key"] = json!("Mavuika");
        file["build"]["characters"][0]["key"] = json!("Mavuika");
        file["build"]["characters"][0]["constellation"] = json!(constellation);
        for list in ["weapons", "artifacts"] {
            let list = file["build"][list].as_array_mut().expect("a list");
            for item in list {
                item["location"] = json!("Mavuika");
            }
        }
        let check = formula_with(&file, &tables);
        check.confirmed + check.inferred
    };
    // (150 + 200) x 1.2 + 50, by 0.45. The file does not tell when: both are right.
    assert_eq!((check(2, false, 103.5), check(2, false, 211.5)), (1, 1));
    assert_eq!(check(1, false, 211.5), 0);
    // It does: not twice.
    assert_eq!((check(2, true, 211.5), check(2, true, 319.5)), (1, 0));
}

#[test]
fn a_bonus_of_an_attack_adds_to_the_others() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["bonus"] = json!([0.5]);
    let mut told = buff(0, "c1", "damage", 0.5);
    told["until"] = json!(5000);
    // 230 x 2 / 2 x 0.9 x (1 + 0.5 + 0.5), not x 1.5 x 1.5.
    let check = formula_with(
        &fight(vec![told, hit(100, 414.0), hit(200, 465.75)]),
        &tables,
    );
    assert_eq!((check.confirmed, check.unchecked), (1, 1));
}

#[test]
fn raiden_gathers_the_energy_of_the_others() {
    let (mut tables, hit) = with_skill("electro");
    let mut raiden = tables["characters"]["Skirk"].clone();
    raiden["element"] = json!("electro");
    raiden["talents"]["burst"] = json!({ "levels": [[2.0, 0.1, 0.01, 0.2]] });
    raiden["talents"]["a1"] = json!({ "levels": [[2.0]] });
    tables["characters"]["RaidenShogun"] = raiden;
    let skill = &mut tables["abilities"]["2"];
    skill["attacks"][0]["formula"] = json!(["BurstDamageDelta", "@atk", "*"]);
    skill["params"]["BurstDamageDelta"] = json!({ "start": 1.0 });
    let energy = |t: i64, of: &str, change: f64, cause: &str| {
        let (value, max) = (0.0, 80.0);
        json!({
            "t": t, "type": "energy", "of": of, "value": value, "max": max,
            "change": change, "cause": cause,
        })
    };
    let mut file = fight(vec![
        energy(100, "c2", -80.0, "burst"),
        energy(200, "c1", 3.0, "particle"),
        // Too soon after it.
        energy(300, "c1", 0.0, "particle"),
        json!({ "t": 400, "type": "press", "by": "c1", "action": "burst" }),
        // 80 x 0.2 + 2, each worth 0.1: 230 x 1.8 / 2 x 0.9.
        hit(500, 186.3),
        hit(600, 186.3 / 1.8 * 1.7),
    ]);
    file["team"][0]["key"] = json!("RaidenShogun");
    file["enemies"][0]["resistances"]["electro"] = json!(0.1);
    file["build"]["characters"][0]["key"] = json!("RaidenShogun");
    for list in ["weapons", "artifacts"] {
        let list = file["build"][list].as_array_mut().expect("a list");
        for item in list {
            item["location"] = json!("RaidenShogun");
        }
    }
    let check = formula_with(&file, &tables);
    assert_eq!((check.inferred, check.unchecked), (1, 1));

    // One more particle for each: the same for all the hits of a burst.
    let more = |points: f64| 230.0 * points * 0.1 / 2.0 * 0.9;
    // Not when it explains too few of them.
    for (damage, inferred) in [
        ([22.0, 22.0, 20.0], 2),
        ([22.0, 20.0, 20.0], 2),
        ([22.0, 21.0, 21.0], 0),
    ] {
        let events = file["events"].as_array_mut().expect("a list");
        events.truncate(4);
        let hits = (500..).step_by(100).zip(damage);
        events.extend(hits.map(|(t, points)| hit(t, more(points))));
        let check = formula_with(&file, &tables);
        assert_eq!((check.inferred, check.unchecked), (inferred, 3 - inferred));
    }

    // A particle caught with a full bar is one more, and 18 + 2 is then the usual amount.
    let events = file["events"].as_array_mut().expect("a list");
    events.truncate(3);
    events.push(energy(3300, "c1", 0.0, "particle"));
    events.push(json!({ "t": 3400, "type": "press", "by": "c1", "action": "burst" }));
    events.extend([20.0, 18.0, 18.0].map(|points| hit(3500, more(points))));
    let check = formula_with(&file, &tables);
    assert_eq!((check.inferred, check.unchecked), (1, 2));
}

#[test]
fn an_attack_of_the_character_has_the_stats_of_its_hit() {
    let mut gone = buff(0, "c1", "atk", 230.0);
    gone["until"] = json!(1000);
    // Twice the ATK.
    let check = |t: i64| {
        let check = formula(&fight(vec![
            gone.clone(),
            normal(t, "physical", 1, false, 207.0),
        ]));
        (check.inferred, check.unchecked)
    };
    assert_eq!(check(1150), (1, 0));
    assert_eq!(check(1500), (0, 1));
}

#[test]
fn gear_can_depend_on_the_enemy() {
    let mut tables = tables();
    let bonus = json!({ "stat": "damage", "value": 0.2, "maybe": true });
    tables["weapons"]["Sword"]["type"] = json!("SWORD");
    tables["weapons"]["Sword"]["always"] = json!({ "ability": 9, "levels": [[bonus]] });
    // 230 / 2 x 0.9, with 20% or not, and nothing between.
    let hits = [103.5, 124.2, 112.0];
    let hits = (1..)
        .zip(hits)
        .map(|(at, damage)| normal(at * 100, "physical", 1, false, damage));
    let check = formula_with(&fight(hits.collect()), &tables);
    assert_eq!((check.inferred, check.unchecked), (2, 1));
}

#[test]
fn only_a_summon_keeps_the_bonus_of_an_element() {
    let (mut tables, hit) = with_skill("cryo");
    let mut gone = buff(0, "c1", "cryo_damage", 0.5);
    gone["until"] = json!(1000);
    // 230 x 2 x 1.5 / 2 x 0.9.
    let late = hit(1500, 310.5);
    let file = fight(vec![gone.clone(), late.clone()]);
    assert_eq!(formula_with(&file, &tables).inferred, 1);

    tables["abilities"]["2"]["attacks"][0]["kind"] = json!("normal");
    let mut own = late;
    own["origin"] = json!("attack");
    let file = fight(vec![gone.clone(), own.clone()]);
    assert_eq!(formula_with(&file, &tables).unchecked, 1);
    own["summon"] = json!(true);
    let file = fight(vec![gone, own]);
    assert_eq!(formula_with(&file, &tables).inferred, 1);
}

#[test]
fn what_a_rule_works_out_is_not_tried_too() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["tags"] = json!(["Star"]);
    let extinction: u64 = hash(BURST).parse().expect("a number");
    for (ability, inferred) in [(2, 1), (extinction, 0)] {
        tables["characters"]["Skirk"]["own"] = json!([{
            "ability": ability, "stat": "damage", "formula": [0.5], "tags": ["Star"],
            "needs": ["a2"], "certain": false,
        }]);
        let check = formula_with(&fight(vec![hit(100, 310.5)]), &tables);
        assert_eq!(check.inferred, inferred);
    }
}

#[test]
fn melt_keeps_the_mastery_of_the_launch() {
    let gone = |stat: &str| {
        let mut gone = buff(0, "c1", stat, 1400.0);
        gone["until"] = json!(1000);
        gone
    };
    let (tables, hit) = with_skill("cryo");
    let mut melted = hit(1500, 742.095);
    melted["reaction"] = json!("melt");
    let check = formula_with(&fight(vec![gone("em"), melted]), &tables);
    assert_eq!(check.inferred, 1);

    let (mut tables, hit) = with_skill("dendro");
    tables["reaction_levels"] = json!([100.0]);
    // (230 x 2 + 1.25 x 100 x (1 + 5 x 1400 / 2600)) / 2 x 0.9.
    let mut spread = hit(1500, 414.692);
    spread["reaction"] = json!("spread");
    let mut file = fight(vec![gone("em"), spread]);
    file["enemies"][0]["resistances"]["dendro"] = json!(0.1);
    assert_eq!(formula_with(&file, &tables).unchecked, 1);
}

#[test]
fn what_is_launched_can_be_so_after_the_press() {
    let (tables, hit) = with_skill("cryo");
    let mut short = buff(600, "c1", "atk", 230.0);
    short["until"] = json!(900);
    let press = json!({ "t": 100, "type": "press", "by": "c1", "action": "skill" });
    // Twice the ATK, for 0.3 s only, long before the hit.
    let before = || vec![press.clone(), short.clone()];
    let check = |mut events: Vec<Value>| {
        events.push(hit(5000, 414.0));
        formula_with(&fight(events), &tables).inferred
    };
    assert_eq!(check(before()), 1);
    // The skill pressed again just before has launched nothing yet.
    let again = |t: i64| {
        let press = json!({ "t": t, "type": "press", "by": "c1", "action": "skill" });
        before().into_iter().chain([press]).collect()
    };
    assert_eq!((check(again(4900)), check(again(4000))), (1, 0));
}

#[test]
fn hits_added_to_a_buff_count_from_its_start() {
    let (tables, hit) = with_skill("cryo");
    let given = |t: i64, until: i64, hits: u32| {
        json!({
            "t": t, "until": until, "type": "buff", "from": "c2", "to": "c1", "hits": hits,
            "ability": "Shared",
            "stats": [{ "stat": "flat_damage", "value": 100.0, "attacks": ["skill"] }],
        })
    };
    // (230 x 2 + 100) / 2 x 0.9, then 207.
    let events = vec![
        given(0, 250, 2),
        hit(100, 252.0),
        hit(200, 252.0),
        given(250, 9000, 3),
        hit(300, 252.0),
        hit(400, 207.0),
    ];
    let check = formula_with(&fight(events), &tables);
    assert_eq!((check.confirmed, check.unchecked), (4, 0));
}

#[test]
fn a_hit_without_its_kind_can_take_a_charge() {
    let (tables, hit) = with_skill("cryo");
    let check = |other: bool, damage: f64| {
        let given = json!({
            "t": 0, "type": "buff", "from": "c2", "to": "c1", "hits": 1, "ability": "Shared",
            "stats": [{ "stat": "flat_damage", "value": 100.0, "attacks": ["skill"] }],
        });
        let mut first = hit(100, 252.0);
        first["origin"] = json!("other");
        first["ability_hash"] = json!(3);
        let mut events = vec![given];
        events.extend(other.then_some(first));
        events.push(hit(200, damage));
        let check = formula_with(&fight(events), &tables);
        (check.confirmed, check.inferred)
    };
    assert_eq!((check(false, 252.0), check(false, 207.0)), ((1, 0), (0, 0)));
    assert_eq!((check(true, 252.0), check(true, 207.0)), ((0, 1), (0, 1)));
}

#[test]
fn a_bonus_that_starts_with_a_hit_can_count() {
    let check = |t: i64, damage: f64| {
        let events = vec![
            buff(t, "c1", "damage", 0.5),
            normal(100, "physical", 1, false, damage),
        ];
        let check = formula(&fight(events));
        (check.confirmed, check.inferred)
    };
    assert_eq!((check(50, 155.25), check(50, 103.5)), ((1, 0), (0, 0)));
    assert_eq!((check(100, 155.25), check(100, 103.5)), ((0, 1), (0, 1)));
    assert_eq!((check(150, 155.25), check(150, 103.5)), ((0, 0), (1, 0)));
}

#[test]
fn a_bonus_against_some_enemies_is_tried_with_and_without() {
    let mut marked = buff(0, "c1", "crit_damage", 1.0);
    marked["only"] = json!("against");
    // 230 x 2 / 2 x 0.9, then with 200% CRIT DMG.
    let hits = [207.0, 310.5, 280.0].map(|damage| normal(5000, "physical", 1, true, damage));
    let check = formula(&fight([marked].into_iter().chain(hits).collect()));
    assert_eq!((check.inferred, check.unchecked), (2, 1));
}

#[test]
fn what_comes_after_the_press_does_not_raise_the_burst() {
    let energy = |t: i64, change: f64| json!({ "t": t, "type": "special_energy", "of": "c1", "value": 0, "change": change });
    let events = vec![
        energy(-200, 5.0),
        json!({ "t": -100, "type": "press", "by": "c1", "action": "burst" }),
        energy(-50, 2.0),
        energy(0, -62.0),
        // 60 points, as above.
        burst(100, 310.5),
        burst(200, 331.2),
    ];
    let check = formula(&fight(events));
    assert_eq!((check.inferred, check.unchecked), (1, 1));
}

#[test]
fn substats_are_those_of_the_rolls_and_not_the_rounded_ones() {
    let (tables, hit) = with_skill("cryo");
    let check = |mastery: f64, damage: f64| {
        let mut melted = hit(100, damage);
        melted["reaction"] = json!("melt");
        let mut file = fight(vec![melted]);
        let worn = &mut file["build"]["artifacts"][1]["substats"];
        *worn = json!([{ "key": "eleMas", "value": mastery }]);
        formula_with(&file, &tables).confirmed
    };
    let melt = |em: f64| 230.0 * 2.0 / 2.0 * 0.9 * 1.5 * (1.0 + 2.78 * em / (em + 1400.0));
    // Two rolls of 16.32.
    assert_eq!((check(33.0, melt(32.64)), check(33.0, melt(33.0))), (1, 0));
    // Written in full.
    assert_eq!(check(33.1, melt(33.1)), 1);
}

fn press(t: i64, by: &str, action: &str) -> Value {
    json!({ "t": t, "type": "press", "by": by, "action": action })
}

#[test]
fn hits_gather_stacks_for_a_later_one() {
    let (mut tables, hit) = with_skill("cryo");
    let sword = "Elemental_Burst_Judgment_Ratio";
    tables["abilities"]["2"]["attacks"][0]["formula"] = json!([sword, "@atk", "*"]);
    tables["abilities"]["2"]["params"][sword] = json!({ "values": [null] });
    tables["characters"]["Skirk"]["talents"]["burst"]["levels"][0][3] = json!(30.0);
    let stacks = |count: f64| 230.0 * count / 2.0 * 0.9;
    for (count, confirmed) in [(5.0, 1), (6.0, 0), (8.0, 0)] {
        let mut events = vec![press(0, "c1", "burst")];
        // The second one comes too soon after the first.
        let times = [100, 150, 300, 500, 700, 900];
        events.extend(times.map(|t| normal(t, "physical", 1, false, 103.5)));
        events.push(hit(2000, stacks(count)));
        let (file, tables) = played_by("Eula", &fight(events), &tables);
        let check = formula_with(&file, &tables);
        let found = (check.confirmed, check.unchecked);
        assert_eq!(found, (6 + confirmed, 1 - confirmed), "{count} stacks");
    }
}

/// Shenhe's Icy Quills: each holder has its own, and her next skill takes what they gathered.
#[test]
fn each_holder_can_count_its_own_hits() {
    let (mut tables, hit) = with_skill("cryo");
    let mantras = "Buff_Talent_Level";
    let quill = "Avatar_Shenhe_ElementalArt_Attack_L";
    tables["counted_alone"] = json!([hash(quill).parse::<u64>().expect("a number")]);
    tables["characters"]["Skirk"]["talents"]["c4"] =
        json!({ "levels": [[0.05, 50.0]], "constellation": 4 });
    tables["abilities"]["3"] = json!({
        "attacks": [attack("skill", 0, "cryo", mantras)],
        "params": { mantras: { "values": [null] } },
    });
    let given = |to: &str| {
        json!({
            "t": 0, "type": "buff", "from": "c1", "to": to, "ability": quill, "hits": 2,
            "until": 1500,
            "stats": [{
                "stat": "flat_damage", "value": 100.0, "attacks": ["skill"], "elements": ["cryo"],
            }],
        })
    };
    let (with, without) = (252.0, 207.0);
    let mut last = hit(2100, 230.0 * 2.0 / 2.0 * 0.9);
    last["ability_hash"] = json!(3);
    let mut other = hit(150, 10.0);
    other["from"] = json!("c2");
    let mut events = vec![given("c1"), given("c2"), press(0, "c1", "skill"), other];
    events.extend([hit(100, with), hit(200, with), hit(300, without)]);
    events.extend([press(2000, "c1", "skill"), last]);
    let mut file = fight(events);
    file["build"]["characters"][0]["constellation"] = json!(4);
    let (file, tables) = played_by("Shenhe", &file, &tables);
    let check = formula_with(&file, &tables);
    // Nothing is known of the other character.
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (3, 1, 1)
    );
}

#[test]
fn a_file_can_end_the_last_hit_of_a_buff_too_soon() {
    let (tables, hit) = with_skill("cryo");
    let song = |t: i64, until: i64, hits: usize| {
        json!({
            "t": t, "type": "buff", "from": "c2", "to": "c1", "until": until, "hits": hits,
            "ability": "Relic_HealToDamageExtra",
            "stats": [{ "stat": "flat_damage", "value": 100.0, "attacks": ["skill"] }],
        })
    };
    let (with, without) = (252.0, 207.0);
    let hits = [
        hit(200, with),
        hit(300, with),
        hit(400, without),
        hit(500, with),
    ];
    let mut events = vec![song(0, 200, 2), song(200, 200, 1)];
    events.extend(hits);
    let check = formula_with(&fight(events), &tables);
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (2, 1, 1)
    );

    // It ends ten seconds after the first.
    let late = |t: i64| vec![song(0, 9000, 2), song(9000, 9000, 1), hit(t, with)];
    assert_eq!(formula_with(&fight(late(9500)), &tables).inferred, 1);
    assert_eq!(formula_with(&fight(late(10_500)), &tables).unchecked, 1);
}

#[test]
fn the_team_can_lend_a_reaction_bonus() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["direct"] = json!("stellar_conduct");
    // 230 x 2 x 0.9, without DEF, then half more.
    let (alone, lent) = (414.0, 621.0);
    let events = vec![
        hit(100, alone),
        press(200, "c1", "skill"),
        hit(300, lent),
        hit(30_000, lent),
        hit(30_100, alone),
    ];
    let mut file = fight(events);
    file["team"].as_array_mut().unwrap().truncate(1);
    let (file, tables) = played_by("Qiqi", &file, &tables);
    let check = formula_with(&file, &tables);
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (2, 1, 1)
    );
}

#[test]
fn the_bond_of_life_raises_a_hit() {
    let (mut tables, hit) = with_skill("cryo");
    tables["characters"]["Skirk"]["stats"]["base_hp"] = json!([1000.0, "flat"]);
    let masque = "Avatar_Arlecchino_HealToHpDebts";
    let ability = hash(masque).parse::<u64>().expect("a number");
    tables["abilities"]["2"]["attacks"][0]["added"] =
        json!([[ability, [["@atk", "Cur_HPDebts_Ratio", "*"]]]]);
    tables["abilities"][&hash(masque)] =
        json!({ "attacks": [], "params": { "Cur_HPDebts_Ratio": { "values": [null] } } });
    let hp = 1000.0;
    let bond =
        |t: i64, share: f64| json!({ "t": t, "type": "bond", "of": "c1", "value": share * hp });
    // 230 x (2 + share) / 2 x 0.9.
    let with = |share: f64| 103.5 * (2.0 + share);
    let mut told = buff(0, "c1", "flat_damage", 5000.0);
    told["ability"] = json!(masque);
    let events = vec![
        told,
        bond(0, 1.0),
        hit(100, with(1.0)),
        bond(130, 0.5),
        hit(500, with(0.5)),
        hit(600, with(1.0)),
        // The loss can come just before its hit.
        bond(990, 0.25),
        hit(1000, with(0.5)),
        hit(2000, with(0.25)),
        hit(2100, with(0.5)),
    ];
    let (file, tables) = played_by("Arlecchino", &fight(events), &tables);
    let check = formula_with(&file, &tables);
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (3, 1, 2)
    );
}

#[test]
fn the_bond_of_life_raises_a_burst_up_to_a_limit() {
    let mut tables = tables();
    let ratio = "Clorinde_Constellation_4_final_ratio";
    tables["characters"]["Skirk"]["stats"]["base_hp"] = json!([1000.0, "flat"]);
    tables["characters"]["Skirk"]["talents"]["c4"] =
        json!({ "levels": [[0.02, 2.0]], "constellation": 4 });
    tables["abilities"]["2"] = json!({
        "attacks": [attack("burst", 0, "cryo", "star")],
        "params": { "star": { "start": 2.0 }, ratio: { "values": [null] } },
    });
    tables["characters"]["Skirk"]["own"] = json!([{
        "ability": 2, "stat": "damage", "formula": [ratio], "needs": ["c4"], "certain": true,
        "tags": ["Burst"],
    }]);
    tables["abilities"]["2"]["attacks"][0]["tags"] = json!(["Burst"]);
    let cut = |t: i64, damage: f64| {
        json!({
            "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": false,
            "element": "cryo", "origin": "burst", "ability_hash": 2,
        })
    };
    let bond = |t: i64, value: f64| json!({ "t": t, "type": "bond", "of": "c1", "value": value });
    let hits = [
        cut(100, 207.0 * 1.5),
        cut(600, 207.0 * 3.0),
        cut(700, 207.0 * 3.4),
    ];
    let mut events = vec![bond(0, 250.0), bond(500, 1200.0)];
    events.extend(hits);
    let mut file = fight(events);
    file["build"]["characters"][0]["constellation"] = json!(4);
    let (file, tables) = played_by("Clorinde", &file, &tables);
    let check = formula_with(&file, &tables);
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (2, 0, 1)
    );
}

#[test]
fn an_attack_can_take_several_charges_at_once() {
    let (mut tables, hit) = with_skill("cryo");
    let param = "AttackSkill_03_Damage";
    tables["characters"]["Skirk"]["stats"]["base_def"] = json!([100.0, "flat"]);
    tables["characters"]["Skirk"]["talents"]["c1"] =
        json!({ "levels": [[6.0, 18.0, 10.0, 0.75, 5.0, 1.5]], "constellation": 1 });
    tables["abilities"]["2"]["attacks"][0]["formula"] = json!([param, "@def", "*"]);
    tables["abilities"]["2"]["params"][param] = json!({ "start": 2.0 });
    let mut hits = vec![];
    for (index, more) in [0.0, 1.5, 7.5, 9.0, 0.75].into_iter().enumerate() {
        hits.push(hit(100 * index as i64, (2.0 + more) * 100.0 / 2.0 * 0.9));
    }
    let mut file = fight(hits);
    file["build"]["characters"][0]["constellation"] = json!(1);
    let (file, tables) = played_by("Linnea", &file, &tables);
    let check = formula_with(&file, &tables);
    assert_eq!(
        (check.confirmed, check.inferred, check.unchecked),
        (0, 3, 2)
    );
}

#[test]
fn a_teammate_can_make_an_attack_with_the_talent_of_another() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["params"]["star"] =
        json!({ "changes": [["Furina", "skill", null, ["%1"]]] });
    tables["characters"]["Furina"]["talents"]["skill"] = json!({ "levels": vec![vec![2.0]; 15] });
    let mut file = fight(vec![hit(100, 207.0), hit(200, 250.0)]);
    dress_the_second(&mut file);
    let check = formula_with(&file, &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 1));
}

#[test]
fn a_buff_without_its_amount_is_tried_with_those_of_the_game() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["tags"] = json!(["Star"]);
    tables["abilities"]["2"]["params"]["each"] =
        json!({ "values": [[2, [0.2], []], [2, [0.4], []]] });
    tables["characters"]["Skirk"]["own"] = json!([{
        "ability": 2, "stat": "damage", "formula": ["each"], "tags": ["Star"],
        "needs": ["a2"], "certain": true, "told": true,
    }]);
    let mut silent = buff(0, "c1", "damage", 0.0);
    silent["stats"][0]
        .as_object_mut()
        .expect("a change")
        .remove("value");
    silent["ability_hash"] = json!(2);
    silent.as_object_mut().expect("a buff").remove("ability");
    let hits = [hit(100, 207.0 * 1.4), hit(200, 207.0 * 1.3)];
    let check = formula_with(&fight([vec![silent], hits.to_vec()].concat()), &tables);
    assert_eq!((check.inferred, check.unchecked), (1, 1));
    // An event would tell it.
    let check = formula_with(&fight(hits.to_vec()), &tables);
    assert_eq!((check.inferred, check.unchecked), (0, 2));
}

#[test]
fn a_bonus_for_a_kind_of_attack_leaves_out_those_without_its_tag() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["tags"] = json!(["Star"]);
    let mut up = buff(0, "c1", "damage", 0.5);
    up["stats"][0]["attacks"] = json!(["skill"]);
    up["ability_hash"] = json!(3);
    up.as_object_mut().expect("a buff").remove("ability");
    let limit = |tag: &str| json!({ "3": { "damage": [{ "attacks": ["skill"], "tags": [tag], "plain": true }] } });
    let hits = [hit(100, 207.0), hit(200, 207.0 * 1.5)];
    tables["limits"] = limit("Other");
    let check = formula_with(&fight([vec![up.clone()], hits.to_vec()].concat()), &tables);
    assert_eq!((check.confirmed, check.unchecked), (1, 1));
    // The tag alone does not prove that the hit has it.
    tables["limits"] = limit("Star");
    up["only"] = json!("some_attacks");
    let check = formula_with(&fight([vec![up], hits.to_vec()].concat()), &tables);
    assert_eq!((check.inferred, check.unchecked), (2, 0));
}

#[test]
fn some_formulas_need_a_constellation() {
    let (mut tables, hit) = with_skill("cryo");
    let seals = "Feiyan_ExtraAttack_Weight_Damage_Lv04";
    tables["abilities"]["2"]["attacks"][0]["formula"] = json!([seals, "@atk", "*"]);
    tables["abilities"]["2"]["params"] = json!({ seals: { "start": 2.0 } });
    let of_yanfei = |value: &Value| -> Value {
        let text = value.to_string().replace("Skirk", "Yanfei");
        serde_json::from_str(&text).expect("JSON")
    };
    let file = of_yanfei(&fight(vec![hit(100, 207.0)]));
    let check = formula_with(&file, &of_yanfei(&tables));
    assert_eq!((check.confirmed, check.unchecked), (0, 1));
}

#[test]
fn some_effects_raise_the_hit_that_starts_them() {
    let (tables, hit) = with_skill("cryo");
    let raised = |ability: &str| {
        let mut up = buff(100, "c1", "damage", 0.5);
        up["ability"] = json!(ability);
        let hits = vec![up, hit(100, 207.0 * 1.5)];
        formula_with(&fight(hits), &tables).confirmed
    };
    assert_eq!(raised("Weapon_Catalyst_Sistrum"), 1);
    assert_eq!(raised("Weapon_Sword_Widsith"), 0);
}

#[test]
fn a_reaction_can_keep_the_mastery_of_the_hit_that_triggers_it() {
    let mut tables = tables();
    tables["reaction_levels"] = json!([1000.0]);
    let reaction = json!({
        "t": 100, "type": "reaction", "from": "c1", "to": "e1", "reaction": "superconduct",
    });
    let em = |t: i64| buff(t, "c1", "em", 2000.0);
    let hit = |t: i64, damage: f64| {
        json!({
            "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": false,
            "element": "cryo",
        })
    };
    let fits = |events: Vec<Value>| {
        let check = formula_with(&fight(events), &tables);
        check.confirmed + check.inferred
    };
    let plain = 1000.0 * 1.5 * 0.9;
    assert_eq!(fits(vec![reaction.clone(), em(100), hit(150, plain)]), 1);
    assert_eq!(
        fits(vec![reaction.clone(), em(100), hit(150, plain * 9.0)]),
        1
    );
    assert_eq!(fits(vec![reaction.clone(), em(50), hit(150, plain)]), 0);
    assert_eq!(fits(vec![reaction, em(100), hit(900, plain)]), 0);
}

#[test]
fn some_attacks_only_come_soon_after_a_press() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["formula"] = json!(["EArtAttack", "@atk", "*"]);
    tables["abilities"]["2"]["params"] = json!({ "EArtAttack": { "start": 2.0 } });
    let of_ineffa = |value: &Value| -> Value {
        let text = value.to_string().replace("Skirk", "Ineffa");
        serde_json::from_str(&text).expect("JSON")
    };
    let press = json!({ "t": 100, "type": "press", "by": "c1", "action": "skill" });
    let file = fight(vec![press, hit(570, 207.0), hit(2500, 207.0)]);
    let check = formula_with(&of_ineffa(&file), &of_ineffa(&tables));
    assert_eq!((check.confirmed, check.unchecked), (1, 1));
}

#[test]
fn nefers_two_hits_are_told_apart_by_her_shadows() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["formula"] = json!(["ExAtk_ML_01_DP", "@atk", "*"]);
    tables["abilities"]["2"]["params"] = json!({ "ExAtk_ML_01_DP": { "start": 2.0 } });
    let of_nefer = |value: &Value| -> Value {
        let text = value.to_string().replace("Skirk", "Nefer");
        serde_json::from_str(&text).expect("JSON")
    };
    let shadow = |t: i64| {
        let mut shadow = hit(t, 1.0);
        shadow["ability"] = json!("Avatar_Nefer_ExtraAttack");
        shadow
            .as_object_mut()
            .expect("a hit")
            .remove("ability_hash");
        shadow
    };
    let confirmed = |shadows: &[i64]| {
        let shadows = shadows.iter().map(|t| shadow(*t));
        let file = fight(std::iter::once(hit(100, 207.0)).chain(shadows).collect());
        formula_with(&of_nefer(&file), &of_nefer(&tables)).confirmed
    };
    assert_eq!(
        (confirmed(&[]), confirmed(&[450]), confirmed(&[100, 450])),
        (1, 1, 1)
    );
    assert_eq!(confirmed(&[130]), 0);
}

/// The same with other characters.
fn renamed(value: &Value, names: &[(&str, &str)]) -> Value {
    let mut text = value.to_string();
    for (from, to) in names {
        text = text.replace(&format!("\"{from}\""), &format!("\"{to}\""));
    }
    serde_json::from_str(&text).expect("JSON")
}

#[test]
fn flat_damage_raises_the_reactions_that_it_is_for() {
    let (mut tables, _) = with_skill("cryo");
    tables["reaction_levels"] = json!([100.0]);
    tables["characters"]["Lauma"] = tables["characters"]["Furina"].clone();
    tables["characters"]["Lauma"]["ascensions"] = json!([{}, {}]);
    // (3 x 100 + 200) x 0.9, and her first passive lets it land a CRIT Hit.
    let bloom = |crit: bool, damage: f64| {
        json!({
            "t": 100, "type": "hit", "from": "c1", "to": "e1", "damage": damage, "crit": crit,
            "element": "dendro",
        })
    };
    let hymn = |reactions: Value| {
        let mut hymn = buff(0, "c1", "flat_damage", 200.0);
        hymn["stats"][0]["reactions"] = reactions;
        hymn
    };
    let check = |ascension: u32, buff: Value, hit: Value| {
        let mut file = renamed(&fight(vec![buff, hit]), &[("Furina", "Lauma")]);
        file["enemies"][0]["resistances"]["dendro"] = json!(0.1);
        let mut giver = file["build"]["characters"][0].clone();
        giver["key"] = json!("Lauma");
        giver["ascension"] = json!(ascension);
        let characters = file["build"]["characters"].as_array_mut();
        characters.expect("characters").push(giver);
        let mut sword = file["build"]["weapons"][0].clone();
        sword["location"] = json!("Lauma");
        let weapons = file["build"]["weapons"].as_array_mut();
        weapons.expect("weapons").push(sword);
        formula_with(&file, &tables).inferred
    };
    let blooms = json!(["bloom", "burgeon", "hyperbloom"]);
    assert_eq!(check(0, hymn(blooms.clone()), bloom(false, 450.0)), 1);
    assert_eq!(
        check(0, hymn(json!(["lunar_bloom"])), bloom(false, 450.0)),
        0
    );
    assert_eq!(check(1, hymn(blooms.clone()), bloom(true, 900.0)), 1);
    assert_eq!(check(0, hymn(blooms), bloom(true, 900.0)), 0);
}

#[test]
fn the_sword_of_eula_counts_her_hits() {
    let (mut tables, hit) = with_skill("cryo");
    let param = "Elemental_Burst_Judgment_Ratio";
    tables["abilities"]["3"] = json!({
        "attacks": [attack("burst", 0, "cryo", param)], "params": { param: { "values": [] } },
    });
    tables["characters"]["Skirk"]["talents"]["burst"]["levels"][0][3] = json!(30.0);
    let press = json!({ "t": 0, "type": "press", "by": "c1", "action": "burst" });
    let of = |t: i64, ability: Value, damage: f64| {
        let mut hit = hit(t, damage);
        (hit["ability_hash"], hit["origin"]) = (ability, json!("burst"));
        hit
    };
    let first: u64 = hash("Avatar_Eula_ElementalBurst_Attack")
        .parse()
        .expect("a number");
    // Not the burst's own hit, nor one that comes too soon after another, nor the last one.
    let hits = [500, 1000, 1050, 2000, 4700].map(|t| hit(t, 207.0));
    let confirmed = |count: f64| {
        let mut events = vec![press.clone(), hits[0].clone(), of(800, json!(first), 1.0)];
        events.extend(hits[1..].iter().cloned());
        events.push(of(5000, json!(3), 103.5 * count));
        let eula = [("Skirk", "Eula")];
        let (file, tables) = (renamed(&fight(events), &eula), renamed(&tables, &eula));
        formula_with(&file, &tables).confirmed - 5
    };
    assert_eq!([1.0, 2.0, 3.0].map(confirmed), [0, 1, 0]);
}

#[test]
fn what_an_object_raises_is_only_its_own() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["tags"] = json!(["Star"]);
    for (ability, damage) in [(2, 310.5), (9, 207.0)] {
        tables["characters"]["Skirk"]["own"] = json!([{
            "ability": ability, "stat": "damage", "formula": [0.5], "tags": ["Star"],
            "certain": true, "alone": true,
        }]);
        assert_eq!(
            formula_with(&fight(vec![hit(100, damage)]), &tables).confirmed,
            1
        );
    }
}

#[test]
fn deathmatch_is_known_against_one_enemy() {
    let (tables, hit) = with_skill("cryo");
    let names = [("Sword", "Deathmatch")];
    // (230 + 150 x 0.24) x 2 / 2 x 0.9.
    let mut file = renamed(&fight(vec![hit(100, 239.4)]), &names);
    let tables = renamed(&tables, &names);
    assert_eq!(formula_with(&file, &tables).confirmed, 1);
    let second = json!({ "ref": "e2", "level": 1, "resistances": { "cryo": 0.1 } });
    file["enemies"]
        .as_array_mut()
        .expect("enemies")
        .push(second);
    assert_eq!(formula_with(&file, &tables).unchecked, 1);
}

#[test]
fn an_amount_can_follow_a_stat_of_who_gives_it() {
    let (mut tables, hit) = with_skill("cryo");
    tables["abilities"]["2"]["attacks"][0]["tags"] = json!(["Star"]);
    tables["characters"]["Skirk"]["talents"]["a1"] = json!({ "levels": [[0.1]], "ascension": 1 });
    tables["limits"] = json!({ "3": { "flat_damage": [
        { "attacks": ["skill"], "tags": ["Star"], "live": ["@atk", "a1%1", "*"] },
    ] } });
    // A tenth of 230, then of 330.
    let mut flat = buff(0, "c1", "flat_damage", 23.0);
    flat["from"] = json!("c1");
    flat["ability_hash"] = json!(3);
    let more = buff(150, "c1", "atk", 100.0);
    let with = |atk: f64, flat: f64| (atk * 2.0 + flat) * 0.45;
    let hits = [hit(100, with(230.0, 23.0)), hit(200, with(330.0, 33.0))];
    let check = formula_with(
        &fight([vec![flat.clone(), more.clone()], hits.to_vec()].concat()),
        &tables,
    );
    assert_eq!((check.confirmed, check.unchecked), (2, 0));
    let hits = vec![flat, more, hit(200, with(330.0, 43.0))];
    assert_eq!(formula_with(&fight(hits), &tables).unchecked, 1);
}

#[test]
fn a_bonus_can_be_worked_out_late() {
    let (mut tables, hit) = with_skill("cryo");
    let raised = json!({ "stat": "damage", "value": null, "formula": ["@atk", 0.001, "*"] });
    let check = |ability: u64, t: i64, bonus: f64, tables: &mut Value| {
        tables["weapons"]["Sword"]["always"] = json!({ "ability": ability, "levels": [[raised]] });
        let more = buff(500, "c1", "atk", 100.0);
        let file = fight(vec![more, hit(t, 330.0 * 0.9 * (1.0 + bonus))]);
        formula_with(&file, tables).unchecked
    };
    // Furina's second passive.
    let paced = 4_183_357_154;
    for (ability, t, bonus, unchecked) in [
        (paced, 1400, 0.23, 0),
        (paced, 1400, 0.33, 0),
        (paced, 1400, 0.28, 1),
        (paced, 1600, 0.23, 1),
        (paced, 1600, 0.33, 0),
        (3, 1400, 0.23, 1),
    ] {
        let found = check(ability, t, bonus, &mut tables);
        assert_eq!(found, unchecked, "{ability} {t} {bonus}");
    }
}

#[test]
fn some_amounts_do_not_add_up() {
    let (tables, hit) = with_skill("cryo");
    let given = |ability: &str| {
        let mut buffs = [0.26, 0.13].map(|value| buff(0, "c1", "damage", value));
        for buff in &mut buffs {
            buff["ability"] = json!(ability);
        }
        buffs.to_vec()
    };
    let check = |ability: &str, times: f64| {
        let events = [given(ability), vec![hit(100, 207.0 * times)]].concat();
        formula_with(&fight(events), &tables).confirmed
    };
    assert_eq!(check("Weapon_Catalyst_Nicole", 1.26), 1);
    assert_eq!(check("Weapon_Catalyst_Nicole", 1.39), 0);
    assert_eq!(check("Another", 1.39), 1);
}

#[test]
fn what_is_left_behind_can_take_its_stats_late() {
    let (tables, hit) = with_skill("electro");
    let mut left = hit(6000, 207.0);
    left["summon"] = json!(true);
    let mut early = buff(0, "c1", "atk", 100.0);
    early["until"] = json!(1800);
    let later = buff(3000, "c1", "atk", 200.0);
    let mut file = fight(vec![early, press(0, "c1", "burst"), later, left]);
    file["enemies"][0]["resistances"]["electro"] = json!(0.1);
    assert_eq!(formula_with(&file, &tables).unchecked, 1);
    let (file, tables) = played_by("Fischl", &file, &tables);
    assert_eq!(formula_with(&file, &tables).inferred, 1);
}

#[test]
fn furinas_guests_count_who_has_enough_hp() {
    let swapped = |value: &Value| {
        let text = value.to_string().replace("\"Furina\"", "\"Other\"");
        serde_json::from_str::<Value>(&text.replace("\"Skirk\"", "\"Furina\"")).expect("JSON")
    };
    let mut tables = tables();
    let formula = json!(["n1", "@atk", "*", "ExtraDMGRatio", "*"]);
    let attacks = &mut tables["abilities"][hash(NORMAL)];
    attacks["attacks"][0]["formula"] = formula;
    attacks["params"]["ExtraDMGRatio"] = json!({
        "values": [[1, [1.0], []], [1, [1.1], []], [1, [1.2], []], [1, [1.3], []]],
    });
    let hp = |t: i64, of: &str, value: f64| json!({ "t": t, "type": "hp", "of": of, "value": value, "max": 100.0 });
    let check = |events: &[Value], ratio: f64| {
        let mut hit = normal(5000, "physical", 1, false, 103.5 * ratio);
        hit["gadget"] = json!(41_089_016);
        let file = fight(events.iter().cloned().chain([hit]).collect());
        let check = formula_with(&swapped(&file), &swapped(&tables));
        check.confirmed + check.inferred
    };
    let accepted = |events: &[Value]| [1.0, 1.1, 1.2, 1.3].map(|ratio| check(events, ratio) == 1);
    let both = [hp(0, "c1", 100.0), hp(0, "c2", 51.0)];
    assert_eq!(accepted(&both), [false, false, true, false]);
    // What the attack takes comes after the count.
    let [one, two] = both;
    let taken = [one.clone(), two.clone(), hp(4800, "c2", 49.0)];
    assert_eq!(accepted(&taken), [false, false, true, false]);
    let low = [one.clone(), two.clone(), hp(3000, "c2", 49.0)];
    assert_eq!(accepted(&low), [false, true, false, false]);
    let close = [one.clone(), two, hp(4500, "c2", 49.0)];
    assert_eq!(accepted(&close), [false, true, true, false]);
    assert_eq!(accepted(slice::from_ref(&one)), [true; 4]);
    assert_eq!(accepted(&[one, hp(4500, "c2", 49.0)]), [true; 4]);
}

#[test]
fn a_burst_waits_for_its_cooldown() {
    let mut tables = tables();
    tables["cooldowns"] = json!({
        "talents": { "7": { "kind": "burst", "seconds": 15.0 } },
        "anyone": { "burst": [["Furina", 2]] },
    });
    let file = |second: i64| {
        let uses = [0, second].into_iter().flat_map(|t| {
            [
                json!({ "t": t, "type": "press", "by": "c1", "action": "burst", "skill": 7 }),
                // Mashed: nothing came out.
                json!({ "t": t + 900, "type": "press", "by": "c1", "action": "burst", "skill": 7 }),
                json!({
                    "t": t + 1000, "type": "energy", "of": "c1", "value": 0, "max": 60,
                    "change": -60, "cause": "burst",
                }),
            ]
        });
        let mut file = fight(uses.collect());
        file["mode"] = json!({ "type": "stygian" });
        file
    };
    let check = |file: &Value, tables: &Value| {
        let file = fight_engine::read(&file.to_string()).expect("a valid file");
        let tables = Tables::read(&tables.to_string()).expect("valid tables");
        let report = fight_engine::check_with(&file, &tables);
        let check = report.topic(Topic::Cooldowns).expect("a check");
        (check.confirmed, check.unchecked, check.findings.len())
    };
    assert_eq!(check(&file(15_000), &tables), (1, 0, 0));
    // The gear of the other one is not in the file: nobody knows their constellation.
    assert_eq!(check(&file(13_000), &tables), (0, 1, 0));
    tables["cooldowns"]["anyone"] = json!({});
    assert_eq!(check(&file(13_000), &tables), (0, 0, 1));
    tables["cooldowns"]["talents"]["7"]["shortened"] = json!([["Skirk", 1]]);
    assert_eq!(check(&file(13_000), &tables), (0, 0, 1));
    for mode in [json!({ "type": "abyss", "floor": 12 }), json!(null)] {
        let mut file = file(13_000);
        file["mode"] = mode;
        assert_eq!(check(&file, &tables), (0, 1, 0));
    }
}

#[test]
fn a_skill_waits_for_its_cooldown() {
    let mut tables = tables();
    tables["cooldowns"] = json!({
        "talents": {
            "8": { "kind": "skill", "seconds": 10.0 },
            "9": { "kind": "skill", "seconds": 10.0 },
            "10": { "kind": "skill", "seconds": 10.0, "charges": 2 },
        },
        "anyone": {},
        "gear": ["SacrificialSword"],
    });
    let start = |t: i64, skill: u64| json!({ "t": t, "type": "cooldown", "of": "c1", "action": "skill", "skill": skill, "start": true });
    let change = |t: i64, what: &str, value: Value| {
        let mut event = json!({ "t": t, "type": "cooldown", "of": "c1", "action": "skill" });
        event[what] = value;
        event
    };
    let weapon = |key: &str| json!([{ "key": key, "level": 90, "ascension": 6, "refinement": 1, "location": "Skirk" }]);
    let check = |events: Vec<Value>, key: &str| {
        let mut file = fight(events);
        file["mode"] = json!({ "type": "stygian" });
        file["build"]["weapons"] = weapon(key);
        let file = fight_engine::read(&file.to_string()).expect("a valid file");
        let tables = Tables::read(&tables.to_string()).expect("valid tables");
        let report = fight_engine::check_with(&file, &tables);
        let check = report.topic(Topic::Cooldowns).expect("a check");
        (check.confirmed, check.unchecked, check.findings.len())
    };
    let usual = "Other";
    assert_eq!(check(vec![start(0, 8), start(9_800, 8)], usual), (1, 0, 0));
    assert_eq!(check(vec![start(0, 8), start(7_000, 8)], usual), (0, 0, 1));
    assert_eq!(
        check(vec![start(0, 8), start(7_000, 8)], "SacrificialSword"),
        (0, 1, 0)
    );
    // Two at once are a single use.
    let both = [0, 7_000].map(|t| [start(t, 8), start(t, 9)]).concat();
    assert_eq!(check(both, usual), (0, 0, 1));
    for (what, value, expected) in [
        ("reset", json!(true), (1, 0, 0)),
        ("seconds", json!(-3.0), (1, 0, 0)),
        ("seconds", json!(-2.0), (0, 0, 1)),
        ("share", json!(-0.3), (1, 0, 0)),
        // By how much is not known.
        ("ability", json!("Talent"), (0, 1, 0)),
    ] {
        let events = vec![start(0, 8), change(500, what, value), start(7_000, 8)];
        assert_eq!(check(events, usual), expected, "{what}");
    }
    let charges = |third| vec![start(0, 10), start(2_000, 10), start(third, 10)];
    assert_eq!(check(charges(10_000), usual), (2, 0, 0));
    assert_eq!(check(charges(8_000), usual), (1, 0, 1));
}
