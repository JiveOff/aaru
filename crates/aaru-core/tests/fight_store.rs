//! Fights kept on disk. `SAVED` is what Aaru wrote on 2026-12-27: it must stay
//! readable, whatever is added to a fight. Do not change it.

use std::fs;

use aaru_core::combat::endgame::Endgame;
use aaru_core::combat::fight_store::{delete_if, load, save};
use aaru_core::combat::origins::{Origin, hash};
use aaru_core::combat::{Element, Fight, Kind, Move, Source};

const SAVED: &str = r#"{
  "hits": [{
    "at": 1766860000000, "attacker": 33554433, "owner": 16777217,
    "source": {"Avatar": {"entity": 16777217, "avatar": 10000087, "team": true}},
    "indirect": true, "target": 20, "damage": 12345.5, "crit": true,
    "element": "Hydro", "origin": "burst", "ability": 42, "gadget": null
  }, {
    "at": 1766860001000, "attacker": 20, "owner": 20, "source": "Unattributed",
    "indirect": false, "target": 20, "damage": 10.0, "crit": false,
    "element": {"Other": 9}, "origin": "other", "ability": null, "gadget": 7
  }],
  "taken": [{
    "at": 1766860000500, "attacker": 20, "owner": 20, "source": {"Monster": 20011001},
    "indirect": false, "target": 16777217, "damage": 500.0, "crit": false,
    "element": "Physical", "origin": "other", "ability": null, "gadget": null
  }],
  "self_inflicted": [],
  "enemies": {"20": {"kind": {"Monster": 20011001}, "level": 90, "hp": 0.0, "max_hp": 12355.5}},
  "endgame": {"Abyss": {"floor": 12, "chamber": 1}},
  "team": [10000087],
  "casts": [
    {"at": 1766859999000, "avatar": 10000087, "kind": "Burst", "paid": true, "skill": 10875},
    {"at": 1766860000900, "avatar": 10000087, "kind": {"Normal": 2}, "paid": false, "skill": null}
  ],
  "distances": [{"at": 1766860000000, "avatar": 10000087, "meters": 3.5}],
  "own": {"16777217": 10000087},
  "gear": {
    "characters": [{
      "avatar": 10000087, "guid": 500, "level": 90, "ascension": 6, "constellations": 1,
      "friendship": 10, "depot": 8701, "talents": [10, 9, 10], "base_talents": [10, 9, 10],
      "stats": {"2000": 47533.0}, "equipped": [1]
    }],
    "items": {"1": {"Weapon": {
      "id": 14514, "level": 90, "ascension": 6, "refinement": 1, "locked": true
    }}}
  }
}"#;

#[test]
fn a_saved_fight_stays_readable() {
    let fight: Fight = serde_json::from_str(SAVED).unwrap();
    assert_eq!(fight.hits.len(), 2);
    assert!(matches!(
        fight.hits[0].source,
        Source::Avatar {
            avatar: 10000087,
            team: true,
            ..
        }
    ));
    assert_eq!(fight.hits[0].origin, Origin::Burst);
    assert_eq!(fight.hits[1].element, Element::Other(9));
    assert_eq!(fight.enemies[&20].kind, Kind::Monster(20011001));
    assert_eq!(fight.casts[1].kind, Move::Normal(2));
    assert_eq!(
        fight.endgame,
        Some(Endgame::Abyss {
            floor: 12,
            chamber: 1
        })
    );
    let gear = fight.gear.as_ref().unwrap();
    let character = gear.character(10000087).unwrap();
    assert_eq!(gear.weapon(character).unwrap().id, 14514);
    // Fields may be missing, or come from a later version.
    let fight: Fight = serde_json::from_str(r#"{"team": [1], "later": {}}"#).unwrap();
    assert_eq!(fight.team, [1]);
}

#[test]
fn keeps_whole_fights_until_they_are_too_old() {
    let folder = std::env::temp_dir().join(format!("fights-{}", std::process::id()));
    let old: Fight = serde_json::from_str(SAVED).unwrap();
    let mut recent = old.clone();
    recent.hits.iter_mut().for_each(|hit| hit.at += 1000);
    let at = |fight: &Fight| fight.started().unwrap();
    save(&folder, &old).unwrap();
    save(&folder, &recent).unwrap();
    // Nothing to know it by.
    save(&folder, &Fight::default()).unwrap();
    assert_eq!(load(&folder, at(&old)).unwrap(), old);
    recent.taken.clear();
    save(&folder, &recent).unwrap();
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);

    fs::write(folder.join("notes.txt"), "").unwrap();
    delete_if(&folder, |fight| fight < at(&recent));
    assert!(load(&folder, at(&old)).is_err());
    assert_eq!(load(&folder, at(&recent)).unwrap(), recent);
    assert!(folder.join("notes.txt").exists());
    fs::remove_dir_all(&folder).unwrap();
}

