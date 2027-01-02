use super::packets::{LOADED_MS, LOADING_MS, REOPENED_MS};
use super::*;
use crate::capture::decoder::Direction;
use crate::map::Kind;

fn key(field: u32, kind: u32) -> Vec<u8> {
    let mut out = Vec::new();
    varint(&mut out, u64::from(field << 3 | kind));
    out
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value > 0x7f {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn int(field: u32, value: u64) -> Vec<u8> {
    let mut out = key(field, 0);
    varint(&mut out, value);
    out
}

fn float(field: u32, value: f32) -> Vec<u8> {
    [key(field, 5), value.to_le_bytes().to_vec()].concat()
}

fn message(field: u32, parts: &[Vec<u8>]) -> Vec<u8> {
    let body = parts.concat();
    let mut out = key(field, 2);
    varint(&mut out, body.len() as u64);
    [out, body].concat()
}

fn at(x: f32, z: f32) -> Vec<u8> {
    message(1, &[float(1, x), float(2, 200.), float(3, z)])
}

/// The chest opened in Sumeru when these numbers were found, guarded by a camp.
fn chest(id: u64, state: u64) -> Vec<u8> {
    let gadget = [
        int(1, 70211012),
        int(2, 133319035),
        int(3, 35002),
        int(6, state),
    ];
    let parts = [
        int(2, id),
        message(4, &[at(1324., 5888.)]),
        message(13, &gadget),
    ];
    message(7, &parts)
}

fn received(world: &mut World, at: i64, id: u16, body: &[u8]) -> bool {
    world.command(at, Direction::Received, id, body)
}

fn enters(player: u64, host: u64) -> Vec<u8> {
    [int(8, 3), int(2, player), int(13, host)].concat()
}

fn home() -> Vec<u8> {
    enters(1, 1)
}

fn in_teyvat() -> World {
    let mut world = World::default();
    received(&mut world, 0, 9390, &home());
    world
}

#[test]
fn follows_a_chest_until_it_is_opened() {
    let mut world = in_teyvat();
    assert!(received(&mut world, 1, 23648, &chest(77, 101)));
    assert_eq!(world.chests[0].state, State::Locked);
    assert!(received(&mut world, 2, 20205, &int(8, 77)));
    assert_eq!(world.chests[0].state, State::Ready);
    let opened = [int(7, 133319035), int(13, 35002), int(14, 3)].concat();
    assert!(received(&mut world, 3, 6884, &opened));
    assert_eq!(world.chests[0].opened, Some(3));
    // The server says so twice.
    let again = [int(8, 77), int(14, 102)].concat();
    assert!(!received(&mut world, 4, 20205, &again));
    assert_eq!(world.chests.len(), 1);
}

#[test]
fn tells_what_is_gathered_from_what_goes_out_of_sight() {
    let mut world = in_teyvat();
    // Neither has a group. The second one does not say its item.
    let plant = |id, gadget: &[Vec<u8>]| {
        let parts = [int(2, id), message(4, &[at(10., 20.)]), message(13, gadget)];
        message(7, &parts)
    };
    let qingxin = [int(1, 70_540_001), message(13, &[int(1, 100_031)])];
    received(&mut world, 1, 23648, &plant(5, &qingxin));
    received(&mut world, 1, 23648, &plant(6, &[int(1, 70_290_123)]));
    let mut items: Vec<_> = world.gathers().map(|gather| gather.item).collect();
    items.sort_unstable();
    assert_eq!(items, [100_031, 100_958]);
    let gone = |id, reason| [int(11, id), int(5, reason)].concat();
    received(&mut world, 2, 21033, &gone(6, 5));
    assert!(world.take_picked().is_empty());
    received(&mut world, 3, 21033, &gone(5, 6));
    let picked = world.take_picked();
    assert_eq!((picked[0].item, picked[0].at), (100_031, [10., 200., 20.]));
    assert_eq!((world.gathers().count(), world.take_picked().len()), (0, 0));
}

#[test]
fn a_locked_chest_knows_its_guards() {
    let monster = |config, x| {
        let parts = [
            int(2, 900 + config),
            message(4, &[at(x, 5888.)]),
            message(11, &[int(1, 20011201), int(2, 133319035), int(3, config)]),
        ];
        message(7, &parts)
    };
    let mut world = in_teyvat();
    assert!(!received(&mut world, 1, 23648, &monster(1, 1330.)));
    received(&mut world, 2, 23648, &chest(77, 101));
    // An ambush, then the same one again after a walk.
    assert!(received(&mut world, 3, 23648, &monster(2, 1320.)));
    assert!(!received(&mut world, 4, 23648, &monster(2, 1320.)));
    // Of the same group, but far away.
    assert!(!received(&mut world, 5, 23648, &monster(3, 1500.)));
    assert_eq!(world.chests[0].guards(), [(20011201, 2)]);
    // The chest is sent again: its guards are still known.
    received(&mut world, 6, 23648, &chest(78, 101));
    assert_eq!(world.chests[0].guards(), [(20011201, 2)]);
    received(&mut world, 7, 20205, &int(8, 78));
    assert!(world.chests[0].guards().is_empty());
}

#[test]
fn a_chest_can_be_the_reward_of_a_challenge() {
    let mut world = in_teyvat();
    // As the game does: the start first, then the chest.
    assert!(!received(&mut world, 1, 5228, &int(13, 133319035)));
    received(&mut world, 2, 23648, &chest(77, 101));
    assert!(world.chests[0].challenge);
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &chest(77, 101));
    assert!(!world.chests[0].challenge);
    let starter = [int(1, 70350083), int(2, 133319035), int(3, 9)];
    let parts = [int(2, 5), message(4, &[at(0., 0.)]), message(13, &starter)];
    assert!(received(&mut world, 2, 23648, &message(7, &parts)));
    assert!(world.chests[0].challenge);
    assert_eq!(world.challenges[0].progress, Progress::ToDo);
    // Started, failed, won, then sent again.
    for (state, progress) in [
        (201, Progress::Running),
        (0, Progress::ToDo),
        (202, Progress::Done),
    ] {
        let change = [int(8, 5), int(14, state)].concat();
        assert!(received(&mut world, 3, 20205, &change));
        assert_eq!(world.challenges[0].progress, progress);
    }
    received(&mut world, 4, 23648, &message(7, &parts));
    assert_eq!(world.challenges.len(), 1);
    assert_eq!(world.chests[0].state, State::Locked);
}

#[test]
fn every_pedestal_tells_an_old_success() {
    for pedestal in [70350082, 70350094, 70330343, 70330438, 70330658] {
        let mut world = in_teyvat();
        let starter = [int(1, pedestal), int(2, 133319035), int(3, 9), int(6, 202)];
        let parts = [int(2, 5), message(4, &[at(0., 0.)]), message(13, &starter)];
        assert!(received(&mut world, 1, 23648, &message(7, &parts)));
        assert_eq!(world.challenges[0].progress, Progress::Done, "{pedestal}");
    }
}

#[test]
fn a_seelie_waits_away_from_its_court() {
    let object = |id, kind, config, state, x| {
        let gadget = [
            int(1, kind),
            int(2, 133003411),
            int(3, config),
            int(6, state),
        ];
        let parts = [int(2, id), message(4, &[at(x, 0.)]), message(13, &gadget)];
        message(7, &parts)
    };
    let guide = object(8, 70710010, 2, 0, 100.);
    let court = object(9, 70710006, 1, 0, 50.);
    for parts in [[&guide, &court], [&court, &guide]] {
        let mut world = in_teyvat();
        for part in parts {
            assert!(received(&mut world, 1, 23648, part));
            assert_eq!(world.challenges.len(), 1);
        }
        assert_eq!(world.challenges.len(), 1);
        assert_eq!(world.challenges[0].config, 1);
        assert_eq!(world.challenges[0].task, Task::Seelie);
        assert_eq!(world.challenges[0].place()[0], 100.);
        // It moves: where it waited does not change.
        received(&mut world, 2, 23648, &object(8, 70710010, 2, 0, 70.));
        assert_eq!(world.challenges[0].place()[0], 100.);
        for (state, progress) in [(201, Progress::Running), (203, Progress::Done)] {
            let change = [int(8, 9), int(14, state)].concat();
            assert!(received(&mut world, 3, 20205, &change));
            assert_eq!(world.challenges[0].progress, progress);
            assert_eq!(world.challenges[0].place()[0], 50.);
        }
    }
}

#[test]
fn a_seelie_of_the_desert_is_known_as_soon_as_its_court_is() {
    let object = |id, kind, config, state, x| {
        let gadget = [
            int(1, kind),
            int(2, 133310463),
            int(3, config),
            int(6, state),
        ];
        let parts = [int(2, id), message(4, &[at(x, 0.)]), message(13, &gadget)];
        message(7, &parts)
    };
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &object(8, 70710010, 2, 0, 100.));
    // As saved while its court was not known, then sent once it is done.
    let saved = std::mem::take(&mut world.challenges);
    world.complete(Vec::new(), saved);
    received(&mut world, 2, 23648, &object(9, 70330331, 1, 203, 50.));
    assert_eq!(world.challenges.len(), 1);
    assert_eq!(world.challenges[0].progress, Progress::Done);
    assert_eq!(world.challenges[0].place()[0], 50.);
}

