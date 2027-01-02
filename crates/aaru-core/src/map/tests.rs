use super::official::NOTE;
use super::*;
use crate::map::world::{Progress, State, Task};

const LABELS_ANSWER: &[u8] = br#"{"data":{"tree":[
        {"id":13,"name":"Chest","children":[{"id":17,"name":"Common","point_count":2}]},
        {"id":4,"name":"Special","children":[{"id":5,"name":"Anemoculus","point_count":66},
            {"id":366,"name":"Fontaine Mora Chest","point_count":297},
            {"id":141,"name":"Agate","point_count":80,"icon":"https://elsewhere/a.png"},
            {"id":325,"name":"Key","point_count":0}]},
        {"id":186,"name":"Puzzle","children":[
            {"id":77,"name":"Small puzzle"},{"id":64,"name":"Time trial"},
            {"id":8,"name":"Mondstadt","point_count":10}]}]}}"#;

fn chest(kind: Kind, x: f32, z: f32) -> Chest {
    Chest {
        group: 1,
        config: 1,
        scene: 3,
        kind,
        gadget: 0,
        raw_state: 0,
        at: [x, 0., z],
        state: State::Ready,
        seen: 0,
        opened: None,
        guards: Vec::new(),
        challenge: false,
        cover: None,
        marked: None,
        missing: false,
    }
}

#[test]
fn knows_the_chests_that_are_earned() {
    // The locked one seen in Sumeru on 2026-12-29, and the two Mora chests of Fontaine.
    let earned = Chest {
        group: 133319035,
        config: 35002,
        ..chest(Kind::Exquisite, 0., 0.)
    };
    assert!(earned.is_earned() && !earned.is_explained());
    for (group, config) in [(133401019, 19004), (133402797, 797001), (133319035, 1)] {
        let free = Chest {
            group,
            config,
            ..chest(Kind::Mora, 0., 0.)
        };
        assert!(!free.is_earned());
    }
    let guarded = Chest {
        guards: vec![(1, 21010101)],
        ..earned
    };
    assert!(guarded.is_explained());
}

#[test]
fn places_a_known_chest_near_its_point() {
    // Seen in Sumeru; the site has an exquisite chest 12 m away, at (-6631, 1012).
    let answer = br#"{"data":{"point_list":[
            {"id":53335,"label_id":44,"x_pos":-6631,"y_pos":1012},
            {"id":51919,"label_id":17,"x_pos":-6640,"y_pos":1003},
            {"id":2,"label_id":77,"x_pos":-6631,"y_pos":1012},
            {"id":3,"label_id":64,"x_pos":-6631,"y_pos":1012},
            {"id":4,"label_id":5,"x_pos":-6631,"y_pos":1012},
            {"id":5,"label_id":596,"x_pos":-14728,"y_pos":1911},
            {"id":6,"label_id":127,"x_pos":-14728,"y_pos":1911},
            {"id":1,"label_id":3,"x_pos":0,"y_pos":0}]}}"#;
    let teyvat = &MAPS[0];
    let official = teyvat.read(answer, LABELS_ANSWER).unwrap();
    let spots = &official.spots;
    assert_eq!(spots.len(), 4);
    assert_eq!((spots[3].id, spots[3].kind), (5, Kind::Mora));
    let seen = [chest(Kind::Exquisite, 1324., 5888.)];
    assert!((10. ..14.).contains(&teyvat.distance(teyvat.place(seen[0].at), spots[0].at)));
    let left = teyvat.unseen(spots, &seen);
    // Another kind is nearer, but it is another chest.
    assert_eq!(left.iter().map(|s| s.id).collect::<Vec<_>>(), [5, 51919, 4]);
}

#[test]
fn a_mora_chest_not_sent_to_a_player_who_went_by_is_probably_opened() {
    let answer = br#"{"data":{"point_list":[
            {"id":1,"label_id":596,"x_pos":-6631,"y_pos":1012},
            {"id":2,"label_id":596,"x_pos":-6631,"y_pos":1012,"point_group":{"floor_id":7}},
            {"id":3,"label_id":45,"x_pos":-6631,"y_pos":1012},
            {"id":4,"label_id":596,"x_pos":-6731,"y_pos":1012}]}}"#;
    let teyvat = &MAPS[0];
    let spots = teyvat.read(answer, LABELS_ANSWER).unwrap().spots;
    let mut passed = Passed::default();
    let likely = |passed: &Passed| {
        let likely = teyvat.likely_opened(&spots, &[], &[], passed);
        likely.map(|s| s.id).collect::<Vec<_>>()
    };
    assert!(likely(&passed).is_empty());
    passed.add(3, 0, [1324., 200., 5868.]);
    assert_eq!(likely(&passed), [1]);
    // On the floor of the second one, then.
    passed.add(3, 7, [1324., 100., 5868.]);
    assert_eq!(likely(&passed), [1, 2]);
}

