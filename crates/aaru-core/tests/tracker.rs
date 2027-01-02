//! Replays the sequences seen on 7.3, with rebuilt messages.

#![expect(clippy::unwrap_used, reason = "only a test")]

use aaru_core::capture::decoder::Direction::{Received, Sent};
use aaru_core::combat::endgame::Endgame;
use aaru_core::lang::Lang;
use aaru_core::map::tracker::Tracker;
use aaru_core::map::zones::Zones;
use aaru_core::protocol::{self, PROP_LEVEL, Protocol};

fn p() -> &'static Protocol {
    protocol::current()
}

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
        let m = message(&[(p().area.id, id), (p().area.kind, kind)]);
        self.0.command(Received, p().area.command, &m);
    }
    fn scene(&mut self, id: u64) {
        self.0
            .command(Received, p().scene.command, &message(&[(p().scene.id, id)]));
    }
    fn enter_dungeon(&mut self) {
        let m = message(&[(p().dungeon.id, 4483), (4, 982)]);
        self.0.command(Received, p().dungeon.command, &m);
    }
    fn image(&self) -> String {
        let url = self.0.shown().and_then(|s| s.image).unwrap().key;
        url.rsplit('/').next().unwrap().to_owned()
    }
    fn shown(&self) -> String {
        self.0.shown().map_or("-".to_owned(), |s| {
            format!("{} | {}", s.details, s.state.unwrap_or_default())
        })
    }
}

/// A submessage of less than 128 bytes.
fn block(field: u32, body: Vec<u8>) -> Vec<u8> {
    let mut out = message(&[(field, 0)]);
    // Same key, but of the "block" type, followed by its size.
    out[0] |= 2;
    *out.last_mut().unwrap() = body.len() as u8;
    out.extend(body);
    out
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
fn only_the_open_world_has_an_area_to_explore() {
    let mut game = Game::new();
    let area = |game: &Game| game.0.shown().and_then(|s| s.area);
    game.scene(3);
    game.area(1, 5);
    game.area(2, 501);
    assert_eq!(area(&game), Some(5));
    game.enter_dungeon();
    game.scene(40783);
    assert_eq!(area(&game), None);
    game.scene(3);
    assert_eq!(area(&game), Some(5));
    game.scene(2002); // teapot
    assert_eq!(area(&game), None);
    game.scene(33920); // Abyss
    assert_eq!(area(&game), None);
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
    let area = message(&[(p().area.id, 5), (p().area.kind, 1)]);
    game.0.command(Sent, p().area.command, &area);
    game.0.command(Received, p().area.command, &[0x18]);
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
    assert_eq!(game.image(), "UI_AchievementIcon_B005.png");
    game.scene(33921);
    assert_eq!(game.shown(), "Spiral Abyss | Floor 12 Chamber 2");
    game.scene(48001);
    assert_eq!(game.shown(), "Imaginarium Theater | ");
    assert_eq!(game.image(), "UI_AchievementIcon_B006.png");
    assert!(game.0.take_unknown().is_empty());
    game.scene(3);
    assert_eq!(game.shown().split(" | ").next(), Some("Liyue"));
}

#[test]
fn the_wonderland_hides_the_place_until_the_way_back() {
    let mut game = Game::new();
    let wonderland = |game: &mut Game, state| {
        let m = message(&[(p().wonderland.state, state)]);
        game.0.command(Received, p().wonderland.command, &m);
    };
    game.scene(3);
    game.area(1, 5);
    wonderland(&mut game, 3); // lobby
    assert_eq!(game.shown(), "Miliastra Wonderland | Lobby");
    // Its own scene comes in a batch.
    let scene = block(p().union.body, message(&[(p().scene.id, 2821)]));
    let id = message(&[(p().union.id, p().scene.command.into())]);
    let batch = block(p().union.item, [scene, id].concat());
    game.0.command(Received, p().union.command, &batch);
    assert_eq!(game.shown(), "Miliastra Wonderland | Lobby");
    wonderland(&mut game, 1); // stage
    assert_eq!(game.shown(), "Miliastra Wonderland | ");
    assert_eq!(game.0.endgame(), Some(Endgame::Wonderland));
    wonderland(&mut game, 3);
    wonderland(&mut game, 6);
    game.scene(3);
    assert_eq!(game.0.endgame(), None);
    assert_eq!(game.shown().split(" | ").next(), Some("Liyue"));
    // Logged in straight into a stage: only the loading screen tells it.
    let loading = |game: &mut Game, id| {
        let info = block(p().loading.info, message(&[(p().loading.id, id)]));
        let stage = block(p().loading.stage, info);
        game.0.command(Received, p().loading.command, &stage);
    };
    loading(&mut game, 1);
    assert_eq!(game.shown(), "Miliastra Wonderland | ");
    // The other loading screens change nothing.
    game.0.command(Received, p().loading.command, &[]);
    assert_eq!(game.shown(), "Miliastra Wonderland | ");
    assert_eq!(game.0.stage(), Some(1));
    loading(&mut game, 2);
    wonderland(&mut game, 1);
    assert_eq!(game.0.stage(), Some(2));
    let image = game.0.shown().unwrap().image.unwrap();
    assert!(image.key.starts_with("https://"));
    wonderland(&mut game, 3);
    assert_eq!(game.shown(), "Miliastra Wonderland | Lobby");
    assert_eq!(game.0.stage(), None);
    // Without the message for leaving, the scene is enough.
    wonderland(&mut game, 1);
    game.scene(3);
    assert_eq!(game.0.endgame(), None);
    assert!(game.0.take_unknown().is_empty());
}

#[test]
fn the_stygian_boss_gives_the_battle_and_the_difficulty() {
    let level = [
        message(&[(p().prop.id, PROP_LEVEL)]),
        block(p().prop.value, message(&[(p().prop.value, 105)])),
    ];
    let entity = [
        message(&[(p().entity.id, 9)]),
        block(p().entity.level, level.concat()),
        block(
            p().entity.monster,
            message(&[(p().entity.monster_id, 26311005)]),
        ),
    ];
    let boss = block(p().appear.entity, entity.concat());

    let mut game = Game::new();
    game.scene(3);
    game.0.command(Received, p().appear.command, &boss);
    assert_eq!(game.0.endgame(), None);
    game.scene(30002);
    assert!(game.shown().starts_with("Stygian Onslaught | "));
    assert_eq!(game.0.endgame(), Some(Endgame::Stygian(None)));
    game.0.command(Received, p().appear.command, &boss);
    let shown = game.shown();
    assert!(shown.starts_with("Stygian Onslaught · Fearless"), "{shown}");
    assert!(shown.ends_with("| Chimeric Shellspinner"), "{shown}");

    // Only going back to solo returns to the waiting room.
    let member = block(p().team.member, message(&[(1, 9)]));
    game.0
        .command(Received, p().team.command, &member.repeat(4));
    assert_eq!(game.shown(), shown);
    game.0.command(Received, p().team.command, &member);
    assert_eq!(game.0.endgame(), Some(Endgame::Stygian(None)));
}