#[test]
fn a_finished_seelie_stays_finished() {
    let object = |id, kind, config, state, x| {
        let gadget = [
            int(1, kind),
            int(2, 133319035),
            int(3, config),
            int(6, state),
        ];
        let parts = [int(2, id), message(4, &[at(x, 0.)]), message(13, &gadget)];
        message(7, &parts)
    };
    let guide = object(8, 70710010, 2, 0, 100.);
    let court = |state| object(9, 70710006, 1, state, 50.);
    let opened = [int(7, 133319035), int(13, 35002), int(14, 3)].concat();
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &guide);
    // The starter of a challenge is not its court.
    received(&mut world, 1, 23648, &object(7, 70350083, 3, 0, 0.));
    assert_eq!(world.challenges.len(), 2);
    received(&mut world, 1, 23648, &court(0));
    assert_eq!(world.challenges.len(), 2);
    let seelie = |world: &World| {
        let mut all = world.challenges.iter();
        all.find(|c| c.task == Task::Seelie).unwrap().progress
    };
    // What the player marked is not what the game said.
    world.mark_challenge(133319035, 1, true);
    received(&mut world, 2, 23648, &court(0));
    assert_eq!(seelie(&world), Progress::ToDo);
    for (state, progress) in [
        (201, Progress::Running),
        (999, Progress::Running),
        (203, Progress::Done),
        (0, Progress::Done),
        (999, Progress::Done),
    ] {
        received(&mut world, 3, 20205, &[int(8, 9), int(14, state)].concat());
        assert_eq!(seelie(&world), progress);
        received(&mut world, 3, 23648, &court(state));
        assert_eq!(seelie(&world), progress);
    }

    // Its court is not known: its chest tells.
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &guide);
    received(&mut world, 2, 23648, &chest(77, 0));
    let saved = world.challenges.clone();
    assert!(received(&mut world, 3, 6884, &opened));
    assert_eq!(seelie(&world), Progress::Done);
    assert!(!received(&mut world, 4, 6884, &opened));
    // As saved by an older version.
    let mut later = World::default();
    later.complete(world.chests.clone(), saved);
    assert_eq!(seelie(&later), Progress::Done);
}

