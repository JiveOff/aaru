use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use serde_json::json;

use super::points::PointsState;
use super::*;
use crate::settings::Settings;

const UID: u64 = 700_000_001;

/// Playing with a made-up character, and a key for a site that is on this computer.
fn playing(port: u16) -> Model {
    let mut model = Model::new(&Settings::default()).unwrap();
    model.status = Status::Playing;
    model.since = Some(1);
    model.roster = serde_json::from_value(json!({
        "characters": [{
            "avatar": 10_000_087, "guid": UID << 32 | 1, "level": 80, "experience": 0,
            "ascension": 6, "constellations": 0, "friendship": 1, "depot": 8701,
            "talents": [1, 1, 1], "base_talents": [1, 1, 1], "stats": {}, "equipped": [],
        }],
        "items": {}, "stacks": {}, "wallet": {},
    }))
    .unwrap();
    model.account.recognize(UID);
    model.uid = Some(UID);
    model.teyvat.chosen.on = true;
    model.teyvat.key = Key::new("gdt_uk_not-a-real-one");
    model.teyvat.local = Some(port);
    model
}

fn answers(listener: TcpListener, answers: &[&str]) -> thread::JoinHandle<Vec<String>> {
    let answers: Vec<String> = answers.iter().map(|&answer| answer.to_owned()).collect();
    thread::spawn(move || {
        let answered = answers.into_iter().map(|answer| {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut size = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(length) = line.to_lowercase().strip_prefix("content-length:") {
                    size = length.trim().parse().unwrap();
                }
            }
            reader.read_exact(&mut vec![0; size]).unwrap();
            let length = answer.len();
            write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}"
            )
            .unwrap();
            first.trim().to_owned()
        });
        answered.collect()
    })
}

fn look(watch: &mut Watch, model: &Mutex<Model>) {
    watch.look(model);
    if let Some(changed) = &mut watch.changed {
        *changed = (0, 0);
        watch.look(model);
    }
}

