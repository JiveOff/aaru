use super::*;
use crate::map::MAPS;

/// Metres from an ordinary place of Teyvat.
fn place(id: u64, north: f32) -> Place {
    Place {
        id,
        at: MAPS[0].place([1000. + north, 0., 1000.]),
        floor: 0,
    }
}

fn step(stops: &[(u64, f32)]) -> Step {
    Step {
        start: None,
        locked: None,
        stops: stops.iter().map(|(id, north)| place(*id, *north)).collect(),
        length: 300.,
    }
}

fn guide(item: Option<u64>) -> Guide {
    let steps = vec![
        step(&[(1, 0.), (2, 60.), (3, 120.)]),
        step(&[(4, 3000.), (5, 3050.)]),
    ];
    Guide::new(
        &MAPS[0],
        Arc::default(),
        Source::Label(32),
        item,
        "Qingxin".into(),
        None,
        steps,
    )
}

fn go(guide: &mut Guide, north: f32) {
    guide.follow(Some(Player {
        scene: 3,
        at: [1000. + north, 200., 1000.],
        facing: 0.,
    }));
}

fn next(guide: &Guide) -> Option<u64> {
    guide.next().first().map(|stop| stop.id)
}

#[test]
fn counts_with_the_bag_then_goes_to_the_next_step() {
    let mut guide = guide(Some(100_031));
    assert_eq!(guide.now(), Now::Teleport(None));
    guide.count(10_000, 100_031, 7);
    go(&mut guide, -500.);
    assert_eq!(guide.now(), Now::Teleport(None));
    go(&mut guide, -5.);
    assert_eq!(guide.now(), Now::Walk(place(1, 0.)));
    assert!(guide.count(20_000, 100_031, 8));
    // Fewer: some were used. Nor does the same count change anything.
    assert!(!guide.count(30_000, 100_031, 2) && !guide.count(40_000, 100_031, 2));
    assert_eq!(next(&guide), Some(2));
    // The third one is taken first: the second one comes after.
    go(&mut guide, 118.);
    assert!(guide.count(50_000, 100_031, 3));
    assert_eq!(next(&guide), Some(2));
    go(&mut guide, 62.);
    assert!(guide.count(60_000, 100_031, 4));
    assert_eq!((guide.step, guide.now()), (1, Now::Teleport(None)));
    assert_eq!(guide.progress(), (3, 5));
    go(&mut guide, 3000.);
    assert!(guide.count(70_000, 100_031, 5));
    go(&mut guide, 3050.);
    assert!(guide.count(80_000, 100_031, 6));
    assert_eq!(guide.now(), Now::Finished);
    guide.choose(0);
    assert_eq!((guide.progress(), next(&guide)), ((2, 5), Some(1)));
}

#[test]
fn two_signs_of_the_same_thing_count_once() {
    let mut guide = guide(Some(100_031));
    guide.count(0, 100_031, 0);
    go(&mut guide, 0.);
    let plant = |north: f32| Gather {
        item: 100_031,
        at: [1000. + north, 180., 1000.],
    };
    assert!(guide.picked(10, plant(2.)));
    assert!(!guide.count(11, 100_031, 1));
    go(&mut guide, 60.);
    let other = Gather {
        item: 1,
        ..plant(60.)
    };
    assert!(!guide.picked(20, other));
    assert!(guide.count(20, 100_031, 2) && !guide.picked(21, plant(60.)));
    assert_eq!((guide.progress(), next(&guide)), ((2, 5), Some(3)));
}

#[test]
fn goes_past_what_is_not_there() {
    let mut guide = guide(Some(100_031));
    go(&mut guide, 0.);
    go(&mut guide, 15.);
    assert_eq!(next(&guide), Some(1));
    go(&mut guide, 40.);
    assert_eq!((next(&guide), guide.progress().0), (Some(2), 1));
    assert!(guide.is_empty(1) && !guide.is_done(1));
    // Without an item to count, going there is enough.
    let mut guide = self::guide(None);
    go(&mut guide, 0.);
    go(&mut guide, 40.);
    assert_eq!((next(&guide), guide.progress().0), (Some(2), 1));
}

#[test]
fn leaves_out_what_was_gathered_before() {
    let mut guide = guide(Some(100_031));
    guide.leave_out([1, 2, 3].into());
    guide.start();
    assert_eq!((guide.step, guide.progress()), (1, (3, 5)));
    // Chosen by the player: they want to look anyway.
    guide.choose(0);
    assert_eq!((next(&guide), guide.progress().0), (Some(1), 0));
    // One of them is there after all.
    guide.leave_out([1, 2].into());
    go(&mut guide, 60.);
    assert_eq!(next(&guide), Some(3));
    assert!(guide.look_around(1000, &[(100_031, place(0, 62.).at)], |_| false));
    assert_eq!(next(&guide), Some(2));
}