#[test]
fn a_mora_chest_that_goes_away_was_taken() {
    let gadget = [int(1, 70210105), int(2, 133401001), int(3, 1)];
    let parts = [int(2, 7), message(4, &[at(0., 0.)]), message(13, &gadget)];
    let mut world = in_teyvat();
    for (reason, state) in [(5, State::Ready), (6, State::Opened)] {
        received(&mut world, 1, 23648, &message(7, &parts));
        let gone = [int(5, reason), int(11, 7)].concat();
        received(&mut world, 2, 21033, &gone);
        assert_eq!(world.chests[0].state, state);
    }
}

#[test]
fn what_no_longer_comes_was_probably_opened() {
    // A Mora chest, an ordinary one and an oculus.
    for kind in [70210105, 70211012, 70590004] {
        no_longer_comes(kind);
    }
}

fn no_longer_comes(kind: u64) {
    let gadget = [int(1, kind), int(2, 133401001), int(3, 1)];
    let parts = [int(2, 7), message(4, &[at(0., 0.)]), message(13, &gadget)];
    let sent = message(7, &parts);
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &sent);
    let avatar = message(7, &[int(2, 5), message(10, &[int(2, 10000087)])]);
    received(&mut world, 1, 23648, &avatar);
    let walk = |world: &mut World, from: i64, x: f32| {
        (0..=6).fold(false, |changed, second| {
            let info = message(2, &[at(x, 0.), int(4, 4)]);
            let moving = message(11, &[message(4, &[int(1, 5), info]), int(5, 7)]);
            changed | world.command(from + second * 1000, Direction::Sent, 4369, &moving)
        })
    };
    // Beside it, then after a teleport: the game sends it, then does not.
    assert!(!walk(&mut world, 1000, 10.));
    received(&mut world, 9000, 9390, &home());
    assert!(world.settled().is_none());
    assert_eq!(world.chests[0].shown(), State::Ready);
    received(&mut world, 9000, 23648, &avatar);
    assert!(!walk(&mut world, 10_000, 200.));
    assert!(walk(&mut world, 20_000, 10.));
    assert_eq!(world.chests[0].shown(), State::LikelyOpened);
    assert_eq!(world.chests[0].state, State::Ready);
    serde_json::to_vec(&world.chests).unwrap();
    assert!(received(&mut world, 30_000, 23648, &sent));
    assert_eq!(world.chests[0].shown(), State::Ready);
}

