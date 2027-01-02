use fight_engine::{Problem, Report, Topic};
use serde_json::{Value, json};

fn fight(events: Value) -> Value {
    json!({
        "format": "genshin-fight",
        "version": 1,
        "team": [
            { "ref": "c1", "id": 1, "key": "Skirk", "special_energy": { "burst": 50 } },
            { "ref": "c2", "id": 2, "key": "Furina" },
        ],
        "enemies": [{ "ref": "e1", "id": 3 }],
        "events": events,
    })
}

fn check(file: &Value) -> Report {
    fight_engine::check(&fight_engine::read(&file.to_string()).expect("a valid file"))
}

fn problems(report: &Report) -> Vec<&Problem> {
    report.findings().map(|finding| &finding.problem).collect()
}

fn hit(t: i64, damage: f64) -> Value {
    json!({ "t": t, "type": "hit", "from": "c1", "to": "e1", "damage": damage })
}

fn hp(t: i64, value: f64) -> Value {
    json!({ "t": t, "type": "hp", "of": "e1", "value": value, "max": 1000 })
}

fn energy(t: i64, value: f64, change: f64, cause: &str) -> Value {
    json!({
        "t": t, "type": "energy", "of": "c2",
        "value": value, "max": 60, "change": change, "cause": cause,
    })
}

/// The counts of a check: confirmed, not checked.
fn counts(report: &Report, topic: Topic) -> (usize, usize) {
    let check = report.topic(topic).expect("every topic is checked");
    (check.confirmed, check.unchecked)
}

#[test]
fn the_example_of_the_format_is_consistent() {
    let text = include_str!("../../../docs/fight-format.example.json");
    let report = fight_engine::check(&fight_engine::read(text).unwrap());
    assert!(report.is_consistent(), "{:?}", problems(&report));
}

#[test]
fn refuses_other_files_and_newer_versions() {
    let mut file = fight(json!([]));
    file["version"] = json!(2);
    assert!(fight_engine::read(&file.to_string()).is_err());
    file["version"] = json!(1);
    file["format"] = json!("GOOD");
    assert!(fight_engine::read(&file.to_string()).is_err());
}

#[test]
fn ignores_what_it_does_not_know() {
    let file = fight(json!([{ "t": 0, "type": "dance", "by": "c9", "steps": [1, 2] }]));
    assert!(check(&file).is_consistent());
}

#[test]
fn hits_explain_the_hp_lost() {
    // The second loss is of two hits, and the enemy has less left than the last one deals.
    let file = fight(json!([
        hit(0, 100.0),
        hp(0, 1000.0),
        hp(40, 900.0),
        hit(500, 200.0),
        hit(510, 50.0),
        hp(540, 650.0),
        hit(900, 5000.0),
        hp(940, 0.0),
    ]));
    let report = check(&file);
    assert!(report.is_consistent(), "{:?}", problems(&report));
    assert_eq!(counts(&report, Topic::Damage), (3, 1));
}

#[test]
fn a_dummy_can_get_its_hp_back() {
    let file = fight(json!([
        hp(0, 1000.0),
        hit(0, 1500.0),
        hp(40, 10.0),
        hit(45, 30.0),
        hp(50, 1000.0),
        hit(60, 400.0),
        hp(90, 600.0),
    ]));
    let report = check(&file);
    assert!(report.is_consistent(), "{:?}", problems(&report));
    assert_eq!(counts(&report, Topic::Damage), (1, 2));
}

#[test]
fn a_dummy_can_lose_the_hp_given_for_a_test() {
    let mut given = hp(0, 5000.0);
    given["max"] = json!(5000);
    let mut hurt = hp(40, 4900.0);
    hurt["max"] = json!(5000);
    let file = fight(json!([
        given,
        hit(0, 100.0),
        hurt,
        hit(50, 30.0),
        hp(500, 1000.0)
    ]));
    let report = check(&file);
    assert!(report.is_consistent(), "{:?}", problems(&report));
    assert_eq!(counts(&report, Topic::Damage), (1, 1));
}

