use aaru_core::account::planner::Goal;
use aaru_core::combat::Fight;
use aaru_core::combat::endgame::Endgame;
use aaru_core::combat::history::Summary;
use aaru_core::combat::marks::DAY_MS;
use aaru_core::map::guide::{Guide, Source};
use aaru_core::map::routes::Step;
use aaru_core::map::world::Player;
use aaru_core::map::{MAPS, Place};

use super::files::{delete_outdated, delete_set_aside, nothing_saved};
use super::*;
use crate::settings;
use crate::settings::Settings;

fn int(field: u32, mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut key = u64::from(field) << 3;
    for v in [&mut key, &mut value] {
        while *v > 0x7f {
            out.push(*v as u8 | 0x80);
            *v >>= 7;
        }
        out.push(*v as u8);
    }
    out
}

fn bytes(field: u32, content: &[u8]) -> Vec<u8> {
    let mut out = int(field, content.len() as u64);
    let key = (u64::from(field) << 3 | 2) as u8;
    // Only the wire type differs; it is in the low bits of the first byte.
    out[0] = key & 0x7f | out[0] & 0x80;
    out.extend(content);
    out
}

fn profile(uid: u64, name: &str) -> (u16, Vec<u8>) {
    let p = protocol::current();
    let detail = [
        int(p.profile.uid, uid),
        bytes(p.profile.nickname, name.as_bytes()),
    ];
    (p.profile.command, bytes(p.profile.detail, &detail.concat()))
}

fn achievement(id: u64) -> (u16, Vec<u8>) {
    let p = protocol::current();
    let entry = [int(p.achievement.id, id), int(p.achievement.status, 3)];
    let entry = bytes(p.achievements.entry, &entry.concat());
    (p.achievements.command, entry)
}

fn fight(at: i64) -> Summary {
    serde_json::from_value(serde_json::json!({
        "at": at, "seconds": 1.0, "total": 1.0, "enemies": [], "characters": [],
    }))
    .unwrap()
}