#[test]
fn the_game_has_the_last_word_on_what_the_player_marks() {
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &chest(77, 101));
    let key = (133319035, 35002);
    world.mark_chest(key.0, key.1, true);
    assert_eq!(world.chests[0].state, State::Opened);
    world.mark_chest(key.0, key.1, false);
    assert_eq!(world.chests[0].state, State::Locked);
    world.mark_chest(key.0, key.1, true);
    received(&mut world, 2, 23648, &chest(77, 0));
    assert_eq!(world.chests[0].state, State::Ready);
    world.mark_chest(key.0, key.1, true);
    let opened = [int(7, key.0), int(13, key.1), int(14, 3)].concat();
    assert!(received(&mut world, 3, 6884, &opened));
    assert_eq!(world.chests[0].opened, Some(3));
    // Nothing left to take back.
    world.mark_chest(key.0, key.1, false);
    assert_eq!(world.chests[0].state, State::Opened);
}

#[test]
fn an_oculus_is_picked_up() {
    let gadget = [int(1, 70590004), int(2, 133001803), int(3, 1730)];
    let parts = [int(2, 7), message(4, &[at(0., 0.)]), message(13, &gadget)];
    let oculus = message(7, &parts);
    let mut world = in_teyvat();
    for (reason, state) in [(5, State::Ready), (6, State::Opened)] {
        received(&mut world, 1, 23648, &oculus);
        assert_eq!(world.chests[0].state, State::Ready);
        let gone = [int(5, reason), int(11, 7)].concat();
        received(&mut world, 2, 21033, &gone);
        assert_eq!(world.chests[0].state, state);
    }
    assert_eq!(world.chests[0].kind, Kind::Oculus(107001));
    // Saved like the chests.
    let json = serde_json::to_vec(&world.chests).unwrap();
    assert_eq!(
        serde_json::from_slice::<Vec<Chest>>(&json).unwrap(),
        world.chests
    );
}