#[test]
fn a_boss_can_stop_at_a_share_of_its_hp() {
    // At 15%, where hits no longer count, then it loses 2% of its HP by itself.
    let boss = |t, value| {
        let mut told = hp(t, value);
        told["max"] = json!(100_000);
        told
    };
    let file = fight(json!([
        boss(0, 100_000.0),
        hit(0, 200_000.0),
        boss(40, 15_000.0),
        hit(3000, 300.0),
        boss(9000, 13_000.0),
        hit(9500, 333.3),
        boss(9540, 12_666.7),
    ]));
    let report = check(&file);
    assert!(report.is_consistent(), "{:?}", problems(&report));
    assert_eq!(counts(&report, Topic::Damage), (1, 3));
}

#[test]
fn a_shield_can_let_damage_through() {
    let mut absorbed = hit(0, 77.7);
    absorbed["type"] = json!("absorbed");
    let mut whole = absorbed.clone();
    whole["t"] = json!(500);
    let file = fight(json!([hp(0, 1000.0), absorbed, hp(40, 922.3), whole]));
    let report = check(&file);
    assert!(report.is_consistent(), "{:?}", problems(&report));
    assert_eq!(counts(&report, Topic::Damage), (1, 0));
}

#[test]
fn notices_a_changed_hit() {
    let file = fight(json!([
        hp(0, 1000.0),
        hit(0, 300.0),
        hp(40, 876.6),
        hit(2000, 50.0),
        hp(2040, 826.6),
    ]));
    let report = check(&file);
    let expected = [
        &Problem::LossWithoutDamage {
            lost: 1000.0 - 876.6,
        },
        &Problem::DamageWithoutLoss { damage: 300.0 },
    ];
    assert_eq!(problems(&report), expected);
}

#[test]
fn a_file_without_hp_is_not_suspicious() {
    let report = check(&fight(json!([hit(0, 300.0)])));
    assert!(report.is_consistent());
    assert_eq!(counts(&report, Topic::Damage), (0, 1));
}

#[test]
fn energy_adds_up() {
    let good = fight(json!([
        { "t": 0, "type": "energy", "of": "c2", "value": 57.0, "max": 60 },
        energy(10, 60.0, 3.0, "particle"),
        energy(20, 0.0, -60.0, "burst"),
    ]));
    let report = check(&good);
    assert!(report.is_consistent(), "{:?}", problems(&report));
    assert_eq!(counts(&report, Topic::Gauges), (2, 1));

    let bad = fight(json!([
        { "t": 0, "type": "energy", "of": "c2", "value": 40.0, "max": 60 },
        energy(10, 50.0, 3.0, "particle"),
        energy(20, 0.0, -50.0, "burst"),
        energy(30, 61.0, 61.0, "orb"),
    ]));
    let expected = [
        &Problem::BadSum {
            expected: 43.0,
            value: 50.0,
        },
        &Problem::BurstWithoutEnergy {
            had: 50.0,
            needed: 60.0,
        },
        &Problem::OutOfRange { value: 61.0 },
    ];
    assert_eq!(problems(&check(&bad)), expected);
}

#[test]
fn only_the_character_on_the_field_acts() {
    let file = fight(json!([
        { "t": -5000, "type": "press", "by": "c2", "action": "skill" },
        { "t": 0, "type": "swap", "to": "c1" },
        { "t": 100, "type": "press", "by": "c1", "action": "skill" },
        { "t": 1900, "type": "press", "by": "c2", "action": "burst" },
        { "t": 2000, "type": "swap", "to": "c2" },
        { "t": 9000, "type": "move", "by": "c1", "action": "dash" },
    ]));
    let report = check(&file);
    assert_eq!(counts(&report, Topic::Field), (2, 1));
    assert_eq!(
        problems(&report),
        [&Problem::NotOnField { name: "c1".into() }]
    );
}