#[test]
fn goes_past_what_the_game_does_not_announce() {
    let mut guide = guide(Some(100_031));
    go(&mut guide, 5.);
    let third = [(100_031, place(0, 125.).at)];
    // The item was never announced: it says nothing.
    for now in [1000, 9000] {
        assert!(!guide.look_around(now, &third, |_| false));
    }
    // The first two are close enough, the third one is announced.
    assert!(guide.look_around(9500, &third, |_| true));
    assert_eq!((next(&guide), guide.progress().0), (Some(3), 2));
    assert_eq!(
        [9500, 14_500, 14_501].map(|now| guide.skipped(now)),
        [Some(2), Some(2), None]
    );
    // It takes some time after a teleport.
    go(&mut guide, 118.);
    assert!(!guide.look_around(20_000, &[], |_| true));
    assert!(!guide.look_around(20_100, &[], |_| true));
    assert!(!guide.look_around(22_000, &third, |_| true));
    assert!(!guide.look_around(24_000, &[], |_| true));
    assert!(guide.look_around(29_000, &[], |_| true));
    assert_eq!((guide.step, guide.here), (1, false));
}

#[test]
fn stops_are_judged_from_afar_and_whatever_their_step() {
    let mut guide = guide(Some(100_031));
    // Around the end of the second step, which is not the one under way.
    go(&mut guide, 3115.);
    for now in [1000, 3000, 5000] {
        assert!(!guide.look_around(now, &[], |_| true));
    }
    assert!(guide.look_around(6000, &[], |_| true));
    assert!(guide.is_empty(5) && guide.is_left(4) && !guide.here);
    // No need to wait as long while walking there.
    go(&mut guide, 3069.);
    assert!(!guide.look_around(7000, &[], |_| true));
    assert!(guide.look_around(8500, &[], |_| true));
    assert_eq!((guide.is_over(1), guide.skipped(8500)), (true, Some(2)));
    // One of them shows up after all.
    assert!(guide.look_around(9000, &[(100_031, place(0, 3001.).at)], |_| true));
    assert!(guide.is_left(4) && guide.is_empty(5));
}

#[test]
fn a_teleport_elsewhere_starts_the_step_again() {
    let mut guide = guide(Some(100_031));
    go(&mut guide, 0.);
    assert!(guide.here);
    // A detour is not a departure.
    go(&mut guide, -300.);
    assert!(guide.here);
    go(&mut guide, -2000.);
    assert!(!guide.here);
    guide.follow(None);
    assert_eq!(guide.now(), Now::Teleport(None));
}

fn target(need: Need) -> Target {
    Target {
        need,
        name: String::new(),
        image: None,
        note: None,
    }
}

#[test]
fn a_stop_can_be_several_things_or_a_place_to_go_through() {
    let mut guide = guide(None);
    let needs = [
        (1, Need::Gather(100_031, 2)),
        (2, Need::Reach),
        (3, Need::Gather(101_001, 3)),
        (4, Need::Pass(4)),
        (5, Need::Gather(100_031, 1)),
    ];
    guide.targets = Arc::new(needs.map(|(id, need)| (id, target(need))).into());
    assert_eq!(guide.progress(), (0, 10));
    go(&mut guide, 0.);
    let bag = |guide: &mut Guide, now, item, owned| guide.count(now, item, owned);
    bag(&mut guide, 0, 100_031, 0);
    bag(&mut guide, 0, 101_001, 0);
    assert!(bag(&mut guide, 10_000, 100_031, 1));
    assert_eq!((next(&guide), guide.left(1)), (Some(1), 1));
    // Another item of the route is not taken for this one.
    assert!(!bag(&mut guide, 10_100, 101_001, 1));
    assert!(bag(&mut guide, 20_000, 100_031, 2));
    assert_eq!((next(&guide), guide.progress()), (Some(2), (2, 10)));
    // There at once, and it counts for nothing.
    go(&mut guide, 58.);
    assert_eq!((next(&guide), guide.progress()), (Some(3), (2, 10)));
    // Only one of the three was there.
    go(&mut guide, 118.);
    assert!(bag(&mut guide, 30_000, 101_001, 2));
    go(&mut guide, 160.);
    assert!(guide.is_done(3) && guide.step == 1);
    go(&mut guide, 3000.);
    assert_eq!(next(&guide), Some(4));
    go(&mut guide, 3030.);
    assert!(guide.is_done(4));
    assert_eq!(guide.progress(), (9, 10));
}

