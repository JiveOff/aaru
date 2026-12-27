//! Replays the sequences seen on 7.3, with rebuilt messages.

use aaru_core::decoder::Direction::{Received, Sent};
use aaru_core::endgame::Endgame;
use aaru_core::lang::Lang;
use aaru_core::protocol::*;
use aaru_core::tracker::Tracker;
use aaru_core::zones::Zones;

fn message(fields: &[(u32, u64)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(field, value) in fields {
        for mut v in [u64::from(field) << 3, value] {
            while v >= 0x80 {
                out.push(v as u8 | 0x80);
                v >>= 7;
            }
            out.push(v as u8);
        }
    }
    out
}

struct Game(Tracker);

impl Game {
    fn new() -> Self {
        Self(Tracker::new(Zones::project(Lang::English).unwrap()))
    }
    fn area(&mut self, kind: u64, id: u64) {
        let m = message(&[(AREA_RSP_ID, id), (AREA_RSP_TYPE, kind)]);
        self.0.command(Received, AREA_RSP, &m);
    }
    fn scene(&mut self, id: u64) {
        self.0.command(Received, SCENE, &message(&[(SCENE_ID, id)]));
    }
    fn enter_dungeon(&mut self) {
        let m = message(&[(DUNGEON_ENTER_RSP_ID, 4483), (4, 982)]);
        self.0.command(Received, DUNGEON_ENTER_RSP, &m);
    }
    fn shown(&self) -> String {
        self.0.shown().map_or("-".to_owned(), |s| {
            format!("{} | {}", s.details, s.state.unwrap_or_default())
        })
    }
}

#[test]
fn border_crossing_drops_the_old_subzone() {
    let mut game = Game::new();
    game.scene(3);
    assert_eq!(game.shown(), "-");
    game.area(1, 5);
    game.area(2, 501);
    assert_eq!(game.shown(), "Liyue | Stone Gate");
    game.area(1, 3);
    assert_eq!(game.shown(), "Mondstadt | Windwail Highland");
}

#[test]
fn dungeon_and_back() {
    let mut game = Game::new();
    game.scene(3);
    game.area(1, 33);
    game.enter_dungeon();
    assert_eq!(game.shown(), "Fontaine | Belleau Region");
    game.scene(40783);
    assert_eq!(game.shown(), "Domain | Fontaine");
    game.scene(40783); // domain restarted
    assert_eq!(game.shown(), "Domain | Fontaine");
    game.scene(3);
    assert_eq!(game.shown(), "Fontaine | Belleau Region");
    assert!(game.0.take_unknown().is_empty());
}

#[test]
fn teapot_hides_the_zone_and_returns_to_it() {
    let mut game = Game::new();
    game.scene(3);
    game.area(1, 35);
    game.scene(2002);
    assert_eq!(game.shown(), "Serenitea Pot | ");
    game.scene(3);
    assert_eq!(game.shown(), "Fontaine | Court of Fontaine Region");
}

#[test]
fn unknown_zone_is_teyvat_and_reported_once() {
    let mut game = Game::new();
    game.area(1, 9999);
    game.area(1, 9999);
    assert_eq!(game.shown(), "Teyvat | ");
    assert_eq!(game.0.take_unknown(), ["zone 9999"]);
}

#[test]
fn sent_or_invalid_messages_are_ignored() {
    let mut game = Game::new();
    let area = message(&[(AREA_RSP_ID, 5), (AREA_RSP_TYPE, 1)]);
    game.0.command(Sent, AREA_RSP, &area);
    game.0.command(Received, AREA_RSP, &[0x18]);
    assert_eq!(game.shown(), "-");
}

#[test]
fn changing_language_keeps_the_position() {
    let mut game = Game::new();
    game.scene(3);
    game.area(1, 5);
    game.area(2, 501);
    game.0.set_zones(Zones::project(Lang::French).unwrap());
    assert_eq!(game.shown(), "Liyue | Porte de Pierre");
}

#[test]
fn abyss_and_theater_come_from_the_scene_alone() {
    let mut game = Game::new();
    game.scene(3);
    game.area(1, 5);
    game.scene(33920);
    assert_eq!(game.shown(), "Spiral Abyss | Floor 12 Chamber 1");
    game.scene(33921);
    assert_eq!(game.shown(), "Spiral Abyss | Floor 12 Chamber 2");
    game.scene(48001);
    assert_eq!(game.shown(), "Imaginarium Theater | ");
    assert!(game.0.take_unknown().is_empty());
    game.scene(3);
    assert_eq!(game.shown().split(" | ").next(), Some("Liyue"));
}

#[test]
fn the_stygian_boss_gives_the_battle_and_the_difficulty() {
    let block = |field: u32, body: Vec<u8>| {
        let mut out = message(&[(field, 0)]);
        // Same key, but of the "block" type, followed by its size.
        out[0] |= 2;
        *out.last_mut().unwrap() = body.len() as u8;
        out.extend(body);
        out
    };
    let level = [
        message(&[(PROP_ID, PROP_LEVEL)]),
        block(PROP_VALUE, message(&[(PROP_VALUE, 105)])),
    ];
    let entity = [
        message(&[(ENTITY_ID, 9)]),
        block(ENTITY_LEVEL, level.concat()),
        block(ENTITY_MONSTER, message(&[(ENTITY_MONSTER_ID, 26311005)])),
    ];
    let boss = block(APPEAR_ENTITY, entity.concat());

    let mut game = Game::new();
    game.scene(3);
    game.0.command(Received, APPEAR, &boss);
    assert_eq!(game.0.endgame(), None);
    game.scene(30002);
    assert!(game.shown().starts_with("Stygian Onslaught | "));
    assert_eq!(game.0.endgame(), Some(Endgame::Stygian(None)));
    game.0.command(Received, APPEAR, &boss);
    // The battle number depends on the current season.
    let shown = game.shown();
    assert!(shown.starts_with("Stygian Onslaught · Fearless"), "{shown}");
    assert!(shown.ends_with("| Chimeric Shellspinner"), "{shown}");

    // Only going back to solo returns to the waiting room.
    let member = block(TEAM_MEMBER, message(&[(1, 9)]));
    game.0.command(Received, TEAM, &member.repeat(4));
    assert_eq!(game.shown(), shown);
    game.0.command(Received, TEAM, &member);
    assert_eq!(game.0.endgame(), Some(Endgame::Stygian(None)));
}
