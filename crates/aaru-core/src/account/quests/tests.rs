use super::{Kind, POINTS, QUESTS, Status, Texts, at, is_done, points_done};
use crate::account::Account;
use crate::account::roster::{Character, Roster};
use crate::lang::Lang;
use crate::map;

#[test]
fn a_point_is_done_with_all_its_quests() {
    // The Festering Fang and In the Mountains.
    let finished = |ids: &[u64]| is_done(7113, &ids.iter().copied().collect());
    assert!(!finished(&[]));
    assert!(!finished(&[70102]));
    assert!(finished(&[70102, 70141]));
    assert!(!is_done(1, &[70102].into()));
    // Not to be Missed, or Time Waits For No Man.
    assert!(is_done(1700, &[20602].into()) && is_done(1700, &[20603].into()));
    assert_eq!(points_done(5, &[70102, 70141].into()), 0);
}

#[test]
fn says_what_comes_before_a_quest() {
    // The Exile: Blooming, then A Gifted Rose: Prickly as Thorns.
    let next = super::find(73204).unwrap();
    let mut account = Account::default();
    assert!(
        matches!(next.status(&account, &Roster::default()), Status::After(quest) if quest.id() == 73203)
    );
    account.quests.insert(73203);
    assert!(matches!(
        next.status(&account, &Roster::default()),
        Status::Unknown
    ));
    account.open_quests.insert(73204);
    assert!(matches!(
        next.status(&account, &Roster::default()),
        Status::Open
    ));
    // Two others of the same story: one to do, one that waits for its own next step.
    account.open_quests.insert(73207);
    account.quest_steps = [7320410, 7320709].into();
    assert!(matches!(
        next.status(&account, &Roster::default()),
        Status::Open
    ));
    let later = super::find(73207).unwrap();
    assert!(matches!(
        later.status(&account, &Roster::default()),
        Status::Waiting
    ));
    account.quests.insert(73204);
    assert!(matches!(
        next.status(&account, &Roster::default()),
        Status::Done
    ));
    for quest in QUESTS.iter() {
        assert!(!quest.before.iter().any(|id| quest.ids.contains(id)));
    }
}

#[test]
fn knows_the_primogems_of_a_quest() {
    // Seen in the game: 30 for The Exile: Blooming, 20 for All Good Reunions Follow a Search.
    let primogems = |id| super::find(id).unwrap().primogems;
    assert_eq!((primogems(73203), primogems(75247)), (30, 20));
    // From game8.co: Moonfinger, Heart of Glaze. From the wiki: the end of Snezhnaya.
    assert_eq!((primogems(1011), primogems(1023)), (30, 30));
    assert_eq!(
        [7033, 7034, 7035, 7036, 7037].map(primogems),
        [30, 30, 0, 30, 30]
    );
}

#[test]
fn a_quest_without_a_place_shows_once_received() {
    let lost = |q: &&super::Quest| q.point.is_none() && q.start.is_none() && q.chapter == 0;
    let quest = QUESTS.iter().find(lost).unwrap();
    let mut account = Account::default();
    assert!(!quest.is_shown(&account, &Roster::default()));
    account.open_quests.insert(quest.id());
    assert!(quest.is_shown(&account, &Roster::default()));
    account.quests.insert(quest.id());
    assert!(quest.is_shown(&account, &Roster::default()));
}

#[test]
fn a_quest_that_cannot_be_done_shows_once_received() {
    // Theater Mechanicus twice, Mondstadters in Liyue, The Illumiscreen, Reunite, My Shroom
    // Buddies!, a tea party of Sandrone, and Gliding Training at Windrise.
    for id in [72656, 40000, 41343, 41357, 73355, 74249, 482] {
        let quest = super::find(id).unwrap();
        let mut account = Account::default();
        assert!(!quest.is_shown(&account, &Roster::default()), "{id}");
        account.open_quests.insert(id);
        assert!(quest.is_shown(&account, &Roster::default()));
    }
    // An event that stayed, one behind another quest, and what opens the Witch's Homework.
    for id in [10500, 73209, 70690] {
        assert!(
            super::find(id)
                .unwrap()
                .is_shown(&Account::default(), &Roster::default())
        );
    }
}

#[test]
fn a_quest_of_a_character_counts_once_they_are_owned() {
    // The Witch's Homework of Razor, and the Witch's Revelation of Cyno.
    let (razor, cyno) = (super::find(10008).unwrap(), super::find(74693).unwrap());
    let mut account = Account::default();
    account.quests.extend([70690, 74691]);
    let mut roster = Roster::default();
    roster.characters.push(Character::newcomer(10000020));
    roster.characters[0].level = 69;
    assert!(razor.is_shown(&account, &roster) && !cyno.is_shown(&account, &roster));
    assert_eq!((razor.kind, cyno.kind), (Kind::Homework, Kind::Revelation));
    assert!(cyno.is_out_of_reach(&account, &roster));
    assert!(!razor.is_out_of_reach(&account, &roster));
    let status = razor.status(&account, &roster);
    assert!(matches!(status, Status::Level(10000020, 70)));
    roster.characters[0].level = 70;
    assert!(matches!(razor.status(&account, &roster), Status::Unknown));
}

#[test]
fn a_quest_given_instead_of_another_replaces_it() {
    // Not to be Missed, or Time Waits For No Man.
    let mut account = Account::default();
    let quest = super::find(20602).unwrap();
    assert!(quest.is_shown(&account, &Roster::default()));
    account.quests.insert(20603);
    assert!(!quest.is_shown(&account, &Roster::default()));
}

#[test]
fn every_quest_has_a_name_and_a_place_on_a_known_map() {
    for lang in Lang::ALL {
        let texts = Texts::load(lang).unwrap();
        assert_eq!(texts.regions().len(), 8);
        for quest in QUESTS.iter() {
            assert!(!texts.title(quest).is_empty(), "{}", quest.id());
            assert!(quest.region == 0 || texts.region(quest.region).is_some());
            assert!(
                quest
                    .start
                    .is_none_or(|(scene, _)| map::of(scene).is_some())
            );
            assert!(
                quest
                    .point
                    .is_none_or(|(scene, _)| map::of(scene).is_some())
            );
        }
    }
    let world = QUESTS.iter().filter(|q| q.kind == Kind::World);
    assert!(world.clone().filter(|q| q.point.is_some()).count() > 400);
}

#[test]
fn every_point_has_its_quests() {
    for id in POINTS.keys() {
        assert!(!at(*id).is_empty(), "{id}");
    }
    // Pursuit, that two numbers have.
    assert_eq!(at(56783).len(), 1);
}
