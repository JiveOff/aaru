//! Rejoue les séquences observées en 7.3, avec des messages reconstruits.

use std::path::Path;

use rust_rp::decoder::Direction::{Received, Sent};
use rust_rp::protocol::*;
use rust_rp::tracker::Tracker;
use rust_rp::zones::Zones;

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
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/zones.toml");
        Self(Tracker::new(Zones::load(&path).unwrap()))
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
    assert_eq!(game.shown(), "Liyue | Porte de Pierre");
    game.area(1, 3);
    assert_eq!(game.shown(), "Mondstadt | Hauts du Mornevent");
}

#[test]
fn dungeon_and_back() {
    let mut game = Game::new();
    game.scene(3);
    game.area(1, 33);
    game.enter_dungeon();
    assert_eq!(game.shown(), "Fontaine | Région Belleau");
    game.scene(40783);
    assert_eq!(game.shown(), "Donjon | Fontaine");
    game.scene(40783); // donjon recommencé
    assert_eq!(game.shown(), "Donjon | Fontaine");
    game.scene(3);
    assert_eq!(game.shown(), "Fontaine | Région Belleau");
    assert!(game.0.take_unknown().is_empty());
}

#[test]
fn teapot_hides_the_zone_and_returns_to_it() {
    let mut game = Game::new();
    game.scene(3);
    game.area(1, 35);
    game.scene(2002);
    assert_eq!(game.shown(), "Sérénithéière | ");
    game.scene(3);
    assert_eq!(game.shown(), "Fontaine | Région de la Cour de Fontaine");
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
