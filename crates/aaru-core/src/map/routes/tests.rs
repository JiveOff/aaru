use super::gate::OURS;
use super::official::{floors, sections, shared};
use super::tour::MOST_STEPS;
use super::*;
use crate::map::MAPS;
use crate::map::water::Water;

fn place(id: u64, x: f32, y: f32) -> Place {
    Place {
        id,
        at: [20_000. + x, 15_000. + y],
        floor: 0,
    }
}

fn gate(id: u64, x: f32, y: f32) -> Gate {
    let place = place(id, x, y);
    Gate {
        id,
        kind: Kind::Waypoint,
        at: place.at,
        floor: 0,
        numbers: vec![id],
        height: None,
    }
}

fn ids(steps: &[Step]) -> Vec<(u64, Vec<u64>)> {
    let start = |step: &Step| step.start.as_ref().map_or(0, |gate| gate.id);
    let stops = |step: &Step| step.stops.iter().map(|stop| stop.id).collect();
    steps
        .iter()
        .map(|step| (start(step), stops(step)))
        .collect()
}

#[test]
fn a_route_goes_from_close_to_close_and_teleports_over_the_gaps() {
    let places = [
        place(1, 50., 0.),
        place(3, 150., 5.),
        place(2, 100., 0.),
        place(4, 200., 0.),
        place(5, 2000., 0.),
    ];
    let gates = [gate(10, 0., 0.), gate(11, 2010., 100.)];
    let steps = compute(&MAPS[0], &places, &gates, None, None);
    assert_eq!(ids(&steps), [(10, vec![1, 2, 3, 4]), (11, vec![5])]);
    assert!((200. ..210.).contains(&steps[0].length));
}

#[test]
fn a_teleport_replaces_a_long_walk() {
    // 120 m apart, with a waypoint beside the last one.
    let places = [0., 120., 240.].map(|x| place(1 + x as u64, x, 0.));
    let gates = [gate(10, -10., 0.), gate(11, 240., 10.)];
    let steps = compute(&MAPS[0], &places, &gates, None, None);
    assert_eq!(steps.len(), 2);
    assert_eq!(ids(&steps)[1], (10, vec![1, 121]));
}

#[test]
fn only_starts_from_what_is_unlocked() {
    let places = [place(1, 0., 0.)];
    let gates = [gate(10, 10., 0.), gate(11, 500., 0.)];
    let open = |ids: &[u64]| -> Vec<Step> {
        let unlocked = ids.iter().copied().collect();
        compute(&MAPS[0], &places, &gates, Some(&unlocked), None)
    };
    assert_eq!(ids(&open(&[10, 11])), [(10, vec![1])]);
    assert!(open(&[10, 11])[0].locked.is_none());
    let far = &open(&[11])[0];
    assert_eq!(far.start.as_ref().map(|gate| gate.id), Some(11));
    assert_eq!(far.locked.as_ref().map(|gate| gate.id), Some(10));
    let none = &open(&[1])[0];
    assert!(none.is_locked());
    assert_eq!(none.locked.as_ref().map(|gate| gate.id), Some(10));
    // Seen in Snezhnaya on 2026-12-29: Aaru's data does not have this one, and every route
    // of an account that had nothing there started from it.
    let unknown = Gate {
        numbers: Vec::new(),
        ..gate(12, 0., 0.)
    };
    let gates = [unknown, gate(11, 500., 0.)];
    let start = |unlocked: Option<&BTreeSet<u64>>| {
        let steps = compute(&MAPS[0], &places, &gates, unlocked, None);
        steps[0].start.as_ref().map(|gate| gate.id)
    };
    assert_eq!(start(Some(&[11].into())), Some(11));
    assert_eq!(start(Some(&[1].into())), None);
    assert_eq!(start(None), Some(12));
}

#[test]
fn what_is_beside_a_locked_point_waits_for_it() {
    // Seven of them far away, and only one close.
    let mut places: Vec<_> = (2..9).map(|id| place(id, 5000. + id as f32, 0.)).collect();
    places.push(place(1, 100., 0.));
    let gates = [gate(10, 0., 0.), gate(11, 5000., 0.)];
    let (map, open) = (&MAPS[0], Some(&[10].into()));
    let steps = compute(map, &places, &gates, open, None);
    assert_eq!(steps.len(), 2);
    assert!(!steps[0].is_locked() && steps[1].is_locked());
    assert_eq!((steps[1].stops.len(), steps[1].length.round()), (7, 8.));
    assert!(is_near(map, &places, &gates, open) && !is_near(map, &places[..7], &gates, open));
    // A field that starts near enough stays whole.
    let field: Vec<_> = (5..9).map(|i| place(i, i as f32 * 100., 0.)).collect();
    let near = [gate(10, 0., 0.), gate(11, 900., 0.)];
    let steps = compute(map, &field, &near, open, None);
    assert_eq!(ids(&steps), [(10, vec![5, 6, 7, 8])]);
    assert!(compute(map, &field[2..], &near, open, None)[0].is_locked());
    // Nothing to unlock closer: it is a long walk.
    let walk = compute(map, &places, &gates[..1], open, None);
    assert!(walk.iter().all(|step| !step.is_locked()));
    let atlas = Atlas {
        gates: gates.into(),
        ..Atlas::default()
    };
    let steps = atlas.start(
        map,
        &[places[..7].to_vec(), places[7..].to_vec()],
        open,
        None,
    );
    assert_eq!(steps[0].stops[0].id, 1);
    assert!(steps[1].is_locked());
}