#[test]
fn a_chest_or_an_oculus_that_nothing_hides_is_probably_opened_too() {
    // Around the player, without a puzzle nearby: 1 to 4 and 9. Beside one: 5 to 7.
    let answer = br#"{"data":{"point_list":[
            {"id":1,"label_id":17,"x_pos":-6631,"y_pos":1012},
            {"id":2,"label_id":46,"x_pos":-6631,"y_pos":1012,"ext_attrs":"{\"10\":68}"},
            {"id":3,"label_id":5,"x_pos":-6631,"y_pos":1012,"ext_attrs":"{\"6\":65}"},
            {"id":4,"label_id":5,"x_pos":-6631,"y_pos":1012,"ext_attrs":"{\"6\":66}"},
            {"id":9,"label_id":44,"x_pos":-6631,"y_pos":1012,"ext_attrs":"{\"10\":70}"},
            {"id":5,"label_id":44,"x_pos":-6631,"y_pos":1052},
            {"id":6,"label_id":44,"x_pos":-6631,"y_pos":1052,"ext_attrs":"{\"10\":68}"},
            {"id":7,"label_id":44,"x_pos":-6631,"y_pos":1052,"ext_attrs":"{\"10\":69}"},
            {"id":8,"label_id":77,"x_pos":-6631,"y_pos":1062,"ext_attrs":"{\"11\":\"\"}"}]}}"#;
    let teyvat = &MAPS[0];
    let official = teyvat.read(answer, LABELS_ANSWER).unwrap();
    let mut passed = Passed::default();
    passed.add(3, 0, [1300., 200., 5868.]);
    let likely = |chests: &[Chest]| {
        let puzzles = &official.puzzles;
        let likely = teyvat.likely_opened(&official.spots, puzzles, chests, &passed);
        likely.map(|s| s.id).collect::<Vec<_>>()
    };
    assert_eq!(likely(&[]), [1, 3, 6]);
    // The game sent a chest there, of another kind than on the site.
    let mut sent = chest(Kind::Precious, 1314., 5880.);
    assert_eq!(likely(std::slice::from_ref(&sent)), [3, 6]);
    sent.state = State::Opened;
    assert_eq!(likely(&[sent]), [1, 3, 6]);
}

#[test]
fn a_challenge_replaces_its_puzzle() {
    let answer = br#"{"data":{"point_list":[
            {"id":1,"label_id":17,"x_pos":0,"y_pos":0},
            {"id":2,"label_id":77,"x_pos":-6631,"y_pos":1012},
            {"id":3,"label_id":64,"x_pos":-6631,"y_pos":1012}]}}"#;
    let official = MAPS[0].read(answer, LABELS_ANSWER).unwrap();
    assert_eq!(official.name(&official.puzzles[0]), "Small puzzle");
    // Neither the oculi, which have their rows, nor what this map does not have.
    let [group] = &official.groups[..] else {
        panic!("{:?}", official.groups);
    };
    assert_eq!(group.labels.len(), 1);
    assert_eq!((group.labels[0].id, &group.labels[0].image), (141, &None));
    let mut challenge = Challenge {
        group: 1,
        config: 1,
        scene: 3,
        at: [1324., 0., 5888.],
        task: Task::Challenge,
        from: None,
        progress: Progress::Done,
        seen: 0,
        marked: None,
    };
    let left = |c: &Challenge| {
        MAPS[0]
            .unmet(&official.puzzles, std::slice::from_ref(c))
            .len()
    };
    assert_eq!(left(&challenge), 1);
    challenge.at[0] += 100.;
    assert_eq!(left(&challenge), 2);
}

#[test]
fn waypoints_fall_on_those_of_the_site() {
    // Scene, position in the game, and the point of the site.
    for (scene, [x, z], [px, py]) in [
        (5, [-463., 1405.], [-1204.9, 730.5]),
        (103, [-214., 1308.], [-845.2, 363.8]),
        (103, [303., -557.], [923.5, -131.7]),
        (102, [-2151., -1201.], [4664., 882.3]),
    ] {
        let map = of(scene).unwrap();
        let point = [px + map.origin[0], py + map.origin[1]];
        let off = map.distance(map.place([x, 0., z]), point);
        assert!(off < 15., "{scene}: {off}");
        let back = map.ground(map.place([x, 0., z]));
        assert!((back[0] - x).abs() < 0.1 && (back[2] - z).abs() < 0.1);
    }
    assert!(of(20001).is_none());
}

