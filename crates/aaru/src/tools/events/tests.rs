use std::collections::BTreeSet;

use aaru_core::account::Progress;
use aaru_core::account::roster::Roster;
use aaru_core::combat::Element;
use aaru_core::combat::buffs::{Limits, Stacks, Stat};
use chrono::DateTime;

use super::super::tests::{AVATAR, a_fight};

use super::*;
use crate::settings::Settings;

const OTHER: u64 = 10_000_087;

fn kinds(events: &[Event]) -> Vec<&'static str> {
    events.iter().map(|(kind, _)| *kind).collect()
}

/// A made-up account: two characters, one of them with an artifact.
pub fn an_account() -> Model {
    let mut model = Model::new(&Settings::default()).unwrap();
    model.roster = wearing(&[1, 3], &[2]);
    model
}

/// What each of the two characters wears.
fn wearing(first: &[u64], second: &[u64]) -> Roster {
    let character = |avatar: u64, equipped: &[u64]| {
        json!({
            "avatar": avatar, "guid": avatar, "level": 21, "experience": 12, "ascension": 1,
            "constellations": 0, "friendship": 7, "depot": 1, "talents": [1, 1, 1],
            "base_talents": [1, 1, 1], "stats": {}, "equipped": equipped,
        })
    };
    let weapon = |id: u64| {
        json!({ "Weapon": {
            "id": id, "level": 90, "experience": 5, "ascension": 6, "refinement": 1,
            "locked": true,
        } })
    };
    serde_json::from_value(json!({
        "characters": [character(AVATAR, first), character(OTHER, second)],
        "items": {
            "1": weapon(14511),
            "2": weapon(14514),
            "3": { "Artifact": {
                "id": 23684, "level": 1, "main": 10001, "subs": [501_221, 501_201],
                "inactive_subs": [501_231], "locked": false,
            } },
        },
        "stacks": { "5": { "id": 104_003, "count": 5 } },
        "wallet": { materials::MORA.to_string(): 350 },
    }))
    .unwrap()
}

/// Then an area explored, an achievement done and a wish made.
pub fn with_gains(mut model: Model) -> Model {
    let area = AREAS[0];
    let achievement = TABLE.achievements[0].id;
    model.account.exploration = [(area.id, area.total)].into();
    let done = Progress {
        done: true,
        rewarded: Some(false),
        at: None,
        current: 1,
    };
    model.account.achievements = [(achievement, done)].into();
    let wish = wishes::Wish {
        id: 5,
        gacha: 301,
        time: DateTime::from_timestamp(1_798_390_861, 0)
            .unwrap()
            .naive_utc(),
        stars: 5,
        item: AVATAR,
        name: String::new(),
        pity: Some(76),
        live: true,
        radiance: None,
    };
    model.wishes.wishes = vec![wish];
    model
}

fn gains() -> Vec<Event> {
    let model = an_account();
    let words = Words::load(Lang::English).unwrap();
    let area = AREAS[0];
    let mut before = Known::new(&model, 1, Instant::now());
    before.explored = [(area.id, 1)].into();
    before.done = [0].into();
    before.items = [(materials::MORA, 100)].into();
    let level = |level| Level {
        level,
        ascension: 1,
        constellations: 0,
        depot: 1,
        talents: [1; 3],
    };
    before.characters = [(AVATAR, level(20)), (OTHER, level(21))].into();
    before.worn.remove(&AVATAR);
    let model = with_gains(model);
    let now = Known::new(&model, 1, Instant::now());
    assert!(level(21).above(&level(20)) && !level(20).above(&level(20)));
    // Resonating with an element that has more constellations raises nothing.
    let other = |depot| Level {
        depot,
        constellations: 6,
        ..level(20)
    };
    assert!(!other(2).above(&level(20)) && other(1).above(&level(20)));
    let events = gained(&before, &now, &model, &words);
    assert_eq!(events[0].1["explored"], 1.0);
    assert_eq!(events[2].1["pity"], 76);
    let last: Vec<_> = kinds(&events).into_iter().skip(3).collect();
    assert_eq!(last, ["item", "item", "character", "gear"]);
    assert_eq!(events[3].1["gained"], 250);
    assert_eq!(
        (&events[5].1["level"], &events[5].1["new"]),
        (&json!(21), &json!(false))
    );
    let gear = &events[6].1;
    assert_eq!(gear["weapon"]["refinement"], 1);
    let artifact = &gear["artifacts"][0];
    assert_eq!(
        (&artifact["slot"], &artifact["level"]),
        (&json!("flower"), &json!(0))
    );
    assert_eq!(artifact["substats"].as_array().unwrap().len(), 2);
    assert_eq!(artifact["locked_substats"].as_array().unwrap().len(), 1);
    // The same again is nothing new.
    assert!(gained(&now, &now, &model, &words).is_empty());
    events
}