#[test]
fn names_and_order_matter() {
    let mut stranger = hit(0, 1.0);
    stranger["from"] = json!("c9");
    let file = fight(json!([hit(10, 1.0), hit(0, 1.0), hit(20, 0.0), stranger]));
    let mut stranger_later = file.clone();
    stranger_later["events"][3]["t"] = json!(30);
    let expected = [
        &Problem::OutOfOrder,
        &Problem::BadDamage { damage: 0.0 },
        &Problem::UnknownRef { name: "c9".into() },
    ];
    assert_eq!(problems(&check(&stranger_later)), expected);
}

fn flower(level: u32, subs: &[(&str, f64)]) -> Value {
    let subs = subs
        .iter()
        .map(|(key, value)| json!({ "key": key, "value": value }));
    json!({
        "setKey": "GoldenTroupe", "slotKey": "flower", "level": level, "rarity": 5,
        "mainStatKey": "hp", "location": "Furina", "substats": subs.collect::<Vec<_>>(),
    })
}

fn geared(constellation: u32, artifacts: &[Value]) -> Value {
    let buff = |t, rank| {
        json!({
            "t": t, "type": "buff", "from": "c2", "to": "c1",
            "origin": "constellation", "origin_id": rank, "stats": [],
        })
    };
    let mut file = fight(json!([buff(0, 1), buff(1, 2)]));
    file["build"] = json!({
        "characters": [{
            "key": "Furina", "level": 90, "constellation": constellation, "ascension": 6,
            "talent": { "auto": 1, "skill": 9, "burst": 10 },
        }],
        "weapons": [{
            "key": "FavoniusSword", "level": 90, "ascension": 6, "refinement": 3,
            "location": "Furina",
        }],
        "artifacts": artifacts,
    });
    file
}

#[test]
fn a_constellation_must_be_there() {
    assert!(check(&geared(2, &[])).is_consistent());
    let report = check(&geared(1, &[]));
    let expected = Problem::MissingConstellation { needed: 2, has: 1 };
    assert_eq!(problems(&report), [&expected]);
}

#[test]
fn artifacts_come_from_rolls() {
    let good = [
        ("critRate_", 10.5),
        ("critDMG_", 14.0),
        ("atk_", 5.8),
        ("enerRech_", 11.0),
    ];
    assert!(check(&geared(2, &[flower(20, &good)])).is_consistent());

    let impossible = [
        // Too few rolls, a value no roll gives, the main stat again, too high a level.
        flower(
            20,
            &[
                ("critRate_", 3.9),
                ("critDMG_", 7.8),
                ("atk_", 5.8),
                ("def", 23.0),
            ],
        ),
        flower(0, &[("critRate_", 3.0), ("critDMG_", 7.8), ("atk_", 5.8)]),
        flower(0, &[("hp", 299.0), ("critDMG_", 7.8), ("atk_", 5.8)]),
        flower(24, &good),
    ];
    for artifact in impossible {
        let report = check(&geared(2, std::slice::from_ref(&artifact)));
        let expected = Problem::ImpossibleArtifact {
            owner: "Furina".into(),
            slot: "flower".into(),
        };
        assert_eq!(problems(&report), [&expected], "{artifact}");
    }

    let two = [flower(20, &good), flower(20, &good)];
    let expected = Problem::TwiceTheSlot {
        owner: "Furina".into(),
        slot: "flower".into(),
    };
    assert_eq!(problems(&check(&geared(2, &two))), [&expected]);
}

#[test]
fn an_effect_can_take_the_hp_of_a_character() {
    // Corrosion: no hit, and the game does not always say how much it took.
    let hp = |t: i64, value: f64| json!({ "t": t, "type": "hp", "of": "c1", "value": value, "max": 20000 });
    let mut told = hp(2000, 17000.0);
    told["change"] = json!(-500);
    told["cause"] = json!("drain");
    let file = fight(json!([
        hp(0, 20000.0),
        hp(1000, 17500.0),
        told,
        hp(3000, 0.0)
    ]));
    let report = check(&file);
    assert!(report.is_consistent(), "{:?}", problems(&report));
    assert_eq!(counts(&report, Topic::Gauges), (1, 3));
}