#[test]
fn enemies_count_as_they_die_even_from_afar() {
    let mut guide = guide(None);
    let needs = [
        (1, Need::Beat(1, 2)),
        (2, Need::Beat(1, 3)),
        (3, Need::Beat(2, 1)),
        (4, Need::Beat(1, 1)),
        (5, Need::Pass(1)),
    ];
    guide.targets = Arc::new(needs.map(|(id, need)| (id, target(need))).into());
    let enemy = |monster, north: f32| Enemy {
        monster,
        at: [1000. + north, 200., 1000.],
        group: 0,
        config: 0,
    };
    // Never within 10 m of the first stop.
    go(&mut guide, -20.);
    assert!(!guide.fight(0, &[enemy(3, 0.)], &[enemy(1, 0.)]));
    assert!(guide.fight(10, &[enemy(1, -5.)], &[enemy(1, 0.)]));
    assert_eq!((next(&guide), guide.left(1)), (Some(1), 1));
    assert!(guide.fight(20, &[enemy(1, 0.)], &[]));
    assert_eq!((next(&guide), guide.progress().0), (Some(2), 2));
    // Only one of the three was there. Another kind beside does not count.
    assert!(guide.fight(1000, &[enemy(1, 60.)], &[enemy(2, 60.)]));
    assert!(!guide.fight(3999, &[], &[]));
    assert_eq!(next(&guide), Some(2));
    // More of them come.
    assert!(!guide.fight(4000 - 1, &[], &[enemy(1, 65.)]));
    assert!(!guide.fight(5000, &[], &[]));
    assert!(guide.fight(8000, &[], &[]));
    assert_eq!(next(&guide), Some(3));
    assert!(guide.fight(9000, &[enemy(2, 130.)], &[]));
    assert_eq!((guide.step, next(&guide)), (1, Some(4)));
    // Nobody was beaten at the next one: it is still to do.
    assert!(!guide.fight(20_000, &[], &[]));
    assert_eq!(next(&guide), Some(4));
}

#[test]
fn a_place_to_go_through_is_over_once_beyond_it() {
    let mut guide = guide(None);
    let needs = [
        (1, Need::Beat(1, 1)),
        (2, Need::Reach),
        (3, Need::Beat(1, 1)),
    ];
    guide.targets = Arc::new(needs.map(|(id, need)| (id, target(need))).into());
    go(&mut guide, 0.);
    let enemy = |north: f32| Enemy {
        monster: 1,
        at: [1000. + north, 200., 1000.],
        group: 0,
        config: 0,
    };
    assert!(guide.fight(0, &[enemy(0.)], &[]));
    assert_eq!(next(&guide), Some(2));
    assert!(guide.fight(10, &[enemy(125.)], &[]));
    assert!(guide.is_done(2) && guide.step == 1);
}

#[test]
fn a_route_left_is_taken_up_where_it_was() {
    let item = Some(100_031);
    let mut left = guide(item);
    left.start();
    assert_eq!(left.unfinished(), None);
    left.count(0, 100_031, 0);
    left.choose(1);
    go(&mut left, 3000.);
    assert!(left.count(10_000, 100_031, 1));
    let kept = left.unfinished().unwrap();
    assert_eq!((kept.progress, kept.stops.next), ((1, 5), Some(5)));

    let mut again = guide(item);
    again.resume(&kept.stops);
    assert_eq!((again.step, next(&again)), (1, Some(5)));
    assert_eq!(again.unfinished().unwrap().stops, kept.stops);

    // Cut in other steps since, by a teleport point.
    let mut other = guide(item);
    other.steps = vec![
        step(&[(4, 3000.)]),
        step(&[(1, 0.), (2, 60.)]),
        step(&[(3, 120.), (5, 3050.)]),
    ];
    other.resume(&kept.stops);
    assert_eq!((other.step, other.progress()), (2, (1, 5)));

    again.restart();
    assert_eq!((again.step, again.progress()), (0, (0, 5)));
    assert_eq!(again.unfinished(), None);
}

#[test]
fn a_route_that_is_over_is_not_kept() {
    let mut guide = guide(None);
    guide.start();
    for north in [0., 60., 120., 200., 3000., 3050., 3200.] {
        go(&mut guide, north);
    }
    assert_eq!(guide.now(), Now::Finished);
    assert_eq!(guide.unfinished(), None);
}