#[test]
fn a_step_stays_on_its_floor() {
    let below = |id, x| Place {
        floor: 78,
        ..place(id, x, 0.)
    };
    let places = [
        place(1, 0., 0.),
        below(2, 10.),
        place(3, 20., 0.),
        below(4, 30.),
    ];
    let mut deep = gate(11, 100., 0.);
    deep.floor = 78;
    let steps = compute(&MAPS[0], &places, &[gate(10, 40., 0.), deep], None, None);
    let mut steps = ids(&steps);
    steps.sort();
    assert_eq!(steps, [(10, vec![3, 1]), (11, vec![4, 2])]);
}

#[test]
fn the_teleport_points_of_the_site_are_found_in_the_game() {
    // A statue, a waypoint and a domain of the site, far from each other.
    let map = &MAPS[0];
    for (kind, x, y) in [
        (Kind::Statue, 517., 404.),
        (Kind::Waypoint, 374., 146.),
        (Kind::Domain, -791., -926.),
    ] {
        let at = map.at([x, y]);
        let gate = Gate::new(
            map,
            kind,
            Place {
                id: 1,
                at,
                floor: 0,
            },
        );
        assert!(
            !gate.numbers.is_empty() && gate.height.is_some(),
            "{kind:?}"
        );
        let all = gate.numbers.iter().copied().collect();
        assert_eq!(gate.is_open(Some(&all)), Some(true));
        assert_eq!(gate.is_open(Some(&BTreeSet::new())), Some(false));
    }
    let nowhere = Place {
        id: 1,
        at: [0.; 2],
        floor: 0,
    };
    assert!(Gate::new(map, Kind::Statue, nowhere).numbers.is_empty());
}

#[test]
fn reads_the_routes_of_the_site() {
    let list = br#"{"data":{"list":[{"id":5,"path_id":"8e1a","main_label_id":32,
            "url":"https://act.hoyolab.com/map#/map/2?share_id=77&index=15&lang=fr-fr"}]}}"#;
    let routes = shared(list).unwrap();
    let route = &routes[&32];
    assert_eq!(
        (route.path.as_str(), route.share.as_str(), route.index),
        ("8e1a", "77", 15)
    );
    let answer = br#"{"data":{"path":{"sections":[
            {"relation":[{"start_id":9,"start_type":1,"end_id":2,"end_type":1},
                {"start_id":2,"end_id":1},{"start_id":1,"end_id":8},{"start_id":8,"end_id":3},
                {"start_id":3,"end_id":4}],
             "system_points":[{"id":1,"label_id":32,"x_pos":10,"y_pos":0},
                {"id":2,"label_id":32,"x_pos":0,"y_pos":0},{"id":9,"label_id":3,"x_pos":0,"y_pos":5},
                {"id":3,"label_id":32,"x_pos":50,"y_pos":0},{"id":8,"label_id":2,"x_pos":0,"y_pos":5},
                {"id":4,"label_id":32,"x_pos":60,"y_pos":0}]},
            {"relation":[],"system_points":[]}]}}}"#;
    let map = &MAPS[0];
    // The fourth one is no longer on the map.
    let places = [(1, 10.), (2, 0.), (3, 50.)].map(|(id, x)| Place {
        id,
        at: map.at([x, 0.]),
        floor: 0,
    });
    let steps = sections(map, answer, &places).unwrap();
    let steps: Vec<Vec<u64>> = steps
        .iter()
        .map(|s| s.iter().map(|p| p.id).collect())
        .collect();
    assert_eq!(steps, [vec![2, 1], vec![3]]);
    let answer = br#"{"data":{"list":[{"id":9,"name":"","floors":[
            {"id":372,"floor_name":"Station_B1","overlay":{}}]}]}}"#;
    assert_eq!(floors(answer).unwrap()[&372], "Station B1");
    assert!(floors(br#"{"retcode":-2005,"data":null}"#).is_err());
}

#[test]
fn knows_what_the_points_give() {
    assert_eq!(item_of(32), Some(100_031));
    assert_eq!(item_of(3), None);
    assert_eq!(gathered_from(70_540_029), Some(100_031));
}

#[test]
fn many_points_do_not_take_long() {
    // As many as the iron of Teyvat, spread as if by chance.
    let spread = |seed: u64| (seed * 7919 % 10_007) as f32;
    let places: Vec<Place> = (0..1600)
        .map(|i| place(i, spread(i), spread(i * 31 + 7)))
        .collect();
    let gates: Vec<Gate> = (0..600)
        .map(|i| gate(i, spread(i * 13 + 3), spread(i * 17 + 5)))
        .collect();
    let steps = compute(&MAPS[0], &places, &gates, None, None);
    assert_eq!(steps.len(), MOST_STEPS);
    let price = steps.iter().map(Step::price);
    assert!(price.is_sorted());
}

#[test]
fn two_steps_are_one_when_the_walk_is_shorter_than_a_teleport() {
    // Seen on 2026-12-29 with the Valberry: three steps in a star around one waypoint.
    let gates = [gate(10, 0., 0.)];
    let places = [
        place(1, 300., -100.),
        place(2, 300., 100.),
        place(3, 160., 20.),
    ];
    let steps = compute(&MAPS[0], &places, &gates, None, None);
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].stops.len(), 3);
    // On opposite sides, the teleport is faster.
    let places = [place(1, 300., 0.), place(2, -300., 0.)];
    assert_eq!(compute(&MAPS[0], &places, &gates, None, None).len(), 2);
    // Across a lake too.
    let map = &MAPS[0];
    let water = Water::made(map, |at| (20_050. ..20_200.).contains(&at[0]));
    let places = [place(1, 0., 300.), place(2, 250., 300.)];
    let gates = [gate(10, 0., 0.), gate(11, 250., 0.)];
    let steps = compute(map, &places, &gates, None, Some(&water));
    assert_eq!(steps.len(), 2);
}