pub fn every_event(names: &Names) -> Vec<Value> {
    let mut follower = Follower::default();
    let mut events = follower.look([a_fight()].iter(), (names, Lang::English), i64::MAX);
    events.extend(gains());
    let told: BTreeSet<_> = kinds(&events).into_iter().collect();
    let all = aaru_core::local::server::EVENTS.into_iter();
    let states = ["state", "fight", "fight_end"];
    let all: BTreeSet<_> = all.filter(|kind| !states.contains(kind)).collect();
    assert_eq!(told, all);
    events.into_iter().map(|(_, event)| event).collect()
}

#[test]
fn a_fight_is_told_once_with_its_corrections() {
    let names = Names::load(Lang::English).unwrap();
    let mut follower = Follower::default();
    let mut fight = a_fight();
    let mut look =
        |fight: &Fight| follower.look([fight.clone()].iter(), (&names, Lang::English), i64::MAX);
    let first = look(&fight);
    assert_eq!(first[0].1["t"], -1000);
    assert_eq!(first.iter().filter(|(kind, _)| *kind == "hit").count(), 3);
    assert!(look(&fight).is_empty());

    // The server corrects a hit, and the skill turns out to be held.
    fight.hits[1].damage = 10.0;
    fight.casts[0].held = true;
    let corrected = look(&fight);
    assert_eq!(kinds(&corrected), ["action", "hit"]);
    let told = |id: &Value| first.iter().any(|(_, event)| event["id"] == *id);
    assert!(corrected.iter().all(|(_, event)| told(&event["id"])));
    assert_eq!(corrected[0].1["held"], true);
    assert_eq!(corrected[1].1["damage"], 10.0);

    // It takes the hit back, while another one lands.
    let mut hit = fight.hits.pop().unwrap();
    hit.at += 100;
    hit.element = Element::Physical;
    fight.hits.push(hit);
    let events = look(&fight);
    let cancelled: Vec<_> = events.iter().map(|(_, e)| &e["cancelled"]).collect();
    assert_eq!(cancelled, [true, false]);
    assert_eq!(events[0].1["id"], corrected[1].1["id"]);
    assert!(!told(&events[1].1["id"]));
    assert_eq!(events[1].1["element"], "physical");
}

#[test]
fn a_buff_is_told_again_when_it_ends() {
    let names = Names::load(Lang::English).unwrap();
    let mut follower = Follower::default();
    let mut fight = a_fight();
    let mut look = |fight: &Fight, now| {
        let events = follower.look([fight.clone()].iter(), (&names, Lang::English), now);
        (events, follower.waiting)
    };
    fight.buffs[0].end = None;
    let (events, _) = look(&fight, 1_004_000);
    let buff = events.iter().find(|(kind, _)| *kind == "buff").unwrap();
    let id = &buff.1["id"];
    assert!(buff.1["until"].is_null());
    // One hit before it, one after: it was on the enemy already.
    let hits = events.iter().filter(|(kind, _)| *kind == "hit");
    let with: Vec<_> = hits.map(|(_, hit)| hit["buffs"] == json!([id])).collect();
    assert_eq!(with, [false, true, true]);

    // It may be back at once.
    fight.buffs[0].end = Some(1_005_000);
    let (events, waiting) = look(&fight, 1_005_100);
    assert!(events.is_empty() && waiting);
    let (events, waiting) = look(&fight, 1_005_500);
    assert_eq!(kinds(&events), ["buff"]);
    assert_eq!((&events[0].1["id"], waiting), (id, false));
    assert_eq!(events[0].1["until"], 5000);

    // The amount changes: no doubt about the end of the one before.
    let mut next = fight.buffs[0].clone();
    fight.buffs[0].end = Some(1_006_000);
    (next.at, next.end) = (1_006_000, None);
    fight.buffs.push(next);
    let (events, waiting) = look(&fight, 1_006_000);
    assert_eq!((kinds(&events).len(), waiting), (2, false));
    assert!(events.iter().any(|(_, buff)| buff["until"] == 6000));
}