#[test]
fn the_first_launch_is_the_one_without_any_data() {
    let user = std::env::temp_dir().join(format!("aaru-first-{}", std::process::id()));
    let _ = fs::remove_dir_all(&user);
    let nothing_saved = || nothing_saved(&user.join(settings::FILE), &user);
    assert!(nothing_saved());
    // The images are there from the first minute, and are not the player's.
    fs::create_dir_all(user.join("images")).unwrap();
    assert!(nothing_saved());
    for name in [settings::FILE, "123/characters.json", HISTORY] {
        let path = user.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
        assert!(!nothing_saved(), "{name}");
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir_all(&user).unwrap();
}

fn model() -> Model {
    Model::new(&Settings::default()).unwrap()
}

/// As `log_in` leaves things for a player it does not know.
fn logged_in() -> Model {
    let mut model = model();
    model.login.done = true;
    model
}

#[test]
fn sessions_wait_for_the_player_and_leave_with_the_account() {
    let mut model = model();
    model.uid = Some(1);
    model.play(1_000);
    assert!(model.sessions.list().is_empty());
    model.login.done = true;
    model.play(1_000);
    model.keeps_sessions = false;
    model.play(1_010);
    assert_eq!(model.sessions.list().len(), 1);
    assert_eq!(model.sessions.list()[0].to, 1_000);
    model.clear();
    assert!(model.sessions.list().is_empty());
}

#[test]
fn the_points_ticked_leave_with_the_account() {
    let mut model = model();
    model.uid = Some(1);
    let list = r#"{"retcode":0,"data":{"list":[{"point_id":5,"map_id":2,"label_id":17}]}}"#;
    let pasted = aaru_core::map::ticks::read(list).unwrap();
    model.tick(|ticks| ticks.add(pasted, 10));
    assert!(!model.ticks.is_empty());
    let teyvat = &aaru_core::map::MAPS[0];
    model.mark_point(teyvat, 6, true);
    assert!(model.has_point(teyvat, 5) && model.has_point(teyvat, 6));
    model.clear();
    assert!(!model.has_point(teyvat, 5) && !model.has_point(teyvat, 6));
}

#[test]
fn a_route_left_is_saved_until_it_is_over() {
    let mut model = model();
    (model.uid, model.persistent) = (Some(1), true);
    let stop = |id, north| Place {
        id,
        at: MAPS[0].place([north, 0., 0.]),
        floor: 0,
    };
    let step = Step {
        start: None,
        locked: None,
        stops: vec![stop(1, 0.), stop(2, 90.)],
        length: 90.,
    };
    let source = Source::Label(1);
    let mut guide = Guide::new(
        &MAPS[0],
        Arc::default(),
        source.clone(),
        None,
        "Qingxin".into(),
        None,
        vec![step],
    );
    guide.start();
    model.guide = Some(guide);
    let mut walk = |north: f32| {
        let guide = model.guide.as_mut().unwrap();
        guide.follow(Some(Player {
            scene: 3,
            at: [north, 0., 0.],
            facing: 0.,
        }));
        model.keep_route();
        let saved = model.take_unsaved().files;
        let kept = model.unfinished.of(&source, 3).map(|left| left.progress);
        (
            saved.iter().any(|(path, _)| path.ends_with(UNFINISHED)),
            kept,
        )
    };
    assert_eq!(walk(0.), (false, None));
    assert_eq!(walk(50.), (true, Some((1, 2))));
    assert_eq!(walk(90.), (true, Some((1, 2))));
    assert_eq!(walk(200.), (true, None));
    assert_eq!(walk(200.), (false, None));
}

#[test]
fn nothing_changes_the_account_on_display_before_a_login() {
    let mut model = model();
    model.uid = Some(1);
    for (id, message) in [achievement(80001), profile(2, "Paimon")] {
        model.account_command(0, id, &message);
    }
    assert_eq!(model.uid, Some(1));
    assert!(model.account.profile.is_none() && model.account.achievements.is_empty());
    assert_eq!(model.login.early.len(), 2);
    // Too old to belong to the next login.
    let (id, message) = achievement(80002);
    model.account_command(LOGIN_MS + 1, id, &message);
    assert_eq!(model.login.early.len(), 1);
}

#[test]
fn the_profile_tells_whose_data_it_is() {
    let mut model = logged_in();
    model.keep(vec![fight(5)]);
    for (id, message) in [achievement(80001), profile(2, "Paimon")] {
        model.account_command(0, id, &message);
    }
    assert_eq!(model.uid, Some(2));
    assert!(model.account.done(80001));
    assert_eq!(model.history, [fight(5)]);
    // Someone else's profile, in co-op.
    let (id, message) = profile(3, "Lumine");
    model.account_command(0, id, &message);
    assert_eq!(model.uid, Some(2));
}

#[test]
fn a_batch_is_read_like_the_commands_it_holds() {
    let p = protocol::current();
    let item = |(id, message): (u16, Vec<u8>)| {
        let id = int(p.union.id, id.into());
        bytes(p.union.item, &[bytes(p.union.body, &message), id].concat())
    };
    let batch = [item(achievement(80001)), item(profile(2, "Paimon"))].concat();
    let mut model = logged_in();
    model.account_command(0, p.union.command, &batch);
    assert_eq!(model.uid, Some(2));
    assert!(model.account.done(80001));
}

#[test]
fn wishes_appear_as_they_are_made() {
    let p = protocol::current();
    let item = bytes(p.wish.item, &int(p.wish.id, 1074));
    let message = [int(p.wish.banner, 301), bytes(p.wish.entry, &item)].concat();
    let mut model = logged_in();
    let (id, profile) = profile(700_000_001, "Paimon");
    model.account_command(0, id, &profile);
    model.account_command(0, p.wish.command, &message);
    assert_eq!(model.wishes.wishes.len(), 1);
    assert_eq!(model.wishes.wishes[0].item, 10000074);
    assert_eq!(model.wishes.timezone, 1);
}

/// Nothing is written here: the account is only given at the end.
#[test]
fn a_whole_fight_waits_for_its_account() {
    let mut model = model();
    model.persistent = true;
    let mut fight: Fight = serde_json::from_value(serde_json::json!({
        "hits": [{
            "at": 5, "attacker": 1, "owner": 1, "source": "Unattributed", "indirect": false,
            "target": 2, "damage": 1.0, "crit": false, "element": "Pyro", "origin": "other",
        }],
    }))
    .unwrap();
    model.combat.fights.push_back(fight.clone());
    model.archive(0, true);
    // It resumed.
    fight.hits.push(fight.hits[0].clone());
    model.combat.fights[0] = fight.clone();
    model.archive(0, true);
    assert!(model.take_unsaved().fights.is_none());
    model.uid = Some(2);
    let (folder, fights) = model.take_unsaved().fights.unwrap();
    assert!(folder.ends_with("2/fights"));
    assert_eq!(fights, [fight]);
    assert_eq!(model.summary(5).unwrap().total, 2.0);
}

#[test]
fn clearing_leaves_nothing_of_the_previous_account() {
    let mut model = logged_in();
    for (id, message) in [achievement(80001), profile(2, "Paimon")] {
        model.account_command(0, id, &message);
    }
    model.keep(vec![fight(5)]);
    let goal = Goal {
        avatar: 10000002,
        level: 90,
        depot: 201,
        talents: [1; 3],
        weapon: None,
    };
    model.set_goal(goal);
    model.clear();
    assert_eq!(model.uid, None);
    assert!(model.goals.is_empty());
    assert!(model.history.is_empty() && !model.account.done(80001));
    let left = model.take_unsaved();
    assert!(left.files.is_empty() && left.fights.is_none());
}

#[test]
fn a_deleted_fight_no_longer_counts_but_can_come_back() {
    let mut model = logged_in();
    let at = Endgame::Theater;
    let fights = [(1, 5.0), (2, 9.0)].map(|(time, total)| Summary {
        total,
        endgame: Some(at),
        ..fight(time)
    });
    model.keep(fights.to_vec());
    assert_eq!(model.record(at), Some((2, 9.0)));
    model.mark(|marks| {
        marks.deleted.insert(2, 0);
    });
    assert_eq!(model.record(at), Some((1, 5.0)));
    assert_eq!(model.recent().map(|f| f.at).collect::<Vec<_>>(), [1]);
    assert_eq!(model.summary(2).unwrap().total, 9.0);
    // Pinned or deleted before the profile arrived.
    let (id, message) = profile(2, "Paimon");
    model.account_command(0, id, &message);
    assert!(model.marks.is_deleted(2));
    model.mark(|marks| {
        marks.deleted.remove(&2);
    });
    assert_eq!(model.record(at), Some((2, 9.0)));
}

#[test]
fn cleaning_spares_pinned_fights() {
    let folder = std::env::temp_dir().join(format!("cleaning-{}", std::process::id()));
    let account = folder.join("1");
    let now = 100 * DAY_MS;
    let saved = |at: i64| account.join(FIGHTS).join(format!("{at}.json.gz"));
    fs::create_dir_all(account.join(FIGHTS)).unwrap();
    fs::write(account.join(HISTORY), "").unwrap();
    for at in [1, 2, 3, now] {
        fs::write(saved(at), "").unwrap();
    }
    // Unreadable: nothing is deleted.
    fs::write(account.join(MARKS), "{").unwrap();
    delete_outdated(&folder, 30, now);
    assert!(saved(1).exists());
    let marks = Marks {
        pinned: [1].into(),
        deleted: [(3, now)].into(),
    };
    marks.save(&account.join(MARKS)).unwrap();
    delete_outdated(&folder, 30, now);
    let left = [1, 2, 3, now].map(|at| saved(at).exists());
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(left, [true, false, true, true]);
}

#[test]
fn only_fights_with_details_to_lose_expire() {
    let mut model = logged_in();
    let day = |n: i64| n * DAY_MS;
    model.keep((1..=6).map(|n| fight(day(n))).collect());
    // The first one only has its totals left.
    model.detailed = (2..=6).map(day).collect();
    model.mark(|marks| {
        marks.pinned.insert(day(2));
        marks.deleted.insert(day(3), day(6));
    });
    assert_eq!(model.expiring(90, day(94)), None);
    assert_eq!(model.expiring(90, day(96)), Some((2, day(4))));
    assert_eq!(model.expiring(0, day(900)), None);
}

#[test]
fn older_data_goes_to_its_own_account_only() {
    let folder = std::env::temp_dir().join(format!("accounts-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let account = r#"{"profile":{"nickname":"Lumine","rank":60,"signature":"","card":1,
            "picture":2},"achievements":{}}"#;
    let roster = |guid: u64| {
        format!(
            r#"{{"characters":[{{"avatar":10000002,"guid":{guid},"level":90,"ascension":6,
                "constellations":0,"friendship":10,"depot":201,"talents":[1,1,1],"stats":{{}},
                "equipped":[]}}],"items":{{}}}}"#
        )
    };
    fs::write(folder.join(ACCOUNT), account).unwrap();
    fs::write(folder.join(ROSTER), roster(7)).unwrap();
    fs::write(folder.join(HISTORY), "").unwrap();
    fs::create_dir_all(folder.join("logs")).unwrap();
    let mine: Roster = serde_json::from_str(&roster(7)).unwrap();
    let other: Roster = serde_json::from_str(&roster(8)).unwrap();

    adopt(&folder, 1, Some("Lumine"), &other);
    adopt(&folder, 1, Some("Paimon"), &mine);
    let found = list(&folder);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].uid, None);

    adopt(&folder, 1, Some("Lumine"), &mine);
    let found = list(&folder);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].uid, Some(1));
    assert_eq!(found[0].profile.as_ref().unwrap().nickname, "Lumine");
    assert!(folder.join("1").join(HISTORY).exists());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn deleting_an_account_leaves_the_others_and_the_settings() {
    let user = std::env::temp_dir().join(format!("aaru-delete-{}", std::process::id()));
    let _ = fs::remove_dir_all(&user);
    let files = [
        settings::FILE,
        "images/1.webp",
        "1/account.json",
        "1/fights/5.json.gz",
        "2/account.json",
        ACCOUNT,
        "fights/5.json.gz",
    ];
    for name in files {
        let path = user.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "{}").unwrap();
    }
    let left = || files.map(|name| user.join(name).exists());

    let aside = set_aside(&user, Some(1)).unwrap();
    assert!(aside.join("fights/5.json.gz").exists());
    assert_eq!(left(), [true, true, false, false, true, true, true]);
    assert!(list(&user).iter().all(|saved| saved.uid != Some(1)));
    assert!(set_aside(&user, Some(1)).is_err());

    set_aside(&user, None).unwrap();
    assert_eq!(left(), [true, true, false, false, true, false, false]);

    fs::create_dir(user.join("mine.deleted")).unwrap();
    delete_set_aside(&user);
    let mut names: Vec<_> = fs::read_dir(&user)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["2", "images", "mine.deleted", settings::FILE]);
    fs::remove_dir_all(&user).unwrap();
}