#[test]
fn an_empty_answer_is_a_failure() {
    assert!(
        MAPS[0]
            .read(br#"{"retcode":-1,"data":null}"#, LABELS_ANSWER)
            .is_err()
    );
    assert!(
        MAPS[0]
            .read(br#"{"data":{"point_list":[]}}"#, LABELS_ANSWER)
            .is_err()
    );
}

#[test]
fn knows_chests_from_what_looks_like_them() {
    assert_eq!(Kind::of_gadget(70211012), Some(Kind::Exquisite));
    // Level 4, like the Precious ones: only their name tells them apart.
    assert_eq!(Kind::of_gadget(70210123), Some(Kind::Precious));
    assert_eq!(Kind::of_gadget(73174104), Some(Kind::Luxurious));
    assert_eq!(Kind::of_gadget(70211150), Some(Kind::Remarkable));
    assert_eq!(Kind::of_gadget(70217027), Some(Kind::Mora));
    assert_eq!(Kind::of_gadget(70590004), Some(Kind::Oculus(107001)));
    // Seen in Natlan and in Sumeru, where they are not called the same.
    assert_eq!(Kind::of_gadget(73003003), Some(Kind::Mora));
    assert_eq!(Kind::of_gadget(70330342), Some(Kind::Mora));
    // An investigation spot.
    // A crate on water, but not the other search points.
    assert_eq!(Kind::of_gadget(70210105), Some(Kind::Mora));
    assert_eq!(Kind::of_gadget(70210101), None);
}

#[test]
fn the_site_tells_what_locks_a_chest() {
    // The chest under brambles of 2026-12-29, and the point beside it.
    let answer = br#"{"data":{"point_list":[
            {"id":564,"label_id":17,"x_pos":510.5,"y_pos":205.5},
            {"id":2755,"label_id":77,"x_pos":474,"y_pos":224.05},
            {"id":4461,"label_id":64,"x_pos":441,"y_pos":191}]}}"#;
    let official = MAPS[0].read(answer, LABELS_ANSWER).unwrap();
    let locked = chest(Kind::Common, 2098.9, -1221.);
    let beside = official.beside(&MAPS[0], &locked).unwrap();
    assert_eq!(official.name(beside), "Small puzzle");
    assert!(official.spot(&MAPS[0], &locked).is_none());
}

#[test]
fn each_kind_of_puzzle_has_its_name_and_picture() {
    let mut official = official::Official::named(LABELS_ANSWER).unwrap();
    // Without those that this map does not have.
    let kinds: Vec<_> = official.puzzle_kinds.iter().map(|k| k.id).collect();
    assert_eq!(kinds, [8]);
    official.name_shrines(Lang::English);
    assert_eq!(official.puzzle_kinds[0].name, "Mondstadt Shrine of Depths");
    let site = "https://act.hoyoverse.com/map_manage/20221124/";
    for (task, file) in [
        (
            Task::Seelie,
            "926971d36ee457985e5c0a2b174656df_5544907598451433132",
        ),
        (
            Task::Challenge,
            "80fb45f0539e8a30bebc49674f7d4624_4924044601209939106",
        ),
    ] {
        let (folder, name) = task.image();
        let known = crate::online::images::label_name(&format!("{site}{file}.png"));
        assert_eq!(known, Some(format!("{folder}/{name}")));
    }
}

#[test]
fn a_note_is_short() {
    let answer = |text: &str| format!(r#"{{"data":{{"info":{{"content":"{text}"}}}}}}"#);
    assert_eq!(
        note(answer(" Defeat\\n3 slimes ").as_bytes())
            .unwrap()
            .words,
        "Defeat 3 slimes"
    );
    assert_eq!(
        note(answer(&"é".repeat(999)).as_bytes())
            .unwrap()
            .words
            .chars()
            .count(),
        NOTE + 1
    );
    assert!(note(br#"{"data":null}"#).is_err());
}

#[test]
fn a_note_can_have_a_picture_of_the_site() {
    let picture = |address: &str| {
        let answer = format!(r#"{{"data":{{"info":{{"img":"{address}"}}}}}}"#);
        note(answer.as_bytes()).unwrap().picture
    };
    let known = "https://act-upload.hoyoverse.com/upload/wiki-ys-map/2024/11/20/2/b7_30.png";
    assert_eq!(picture(known).as_deref(), Some(known));
    for other in [
        "",
        "http://act-upload.hoyoverse.com/a.png",
        "https://example.org/a.png",
        "https://example.org/.hoyoverse.com/a.png",
        "https://hoyoverse.com.example.org/a.png",
        "https://act-upload.hoyoverse.com/a.png?b=c",
        "https://me@act-upload.hoyoverse.com/a.png",
    ] {
        assert_eq!(picture(other), None, "{other}");
    }
}