#[test]
fn ignores_what_is_not_in_the_open_world() {
    let mut world = World::default();
    assert!(!received(&mut world, 1, 23648, &chest(77, 0)));
    received(&mut world, 2, 9390, &int(8, 20001));
    assert!(!received(&mut world, 3, 23648, &chest(77, 0)));
    // As a guest of someone else.
    received(&mut world, 4, 9390, &enters(2, 1));
    assert!(!received(&mut world, 5, 23648, &chest(77, 0)));
    // Nothing says whose world it is.
    received(&mut world, 5, 9390, &int(8, 3));
    assert!(!received(&mut world, 5, 23648, &chest(77, 0)));
    // Back home.
    received(&mut world, 6, 9390, &home());
    assert!(received(&mut world, 7, 23648, &chest(77, 0)));
}

#[test]
fn only_follows_the_player_s_own_characters() {
    let mut world = in_teyvat();
    let avatar = message(7, &[int(2, 5), message(10, &[int(2, 10000087)])]);
    received(&mut world, 1, 23648, &avatar);
    let moving = |id| {
        let info = message(2, &[at(10., 20.), message(2, &[float(2, 90.)])]);
        message(11, &[message(4, &[int(1, id), info]), int(5, 7)])
    };
    world.command(2, Direction::Sent, 4369, &moving(6));
    assert_eq!(world.player, None);
    world.command(3, Direction::Received, 4369, &moving(5));
    assert_eq!(world.player, None);
    // As the game sends it, in a batch.
    let batch = message(10, &[message(1, &[moving(5)]), int(10, 4369)]);
    world.command(4, Direction::Sent, 4746, &batch);
    let player = world.player.unwrap();
    assert_eq!((player.at, player.facing), ([10., 200., 20.], 0.));
    received(&mut world, 5, 9390, &home());
    assert_eq!(world.player, None);
}

#[test]
fn knows_when_the_player_only_watches() {
    let mut world = in_teyvat();
    let avatar = message(5, &[int(2, 5), message(10, &[int(2, 10000087)])]);
    received(&mut world, 1, 6295, &message(10, &[avatar]));
    let stand = |world: &mut World, now, state| {
        let info = message(2, &[at(10., 20.), int(4, state)]);
        let moving = message(11, &[message(4, &[int(1, 5), info]), int(5, 7)]);
        world.command(now, Direction::Sent, 4369, &moving);
    };
    // Not told yet.
    assert!(!world.watching(60_000));
    stand(&mut world, 1000, 2);
    assert!(!world.watching(1000 + SILENCE_MS) && world.watching(1001 + SILENCE_MS));
    // An attack can stop the position.
    world.command(2500, Direction::Sent, 20286, &[]);
    assert!(!world.watching(2500 + SILENCE_MS));
    // Back after a scene, which a dialogue may follow.
    stand(&mut world, 30_000, 2);
    assert!(world.watching(31_400));
    for now in [31_000, 32_000, 30_000 + BACK_MS] {
        stand(&mut world, now, 2);
    }
    assert!(!world.watching(30_000 + BACK_MS));

    world.command(40_000, Direction::Sent, 25063, &[]);
    stand(&mut world, 40_200, 2);
    stand(&mut world, 41_500, 2);
    assert!(world.watching(41_500));
    world.command(41_600, Direction::Sent, 26297, &[]);
    world.command(42_600, Direction::Sent, 25063, &[]);
    // A scene may follow, unless they walk.
    stand(&mut world, 42_700, 2);
    assert!(world.watching(42_700));
    stand(&mut world, 43_000, 4);
    assert!(!world.watching(43_000));
    // A step of a quest without dialogue.
    world.command(43_500, Direction::Sent, 26297, &[]);
    assert!(!world.watching(43_500));
    // The end was missed.
    world.command(50_000, Direction::Sent, 25063, &[]);
    assert!(world.watching(50_000));
    for now in [50_100, 51_100, 52_700] {
        stand(&mut world, now, 4);
    }
    assert!(!world.watching(52_700));
    // A fight starts.
    world.command(52_710, Direction::Sent, 25063, &[]);
    assert!(world.watching(52_710));
    world.command(52_720, Direction::Sent, 20286, &[]);
    assert!(!world.watching(52_720));
    stand(&mut world, 52_800, 37);
    assert!(!world.watching(60_000));
    stand(&mut world, 60_000, 2);
    assert!(!world.watching(60_000));
    world.command(60_100, Direction::Sent, 830, &int(9, 1));
    assert!(world.menu && !world.watching(60_100));
    world.command(60_200, Direction::Sent, 830, &[]);
    assert!(!world.menu);
    // A teleport, without the end of a scene after it.
    received(&mut world, 60_300, 28255, &[]);
    stand(&mut world, 60_400, 2);
    assert!(world.watching(60_400) && world.watching(63_000));
    world.command(63_000, Direction::Sent, 21559, &[]);
    assert!(world.watching(62_999 + LOADED_MS) && !world.watching(63_000 + LOADED_MS));
    stand(&mut world, 64_600, 2);
    assert!(!world.watching(64_600));
    received(&mut world, 65_000, 28255, &[]);
    assert!(world.watching(65_000) && !world.watching(65_000 + LOADING_MS));
    // The Wonderland does not tell it.
    received(&mut world, 96_000, 3661, &int(9, 1));
    assert!(!world.watching(99_000));
}