#[test]
fn goes_once_per_login() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let model = Mutex::new(playing(listener.local_addr().unwrap().port()));
    let stored = r#"{"account":{"id":12,"name":"Lumine"},"live":{"base":"b"}}"#;
    let site = answers(listener, &[r#"{"uid":null,"scope":"user"}"#, stored]);
    let mut watch = Watch::default();
    look(&mut watch, &model);
    let sent = |model: &Mutex<Model>| {
        let sender = &lock(model).teyvat;
        let name = sender.destination.as_ref().and_then(|to| to.name.clone());
        (matches!(sender.state, State::Sent(_)), name)
    };
    assert_eq!(sent(&model), (true, Some("Lumine".into())));
    // Without the live sync, changes stay here: no one answers any more.
    lock(&model).account_version += 1;
    look(&mut watch, &model);
    assert!(sent(&model).0);
    let asked = site.join().unwrap();
    assert!(asked[0].starts_with("GET /api/genshin-accounts-public/verify-key "));
    assert!(asked[1].starts_with("POST /api/genshin-accounts-public/import-by-key "));
}

#[test]
fn an_account_never_takes_the_place_of_another() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let model = Mutex::new(playing(listener.local_addr().unwrap().port()));
    let site = answers(listener, &[r#"{"uid":"700000002","scope":"account"}"#]);
    let mut watch = Watch::default();
    look(&mut watch, &model);
    // Only the question was asked, and it is not asked again.
    assert_eq!(site.join().unwrap().len(), 1);
    look(&mut watch, &model);
    assert!(matches!(lock(&model).teyvat.state, State::OtherAccount));
}

#[test]
fn stops_with_the_switch() {
    // No one listens there: a request would leave a failure.
    let model = Mutex::new(playing(1));
    let mut watch = Watch::default();
    watch.look(&model);
    apply(&model, &Sending::default());
    look(&mut watch, &model);
    assert!(matches!(lock(&model).teyvat.state, State::Nothing));
}

#[test]
fn nothing_goes_unless_asked_for() {
    let sending = Settings::default().teyvat;
    assert!(!sending.on && !sending.live && !sending.follow);
    assert!(!sending.parts.contains(&Part::Profile));
    // Settings from before it existed.
    let old: Settings = toml::from_str("discord = true").unwrap();
    assert_eq!(old.teyvat, sending);
    let kept = toml::to_string(&Settings::default()).unwrap();
    assert_eq!(toml::from_str::<Settings>(&kept).unwrap().teyvat, sending);
}

#[test]
fn a_saved_account_is_never_sent() {
    let mut model = Model::new(&Settings::default()).unwrap();
    model.persistent = true;
    model.uid = Some(700_000_001);
    model.teyvat.chosen.on = true;
    model.teyvat.key = Key::new("gdt_uk_not-a-real-one");
    assert!(!is_ready(&model));
    // The game is there, but has not said who plays yet.
    model.status = Status::Playing;
    assert!(!is_ready(&model));
}

#[test]
fn waits_for_the_whole_account() {
    assert!(!settled(Some((0, 0)), QUIET - 1));
    assert!(settled(Some((0, 0)), QUIET));
    assert!(!settled(Some((0, 20_000)), 21_000));
    assert!(settled(Some((0, 29_999)), LONGEST_QUIET));
}

#[test]
fn a_new_key_starts_over() {
    let mut sender = Sender {
        state: State::Later("503".into()),
        asked: true,
        ..Sender::default()
    };
    sender.restart();
    assert_eq!((sender.generation, sender.asked), (1, false));
    assert!(matches!(sender.state, State::Nothing));
}

#[test]
fn chests_go_once_the_account_is_there() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut playing = playing(listener.local_addr().unwrap().port());
    let opened = json!([{
        "group": 133_319_035, "config": 35002, "scene": 3, "kind": "exquisite",
        "gadget": 70_211_012, "at": [1324.0, 200.0, 5888.0], "state": "opened",
        "seen": 5_000, "opened": 5_000,
    }]);
    let opened = serde_json::from_value(opened).unwrap();
    playing.world.complete(opened, Vec::new());
    let model = Mutex::new(playing);
    let owner = r#"{"uid":null,"upload":{"gzip":true,"liveChests":true}}"#;
    let site = answers(listener, &[owner, r#"{"account":null}"#, r#"{"stored":1}"#]);
    let mut watch = Watch::default();
    watch.send_chests(&model);
    look(&mut watch, &model);
    lock(&model).teyvat.chosen.chests = false;
    watch.send_chests(&model);
    assert_eq!(lock(&model).teyvat.chests, 0);
    lock(&model).teyvat.chosen.chests = true;
    watch.send_chests(&model);
    assert_eq!(lock(&model).teyvat.chests, 1);
    let asked = site.join().unwrap();
    assert!(asked[2].starts_with("POST /api/irminsul/chests "));
}

#[test]
fn the_points_are_read_again_without_being_asked() {
    const TOKEN: &str = "gdt_pat_1_not-a-real-one";
    let accounts = r#"{"data":[{"id":12,"uid":"700000001"}]}"#;
    let marks =
        |marked: &str| format!(r#"{{"data":{{"scenes":[{{"scene":3,"marked":[{marked}]}}]}}}}"#);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut playing = playing(listener.local_addr().unwrap().port());
    playing.teyvat.points.follow = true;
    let model = Mutex::new(playing);
    let mut follower = points::Follower::default();
    // Without a token, nobody is asked.
    follower.look(&model, 0);
    let site = answers(listener, &[accounts, &marks("1"), &marks("1,2")]);
    let token = aaru_core::map::teyvat_map::Token::new(TOKEN);
    lock(&model).teyvat.points.set(token, PointsState::Nothing);
    let count = |model: &Mutex<Model>| {
        let model = lock(model);
        let ticked = model.ticks.of(&aaru_core::map::MAPS[0]);
        ticked.map_or(0, |ticked| ticked.counts().others)
    };
    follower.look(&model, 0);
    assert_eq!(count(&model), 1);
    follower.look(&model, 299_999);
    assert_eq!(count(&model), 1);
    follower.look(&model, 300_000);
    assert_eq!(count(&model), 2);
    assert!(matches!(
        lock(&model).teyvat.points.state,
        PointsState::Read(_)
    ));
    site.join().unwrap();
}