#[test]
fn the_account_being_played_cannot_be_deleted() {
    let mut model = model();
    model.uid = Some(1);
    assert!(!model.can_delete(Some(1)));
    model.persistent = true;
    assert!(model.can_delete(Some(1)));
    model.login.done = true;
    assert!(!model.can_delete(Some(1)) && model.can_delete(Some(2)));
    assert!(model.delete_account(Some(1)).is_err());
    // Someone logs in: the game has not told who yet.
    model.uid = None;
    assert!(!model.can_delete(Some(1)));
    model.uid = Some(1);
    model.wish_outcome = WishOutcome::Reading(0);
    assert!(!model.can_delete(Some(2)));
}

#[test]
fn what_the_player_says_of_a_character_changes_at_once() {
    use aaru_core::wishes::gifts::{Gift, Source};

    let mut model = model();
    let version = model.version;
    let gift = Gift {
        avatar: 10000021,
        copies: 1,
        source: Source::Event,
        note: String::new(),
        at: None,
    };
    model.tell_gifts(|gifts| gifts.add(gift.clone())).unwrap();
    assert_eq!(model.gifts.of(10000021).next(), Some(&gift));
    assert!(model.version > version);
}

#[test]
fn a_character_given_by_a_quest_is_noted_on_arrival() {
    use aaru_core::wishes::gifts::Source;

    let kaeya = 10000015;
    let p = &protocol::current().gain;
    let message = [int(p.character_reason, 2), int(p.avatar, kaeya)].concat();
    let mut model = logged_in();
    model.account_command(1_000, p.character, &message);
    assert_eq!(model.gifts, Gifts::default(), "no player is known yet");
    model.uid = Some(1);
    model.account_command(1_000, p.character, &message);
    let gift = model.gifts.of(kaeya).next().unwrap();
    assert_eq!((gift.source, gift.at), (Source::Quest, Some(1_000)));
}