#[test]
fn keeps_what_was_saved() {
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &chest(77, 0));
    let saved = Chest {
        config: 2,
        opened: Some(9),
        state: State::Opened,
        ..world.chests[0].clone()
    };
    world.complete(vec![saved], Vec::new());
    assert_eq!(world.chests.len(), 2);
    world.leave();
    assert_eq!(world.chests.len(), 2);
}

#[test]
fn brambles_are_a_state_of_the_chest() {
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &chest(77, 104));
    assert_eq!(world.chests[0].state, State::Locked);
    assert_eq!(world.chests[0].cover, Some(Cover::Brambles));
    received(&mut world, 2, 20205, &int(8, 77));
    assert_eq!(world.chests[0].state, State::Ready);
}

#[test]
fn follows_the_wish_screen_until_its_menu_closes() {
    let mut world = World::default();
    let menu = |world: &mut World, at, open: bool| {
        let message = if open { int(9, 1) } else { Vec::new() };
        world.command(at, Direction::Sent, 830, &message);
    };
    // The pause is not the wish screen.
    menu(&mut world, 1_000, true);
    assert_eq!(world.wish_screen(1_000), None);
    assert_eq!(world.wished, None);
    menu(&mut world, 2_000, false);
    // Whichever of the two comes first.
    for (at, screen_first) in [(10_000, true), (30_000, false)] {
        if !screen_first {
            menu(&mut world, at, true);
        }
        world.command(at, Direction::Sent, 27996, &[]);
        if screen_first {
            menu(&mut world, at, true);
        }
        assert_eq!(world.wish_screen(at + 5_000), Some(at));
        menu(&mut world, at + 5_000, false);
        received(&mut world, at + 5_030, 24736, &int(15, 302));
        assert_eq!(world.wished, Some((at + 5_030, Banner::Weapon)));
        menu(&mut world, at + 5_110, true);
        menu(&mut world, at + 7_622, false);
        menu(&mut world, at + 7_622, true);
        assert_eq!(world.wish_screen(at + 9_000), Some(at));
        menu(&mut world, at + 10_000, false);
        assert_eq!(world.wish_screen(at + 10_100), Some(at));
        assert_eq!(world.wish_screen(at + 10_000 + REOPENED_MS), None);
        menu(&mut world, at + 15_000, true);
        assert_eq!(world.wish_screen(at + 15_000), None);
    }
    // A loading screen, without the end of the menu.
    world.command(50_000, Direction::Sent, 27996, &[]);
    received(&mut world, 51_000, 28255, &[]);
    assert_eq!(world.wish_screen(51_000), None);
}

