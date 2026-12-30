use super::*;
use crate::protocol;

fn int(field: u32, mut value: u64) -> Vec<u8> {
    let mut out = vec![(field << 3) as u8];
    while value > 0x7f {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

fn bytes(field: u32, content: &[u8]) -> Vec<u8> {
    [&[(field << 3 | 2) as u8, content.len() as u8], content].concat()
}

fn profile(uid: u64, name: &str) -> Vec<u8> {
    let p = protocol::current();
    let detail = [
        int(p.profile.uid, uid),
        bytes(p.profile.nickname, name.as_bytes()),
        int(p.profile.card, 210294),
        bytes(p.profile.picture, &int(p.profile.picture_id, 7101)),
    ];
    bytes(p.profile.detail, &detail.concat())
}

#[test]
fn the_uid_tells_the_server() {
    for (uid, realm) in [
        (100_000_001, Some(Realm::China)),
        (500_000_001, Some(Realm::China)),
        (600_000_001, Some(Realm::America)),
        (700_000_001, Some(Realm::Europe)),
        (800_000_001, Some(Realm::Asia)),
        (1_800_000_001, Some(Realm::Asia)),
        (900_000_001, Some(Realm::TwHkMo)),
        (400_000_001, None),
        (1_700_000_001, None),
        (7, None),
    ] {
        assert_eq!(Realm::of(uid), realm, "{uid}");
    }
}

#[test]
fn keeps_the_players_own_profile() {
    let p = protocol::current();
    let mut account = Account::default();
    assert!(account.command(p.profile.command, &profile(1, "Lumine")));
    assert!(!account.command(p.profile.command, &profile(2, "Paimon")));
    let shown = account.profile.clone().unwrap();
    assert_eq!((shown.nickname.as_str(), shown.card), ("Lumine", 210294));
    assert_eq!(shown.picture, 7101);
    // Another account logs in.
    account.command(p.avatars.command, &[]);
    assert!(!account.connected());
    assert!(account.command(p.profile.command, &profile(2, "Paimon")));
    assert_eq!(account.uid(), Some(2));
}

#[test]
fn follows_changes_made_in_game() {
    let p = protocol::current();
    let picture = bytes(p.new_picture.picture, &int(p.new_picture.id, 7300));
    let card = int(p.new_card.id, 210301);
    let signature = bytes(p.new_signature.text, b"Ad astra");
    let edits = [
        (p.new_picture.command, picture),
        (p.new_card.command, card),
        (p.new_signature.command, signature),
    ];
    let mut account = Account::default();
    for (id, message) in &edits {
        assert!(!account.command(*id, message));
    }
    account.command(p.profile.command, &profile(1, "Lumine"));
    for (id, message) in &edits {
        assert!(account.command(*id, message));
        assert!(!account.command(*id, message));
    }
    let shown = account.profile.clone().unwrap();
    assert_eq!((shown.picture, shown.card), (7300, 210301));
    assert_eq!(shown.signature, "Ad astra");
    assert_eq!(shown.nickname, "Lumine");
    // The signature is erased.
    assert!(account.command(p.new_signature.command, &[]));
    assert_eq!(account.profile.unwrap().signature, "");
}

#[test]
fn tells_how_much_of_an_area_is_explored() {
    let p = protocol::current();
    let points = |points| {
        [
            bytes(p.exploration.areas, &[1, 2]),
            bytes(p.exploration.points, &[points, 73]),
        ]
        .concat()
    };
    let mut account = Account::default();
    assert_eq!(account.explored(1), None);
    assert!(account.command(p.exploration.command, &points(27)));
    assert_eq!(account.explored(1), Some(0.098));
    assert_eq!(account.explored(2), Some(0.5));
    assert_eq!(account.explored(3), Some(0.0));
    // The Golden Apple Archipelago has no progress.
    assert_eq!(account.explored(100), None);
    // Sent again later on.
    assert!(account.command(p.exploration.command, &points(100)));
    assert_eq!(account.explored(1), Some(0.366));
}

#[test]
fn keeps_the_quests_finished() {
    let p = protocol::current();
    let quest = |id, finished: bool| {
        let done = if finished {
            int(p.quest.finished, 1)
        } else {
            Vec::new()
        };
        [int(p.quest.id, id), done].concat()
    };
    let mut account = Account::default();
    let list = [quest(351, true), quest(360, false)];
    let list = list.map(|quest| bytes(p.quests.entry, &quest)).concat();
    assert!(account.command(p.quests.command, &list));
    assert_eq!(account.quests, [351].into());
    assert_eq!(account.open_quests, [360].into());
    // Received, then finished.
    let update = |finished| bytes(p.quest_update.entry, &quest(360, finished));
    assert!(!account.command(p.quest_update.command, &update(false)));
    assert!(account.command(p.quest_update.command, &update(true)));
    assert!(account.open_quests.is_empty());
    // The next list can leave one out.
    let list = bytes(p.quests.entry, &quest(360, true));
    assert!(!account.command(p.quests.command, &list));
    let mut again = Account::default();
    again.command(p.quests.command, &list);
    again.complete(account);
    assert_eq!(again.quests, [351, 360].into());
}

#[test]
fn follows_the_steps_of_quests() {
    let p = protocol::current();
    let step = |id, state| [int(p.quest_step.id, id), int(p.quest_step.state, state)].concat();
    let mut account = Account::default();
    let list = [step(7320307, 2), step(7320301, 1)];
    let list = list.map(|step| bytes(p.quest_steps.entry, &step)).concat();
    assert!(account.command(p.quest_steps.command, &list));
    assert_eq!(account.quest_steps, [7320307].into());
    for (id, state) in [(7320307, 3), (7320301, 2)] {
        let update = bytes(p.quest_step_update.entry, &step(id, state));
        assert!(account.command(p.quest_step_update.command, &update));
    }
    assert_eq!(account.quest_steps, [7320301].into());
}

#[test]
fn keeps_the_teleport_points_unlocked() {
    let p = protocol::current();
    let points =
        |p: &protocol::Unlocked, points: &[u8]| [int(p.scene, 3), bytes(p.points, points)].concat();
    let mut account = Account::default();
    assert!(account.command(p.unlocked.command, &points(&p.unlocked, &[7, 4])));
    assert!(!account.command(p.unlocked.command, &points(&p.unlocked, &[7])));
    let new = &p.newly_unlocked;
    assert!(account.command(new.command, &points(new, &[7, 6])));
    assert!(!account.command(new.command, &int(new.scene, 5)));
    let mut again = Account::default();
    again.complete(account);
    assert_eq!(again.unlocked[&3], [4, 6, 7].into());
    assert_eq!(again.unlocked.len(), 1);
    assert!(again.unlocked(5).is_some_and(BTreeSet::is_empty));
    assert!(Account::default().unlocked(3).is_none());
}

#[test]
fn follows_achievements_and_exports_the_finished_ones() {
    let p = protocol::current();
    let entry = |id, status, current| {
        [
            int(p.achievement.id, id),
            int(p.achievement.status, status),
            int(p.achievement.progress, current),
        ]
        .concat()
    };
    let all = [entry(80002, 3, 5), entry(80001, 1, 4)].map(|e| bytes(p.achievements.entry, &e));
    let mut account = Account::default();
    assert!(account.command(p.achievements.command, &all.concat()));
    assert_eq!(account.stardb(), r#"{"gi_achievements":[80002]}"#);
    let update = bytes(p.achievements_update.entry, &entry(80001, 2, 5));
    assert!(account.command(p.achievements_update.command, &update));
    assert!(!account.command(p.achievements_update.command, &update));
    assert_eq!(account.stardb(), r#"{"gi_achievements":[80001,80002]}"#);
}

#[test]
fn exports_the_achievements_in_uiaf() {
    let progress = |status: u8, at, current| Progress {
        done: status >= 2,
        rewarded: Some(status >= 3),
        at,
        current,
    };
    let account = Account {
        achievements: HashMap::from([
            (80004, progress(1, None, 0)),
            (80003, progress(2, None, 1)),
            (80002, progress(3, Some(1_700_000_000), 5)),
            (80001, progress(1, None, 4)),
        ]),
        ..Account::default()
    };
    let file: serde_json::Value = serde_json::from_str(&account.uiaf(1_800_000_000)).unwrap();
    assert_eq!(file["info"]["uiaf_version"], "v1.1");
    assert_eq!(file["info"]["export_timestamp"], 1_800_000_000);
    let expected = serde_json::json!([
        { "id": 80001, "current": 4, "status": 1, "timestamp": 0 },
        { "id": 80002, "current": 5, "status": 3, "timestamp": 1_700_000_000 },
        { "id": 80003, "current": 1, "status": 2, "timestamp": 253_402_271_999_i64 },
    ]);
    assert_eq!(file["list"], expected);
}

#[test]
fn reads_the_progress_saved_before_rewards_were_told_apart() {
    let saved = r#"{"done":true,"at":1700000000,"current":5}"#;
    let progress: Progress = serde_json::from_str(saved).unwrap();
    assert!(progress.done && progress.rewarded.is_none());
    let mut account = Account {
        achievements: HashMap::from([(80001, progress)]),
        ..Account::default()
    };
    assert!(!account.knows_rewards());
    assert!(account.uiaf(0).contains(r#""status":2"#));
    // The whole list arrives.
    let p = protocol::current();
    let entry = [int(p.achievement.id, 80001), int(p.achievement.status, 3)].concat();
    account.command(p.achievements.command, &bytes(p.achievements.entry, &entry));
    assert!(account.knows_rewards());
    assert!(account.uiaf(0).contains(r#""status":3"#));
}