#[test]
fn a_route_goes_around_the_water() {
    // A lake 200 m wide between 300 and 500, with a closer waypoint across it.
    let map = &MAPS[0];
    let water = Water::made(map, |at| (20_300. ..20_500.).contains(&at[0]));
    let places = [place(1, 520., 0.), place(2, 540., 0.), place(3, 280., 0.)];
    let gates = [gate(10, 250., 0.), gate(11, 1200., 0.)];
    let steps = compute(map, &places, &gates, None, Some(&water));
    let mut steps = ids(&steps);
    steps.sort();
    assert_eq!(steps, [(10, vec![3]), (11, vec![2, 1])]);
    // Only the other side is unlocked.
    let open = Some(&[10].into());
    let steps = compute(map, &places, &gates, open, Some(&water));
    assert!(!steps[0].is_locked() && steps[1].is_locked());
    assert_eq!(steps[1].locked.as_ref().map(|gate| gate.id), Some(11));
    // Below the ground, the lake is not there.
    let below = places.map(|place| Place { floor: 78, ..place });
    let steps = compute(map, &below, &gates, open, Some(&water));
    assert!(steps.iter().all(|step| !step.is_locked()));
}

#[test]
fn special_teleport_points_stay_quiet_until_the_player_has_them() {
    let map = &MAPS[0];
    let place = |id, at| Place {
        id,
        at: map.place(at),
        floor: 0,
    };
    let jade = place(1, [-834., 466., 450.]);
    let palace = Place {
        at: [0., 0.],
        ..place(107_300, [0.; 3])
    };
    let landing = place(2, [9295., 423., 6448.]);
    let places = HashMap::from([(338, vec![jade]), (887, vec![palace]), (518, vec![landing])]);
    let gates = Gate::among(map, &places);
    let known = |unlocked: Option<&BTreeSet<u64>>| {
        let known = gates.iter().filter(|gate| gate.is_known(unlocked));
        let mut known: Vec<_> = known.map(|gate| gate.id).collect();
        known.sort_unstable();
        known
    };
    // Neither before the first login, nor in gray.
    assert!(known(None).is_empty() && known(Some(&[10].into())).is_empty());
    let all = [468, 2378, 2131, 45].into();
    assert_eq!(known(Some(&all)), [1, 2, 107_300, OURS + 45]);
    assert_eq!(Gate::endgame_number(OURS + 45), Some(45));
    assert_eq!(Gate::endgame_number(107_300), None);
    // Nobody walks out of the Jade Chamber.
    let starts = Gates::new(&gates, Some(&all));
    let mut starts: Vec<_> = starts.open.iter().map(|gate| gate.id).collect();
    starts.sort_unstable();
    assert_eq!(starts, [2, OURS + 45]);
    assert!(Gates::new(&gates, None).open.is_empty());
    assert!(Gates::new(&gates, Some(&[10].into())).locked.is_empty());
}