#[test]
fn a_buff_for_one_hit_ends_with_it() {
    let names = Names::load(Lang::English).unwrap();
    let mut follower = Follower::default();
    let mut fight = a_fight();
    let hit = fight.hits[0].clone();
    let mut buff = fight.buffs[0].clone();
    (buff.at, buff.end, buff.target) = (hit.at - 100, None, hit.owner);
    buff.stats = vec![(Stat::FlatDamage, Some(3500.0))];
    buff.bonus = Some(Limits {
        on_field: None,
        stacks: Some(Stacks {
            count: Some(1),
            shared: false,
            since: buff.at,
        }),
        ..Limits::default()
    });
    fight.buffs = vec![buff];
    let events = follower.look([fight].iter(), (&names, Lang::English), hit.at + 100);
    let told = events.iter().find(|(kind, _)| *kind == "buff").unwrap();
    assert_eq!(told.1["hits"], 1);
    assert_eq!(told.1["until"], 0);
    let stat = json!({ "stat": "flat_damage", "value": 3500.0 });
    assert_eq!(told.1["stats"], json!([stat]));
    let hits = events.iter().filter(|(kind, _)| *kind == "hit");
    let with: Vec<_> = hits
        .map(|(_, hit)| hit["buffs"] == json!([told.1["id"]]))
        .collect();
    assert_eq!(with, [true, false, false]);
}

#[test]
fn the_end_of_a_fight_is_told_when_the_next_one_starts() {
    let names = Names::load(Lang::English).unwrap();
    let mut follower = Follower::default();
    let mut first = a_fight();
    follower.look([first.clone()].iter(), (&names, Lang::English), i64::MAX);
    let mut last = first.hits[0].clone();
    last.at += 5000;
    first.hits.push(last.clone());
    let mut second = Fight::default();
    last.at += 90_000;
    second.hits.push(last);
    let events = follower.look(
        [first.clone(), second.clone()].iter(),
        (&names, Lang::English),
        i64::MAX,
    );
    let fights: Vec<_> = events.iter().map(|(_, e)| e["fight"].as_i64()).collect();
    assert_eq!(fights, [first.started(), second.started()]);
    // Not in this fight's list of enemies.
    assert!(events[1].1["to"].is_null());
}

#[test]
fn what_the_login_brings_is_not_a_gain() {
    let mut model = Model::new(&Settings::default()).unwrap();
    let words = Words::load(Lang::English).unwrap();
    let area = AREAS[0];
    let mut gains = Gains::default();
    let mut look = |uid, points, wait| {
        model.account.exploration.insert(area.id, points);
        if wait && let Some(known) = &mut gains.0 {
            known.since = known.since.checked_sub(LOGIN).unwrap();
        }
        gains.follow(uid, &model, &words).len()
    };
    let half = area.total / 2;
    assert_eq!(look(Some(1), 0, false), 0);
    assert_eq!(look(Some(1), half, false), 0);
    assert_eq!(look(Some(1), half, true), 0);
    assert_eq!(look(Some(1), area.total, false), 1);
    // The game is closed, then someone else plays.
    assert_eq!(look(None, area.total, false), 0);
    assert_eq!(look(Some(2), half, false), 0);
    assert_eq!(look(Some(1), area.total, true), 0);
}

#[test]
fn what_is_worn_is_told_when_it_changes() {
    let mut model = an_account();
    let words = Words::load(Lang::English).unwrap();
    let mut gains = Gains::default();
    assert!(gains.follow(Some(1), &model, &words).is_empty());
    let known = gains.0.as_mut().unwrap();
    known.since = known.since.checked_sub(LOGIN * 2).unwrap();
    let mut look = |model: &Model| {
        let events = gains.follow(Some(1), model, &words);
        assert!(events.iter().all(|(kind, _)| *kind == "gear"));
        let worn = |(_, e): &Event| (e["character"]["id"].as_u64(), e["weapon"]["id"].as_u64());
        events.iter().map(worn).collect::<Vec<_>>()
    };
    assert!(look(&model).is_empty());

    // Halfway through a swap, nobody is left without a weapon.
    model.roster = wearing(&[1, 3], &[]);
    assert!(look(&model).is_empty());
    model.roster = wearing(&[2, 3], &[1]);
    let both = [(Some(AVATAR), Some(14514)), (Some(OTHER), Some(14511))];
    assert_eq!(look(&model), both);
    assert!(look(&model).is_empty());

    // An artifact taken off.
    model.roster = wearing(&[2], &[1]);
    assert_eq!(look(&model), both[..1]);
}