/// The Cryo Traveler's skill used to be saved as a burst, and the other way round.
#[test]
fn old_fights_get_the_right_button() {
    let folder = std::env::temp_dir().join(format!("buttons-{}", std::process::id()));
    let mut fight: Fight = serde_json::from_str(SAVED).unwrap();
    for (press, (skill, kind)) in fight
        .casts
        .iter_mut()
        .zip([(10127, Move::Burst), (10128, Move::Skill)])
    {
        (press.skill, press.kind, press.paid) = (Some(skill), kind, false);
    }
    save(&folder, &fight).unwrap();
    let read = load(&folder, fight.started().unwrap()).unwrap();
    let casts: Vec<_> = read.casts.iter().map(|c| (c.kind, c.paid)).collect();
    assert_eq!(casts, [(Move::Skill, false), (Move::Burst, true)]);
    fs::remove_dir_all(&folder).unwrap();
}

/// Mizuki sprinting in her drift used to count as two more skills.
#[test]
fn old_fights_forget_the_sprints_saved_as_skills() {
    let folder = std::env::temp_dir().join(format!("sprints-{}", std::process::id()));
    let mut fight: Fight = serde_json::from_str(SAVED).unwrap();
    let drift = aaru_core::combat::Cast {
        kind: Move::Skill,
        paid: false,
        skill: Some(11092),
        ..fight.casts[0]
    };
    let sprint = |at| aaru_core::combat::Cast {
        at,
        skill: Some(11094),
        ..drift
    };
    fight.casts = vec![drift, sprint(drift.at + 770), sprint(drift.at + 2090)];
    save(&folder, &fight).unwrap();
    let read = load(&folder, fight.started().unwrap()).unwrap();
    assert_eq!(read.casts, [drift]);
    fs::remove_dir_all(&folder).unwrap();
}

/// Faruzan's skill used to be saved without its origin.
#[test]
fn old_fights_get_the_right_origin() {
    let folder = std::env::temp_dir().join(format!("origins-{}", std::process::id()));
    let mut fight: Fight = serde_json::from_str(SAVED).unwrap();
    fight.hits[0].origin = Origin::Other;
    fight.hits[0].ability = Some(hash("Avatar_Faruzan_Elemental_Art"));
    // An attack with the weapon without any effect, then the sword of Raiden's burst.
    let mut attack = fight.hits[0].clone();
    (attack.ability, attack.step) = (None, Some(Move::Normal(1)));
    let mut sword = attack.clone();
    sword.element = Element::Electro;
    sword.source = Source::Avatar {
        entity: 16777217,
        avatar: 10000052,
        team: true,
    };
    fight.hits.extend([attack, sword]);
    save(&folder, &fight).unwrap();
    let read = load(&folder, fight.started().unwrap()).unwrap();
    let origins: Vec<_> = read.hits.iter().map(|h| h.origin).collect();
    let expected = [Origin::Skill, Origin::Other, Origin::Attack, Origin::Burst];
    assert_eq!(origins, expected);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_pause_is_left_out_of_what_is_exported() {
    let old: Fight = serde_json::from_str(SAVED).unwrap();
    // Saved before the pauses were kept: nothing changes.
    assert_eq!((old.pauses.len(), old.seconds()), (0, 1.0));
    let mut fight = old;
    let first = fight.started().unwrap();
    fight.hits[1].at = first + 13_000;
    assert_eq!(fight.seconds(), 13.0);
    // What comes before the first hit does not count.
    fight.pauses = vec![(first - 500, first), (first + 2000, first + 12_000)];
    let fight: Fight = serde_json::from_str(&serde_json::to_string(&fight).unwrap()).unwrap();
    assert_eq!(fight.seconds(), 3.0);
    let names = aaru_core::names::Names::load(aaru_core::lang::Lang::English).unwrap();
    let file = aaru_core::export::fight_file::export(&fight, &names, false);
    let file: serde_json::Value = serde_json::from_str(&file.unwrap().unwrap()).unwrap();
    let events = file["events"].as_array().unwrap();
    assert_eq!(events.last().unwrap()["t"], 3000);
}