#[test]
fn tells_which_enemies_die() {
    let monster = |id: u64| {
        let parts = [
            int(2, id),
            message(4, &[at(10., 20.)]),
            message(11, &[int(1, 20_011_201), int(2, 133), int(3, 7)]),
        ];
        message(7, &parts)
    };
    // A zero is not always written.
    let hp = |id: u64, value: &[u8]| {
        let prop = [int(1, 1010), value.to_vec()];
        [int(10, id), message(6, &prop)].concat()
    };
    let mut world = in_teyvat();
    received(&mut world, 1, 23648, &monster(5));
    received(&mut world, 1, 23648, &monster(6));
    received(&mut world, 2, 6587, &hp(5, &float(2, 12.)));
    assert!(world.take_beaten().is_empty());
    assert_eq!(world.take_risen().len(), 2);
    received(&mut world, 3, 6587, &hp(5, &[]));
    received(&mut world, 3, 6587, &hp(5, &float(2, 0.)));
    let enemy = Enemy {
        monster: 20_011_201,
        at: [10., 200., 20.],
        group: 133,
        config: 7,
    };
    assert_eq!(world.take_beaten(), [enemy]);
    // Too far: it is not dead.
    received(&mut world, 4, 21033, &[int(11, 6), int(5, 5)].concat());
    assert!(world.take_beaten().is_empty() && world.enemies().next().is_none());
}

#[test]
fn the_world_of_someone_else_is_told_apart() {
    const HOME: u64 = 700_000_001;
    const HOST: u64 = 600_000_002;
    let asks = |world: &mut World, at, owner, scene| {
        let question = [int(5, owner), int(7, scene)].concat();
        world.command(at, Direction::Sent, 1649, &question);
    };
    let mut world = in_teyvat();
    for scene in [3, 5, 6] {
        asks(&mut world, 1_000, HOME, scene);
    }
    received(&mut world, 2_000, 23648, &chest(77, 101));
    let seen = world.chests[0].clone();
    assert_eq!((seen.gadget, seen.raw_state), (70211012, 101));
    assert!(world.at_home(HOME, &seen, 2_000));

    // The chests of the host come before the question that names them.
    received(&mut world, 100_000, 9390, &home());
    received(&mut world, 100_500, 23648, &chest(77, 0));
    let seen = world.chests[0].clone();
    assert!(!world.at_home(HOME, &seen, 101_000));
    asks(&mut world, 103_000, HOST, 3);
    assert!(!world.at_home(HOME, &seen, 200_000));

    // A teleport at home asks nothing.
    received(&mut world, 300_000, 9390, &home());
    asks(&mut world, 301_000, HOME, 3);
    received(&mut world, 400_000, 9390, &home());
    received(&mut world, 400_500, 23648, &chest(77, 101));
    let seen = world.chests[0].clone();
    assert!(!world.at_home(HOME, &seen, 401_000));
    assert!(world.at_home(HOME, &seen, 415_000));
}

#[test]
fn notes_nothing_in_co_op() {
    let players = |count| message(7, &[int(5, 20)]).repeat(count);
    let mut world = in_teyvat();
    received(&mut world, 1, 9350, &players(1));
    assert!(received(&mut world, 2, 23648, &chest(77, 101)));

    // Someone joins: neither what was around nor what comes next counts.
    received(&mut world, 1_000, 9350, &players(2));
    assert!(world.shared());
    assert!(!received(&mut world, 1_001, 20205, &int(8, 77)));
    assert!(!received(&mut world, 1_002, 23648, &chest(78, 0)));
    assert_eq!(world.chests.len(), 1);
    assert_eq!(world.chests[0].state, State::Locked);

    // A teleport among friends, then alone: what came meanwhile is unknown.
    received(&mut world, 2_000, 9390, &home());
    assert!(!received(&mut world, 2_001, 23648, &chest(77, 0)));
    received(&mut world, 3_000, 9350, &players(1));
    assert!(!received(&mut world, 3_001, 23648, &chest(77, 0)));
    received(&mut world, 4_000, 9390, &home());
    assert!(received(&mut world, 4_001, 23648, &chest(77, 0)));

    // Back from someone else's world, before the game counts the players again.
    received(&mut world, 5_000, 9390, &enters(2, 1));
    received(&mut world, 5_001, 9350, &players(2));
    assert!(!received(&mut world, 5_002, 23648, &chest(77, 101)));
    received(&mut world, 6_000, 9390, &home());
    assert!(received(&mut world, 6_001, 23648, &chest(77, 101)));
}
