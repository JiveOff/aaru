use auto_artifactarium::r#gen::protos;
use auto_artifactarium::r#gen::protos::{
    AvatarFetterInfo, AvatarInfo, Equip, Reliquary, equip, item,
};
use protobuf::Message as _;

use super::character::{ASCENSION, EXPERIENCE, LEVEL, OWNED};
use super::packets::TRIAL_INFO;
use super::*;
use crate::account::gear::Stat;
use crate::account::materials;

const NEUVILLETTE: u32 = 10000087;

/// Sands of the same set, all +0: the Mastery ones were lost
/// among those without any.
#[test]
fn a_main_stat_comes_before_the_same_substat() {
    let sands = |main, subs: &[u32], inactive: &[u32]| Artifact {
        id: 49553,
        level: 1,
        main,
        subs: subs.to_vec(),
        inactive_subs: inactive.to_vec(),
        locked: false,
        starred: false,
        elixir: false,
    };
    let (mastery, recharge) = (10008, 10007);
    let standing = |a: Artifact| a.standing(Stat::ElementMastery);
    let main = standing(sands(mastery, &[], &[]));
    assert_eq!((main.0, main.1.round()), (Standing::Main, 28.));
    let active = standing(sands(recharge, &[501244], &[]));
    assert_eq!((active.0, active.1.round()), (Standing::Active, 23.));
    let inactive = standing(sands(recharge, &[], &[501244]));
    assert_eq!(inactive.0, Standing::Inactive);
    let absent = standing(sands(recharge, &[], &[]));
    assert_eq!(absent, (Standing::Absent, 0.));
    assert!(main > active && active > inactive && inactive > absent);
}

fn info(friendship: u32) -> AvatarInfo {
    let depot = gear::depot(8701).unwrap();
    let mut info = AvatarInfo {
        avatar_id: NEUVILLETTE,
        guid: 500,
        skill_depot_id: 8701,
        talent_id_list: vec![871, 872, 873],
        equip_guid_list: (1..=6).collect(),
        ..Default::default()
    };
    info.skill_level_map.insert(depot.skills[0], 10);
    info.skill_level_map.insert(depot.skills[1], 9);
    info.proud_skill_extra_level_map.insert(depot.groups[0], 3);
    info.fight_prop_map.insert(MAX_HP, 47533.0);
    info.fetter_info = Some(AvatarFetterInfo {
        exp_level: friendship,
        ..Default::default()
    })
    .into();
    info
}

#[test]
fn reads_a_character_with_constellation_bonuses() {
    let c = Character::new(&info(10)).unwrap();
    assert_eq!((c.constellations, c.friendship), (3, 10));
    assert_eq!(c.talents, [13, 9, 1]);
    assert_eq!(c.base_talents, [10, 9, 1]);
    assert_eq!(c.stat(MAX_HP), 47533.0);
    assert_eq!(c.stat(ATTACK), 0.0);
}

#[test]
fn sorts_characters() {
    // Yelan is newer than Ayato, whose ID is higher.
    let (amber, hu_tao, yelan, ayato) = (10000021, 10000046, 10000060, 10000066);
    let traveler = 10000005;
    let one = |avatar, level, friendship| Character {
        level,
        friendship,
        ..Character::newcomer(avatar)
    };
    let mut list = [
        one(traveler, 90, 1),
        one(ayato, 80, 10),
        one(amber, 90, 10),
        one(yelan, 80, 3),
        one(hu_tao, 90, 8),
    ];
    for (sort, expected) in [
        (Sort::Release, [yelan, ayato, hu_tao, amber, traveler]),
        (Sort::Level, [hu_tao, traveler, amber, yelan, ayato]),
        (Sort::Rarity, [hu_tao, traveler, yelan, ayato, amber]),
        (Sort::Friendship, [amber, ayato, hu_tao, yelan, traveler]),
    ] {
        list.sort_by_key(|c| c.sort_key(sort));
        assert_eq!(list.each_ref().map(|c| c.avatar), expected, "{sort:?}");
    }
}

#[test]
fn adds_a_character_obtained_since_login() {
    use auto_artifactarium::r#gen::protos::PropValue;
    use protobuf::Message as _;

    const UNNAMED: u16 = 1;
    const AMBER: u32 = 10000021;
    let of = |uid: u64, friendship| {
        let mut info = AvatarInfo {
            avatar_id: AMBER,
            guid: uid << 32 | 9,
            equip_guid_list: vec![uid << 32 | 8],
            ..info(friendship)
        };
        let level = PropValue {
            type_: LEVEL,
            val: 1,
            ..Default::default()
        };
        info.prop_map.insert(LEVEL, level);
        info
    };
    let sent = |info: &AvatarInfo| {
        let info = info.write_to_bytes().unwrap();
        let length = [info.len() as u8 | 0x80, (info.len() >> 7) as u8];
        [int(5, 1), vec![11 << 3 | 2], length.to_vec(), info].concat()
    };
    let first = AvatarInfo {
        guid: 7 << 32 | 1,
        ..info(10)
    };
    let mut roster = Roster {
        characters: vec![Character::new(&first).unwrap()],
        ..Roster::default()
    };
    // Another player's, then one lent by a quest.
    assert!(!roster.command(0, UNNAMED, &sent(&of(8, 1))));
    assert!(!roster.command(0, UNNAMED, &sent(&of(7, 0))));
    assert_eq!(roster.characters.len(), 1);

    // As seen when Amber joined: her bow goes in the bag, then she comes.
    let bytes =
        |field: u8, content: Vec<u8>| [vec![field << 3 | 2, content.len() as u8], content].concat();
    let bow = bytes(6, bytes(2, int(1, 1)));
    let bow = [int(1, 15101), int(2, 7 << 32 | 8), bow].concat();
    let bow = [int(13, 1), bytes(14, bow)].concat();
    assert!(roster.command(0, UNNAMED, &bow));
    assert!(roster.command(0, UNNAMED, &sent(&of(7, 1))));
    assert!(!roster.command(0, UNNAMED, &sent(&of(7, 1))));
    assert_eq!(roster.characters.len(), 2);
    let amber = roster.character(AMBER.into()).unwrap();
    assert_eq!(amber.level, 1);
    assert_eq!(roster.weapon(amber).map(|w| w.id), Some(15101));
}

#[test]
fn a_trial_character_is_not_owned() {
    assert!(Character::new(&info(0)).is_none());
    let of_type = |avatar_type| AvatarInfo {
        avatar_type,
        ..info(10)
    };
    assert!(Character::new(&of_type(OWNED)).is_some());
    assert!(Character::new(&of_type(3)).is_none());
}

/// A lent character has the ID of the player's own one, not its GUID.
#[test]
fn a_lent_character_does_not_dress_the_real_one() {
    let p = protocol::current();
    let weapon = Weapon {
        id: 15101,
        level: 90,
        experience: 0,
        ascension: 6,
        refinement: 1,
        locked: false,
    };
    let mut owner = Character::new(&info(10)).unwrap();
    owner.equipped = vec![1];
    let mut roster = Roster {
        characters: vec![owner],
        items: HashMap::from([(1, Item::Weapon(weapon.clone())), (2, Item::Weapon(weapon))]),
        ..Roster::default()
    };
    let team = |guid| {
        let nested = |field: u32, content: Vec<u8>| {
            let length = u8::try_from(content.len()).unwrap();
            [vec![(field << 3 | 2) as u8, length], content].concat()
        };
        let bow = nested(p.entity.weapon, int(p.entity.weapon_guid, 2));
        let avatar = [int(p.entity.avatar_id, NEUVILLETTE.into()), bow].concat();
        let entity = nested(p.team.entity, nested(p.entity.avatar, avatar));
        let member = [entity, int(p.team.avatar_guid, guid)].concat();
        nested(p.team.member, member)
    };
    assert!(!roster.command(0, p.team.command, &team(900)));
    assert_eq!(roster.characters[0].equipped, [1]);
    assert!(roster.command(0, p.team.command, &team(500)));
    assert_eq!(roster.characters[0].equipped, [2]);
}

/// As in a trial of Sandrone, on 2026-12-29: she comes, then the team has her.
#[test]
fn shows_a_lent_character_while_they_play() {
    const UNNAMED: u16 = 1;
    let p = protocol::current();
    let nested = |field: u32, content: Vec<u8>| {
        let length = [content.len() as u8 | 0x80, (content.len() >> 7) as u8];
        [vec![(field << 3 | 2) as u8], length.to_vec(), content].concat()
    };
    let mut trial = info(0);
    (trial.avatar_type, trial.guid) = (3, 7 << 32 | 90);
    trial.equip_guid_list = vec![7 << 32 | 91];
    let level = protos::PropValue {
        type_: LEVEL,
        val: 90,
        ..Default::default()
    };
    trial.prop_map.insert(LEVEL, level);
    let bow = nested(6, nested(2, [int(1, 90), int(3, 6)].concat()));
    let bow = [int(1, 15101), int(2, 7 << 32 | 91), bow].concat();
    let trial = [
        trial.write_to_bytes().unwrap(),
        nested(TRIAL_INFO, [int(1, 1133), nested(2, bow)].concat()),
    ];
    let arrival = [int(5, 1), nested(11, trial.concat())].concat();
    let team = |guid| {
        let avatar = nested(p.entity.avatar, int(p.entity.avatar_id, NEUVILLETTE.into()));
        let member = [nested(p.team.entity, avatar), int(p.team.avatar_guid, guid)];
        nested(p.team.member, member.concat())
    };
    let own = AvatarInfo {
        guid: 7 << 32 | 1,
        ..info(10)
    };
    let mut roster = Roster {
        characters: vec![Character::new(&own).unwrap()],
        ..Roster::default()
    };
    let before = serde_json::to_value(&roster).unwrap();
    let played = |roster: &Roster| roster.played(NEUVILLETTE.into()).unwrap().guid;

    assert!(roster.command(0, UNNAMED, &arrival));
    assert_eq!(roster.lent().count(), 0);
    assert!(roster.command(0, p.team.command, &team(7 << 32 | 90)));
    let lent = roster.lent().next().unwrap();
    assert_eq!((lent.level, lent.guid), (90, 7 << 32 | 90));
    assert_eq!(
        roster.weapon(lent).map(|w| (w.id, w.level)),
        Some((15101, 90))
    );
    assert_eq!(played(&roster), 7 << 32 | 90);
    // A fight keeps what was played, and reads it again.
    let fight = roster.only(&[NEUVILLETTE.into()]);
    let fight: Roster = serde_json::from_value(serde_json::to_value(&fight).unwrap()).unwrap();
    assert_eq!(fight.lent_avatars().next(), Some(u64::from(NEUVILLETTE)));
    assert!(fight.weapon(&fight.characters[0]).is_some());
    assert_eq!(roster.characters.len(), 1);
    assert_eq!(roster.all_weapons().count(), 0);
    assert_eq!(serde_json::to_value(&roster).unwrap(), before);

    assert!(roster.command(0, p.team.command, &team(7 << 32 | 1)));
    assert_eq!((roster.lent().count(), played(&roster)), (0, 7 << 32 | 1));
}

/// As in a DPS test of the Miliastra, on 2026-12-31.
#[test]
fn a_copy_of_an_owned_character_is_not_lent() {
    const UNNAMED: u16 = 1;
    let p = protocol::current();
    let nested = |field: u32, content: Vec<u8>| {
        let length = [content.len() as u8 | 0x80, (content.len() >> 7) as u8];
        [vec![(field << 3 | 2) as u8], length.to_vec(), content].concat()
    };
    let mut copy = AvatarInfo {
        avatar_type: 3,
        guid: 7 << 32 | 90,
        equip_guid_list: vec![7 << 32 | 91],
        ..info(0)
    };
    let level = protos::PropValue {
        type_: LEVEL,
        val: 90,
        ..Default::default()
    };
    copy.prop_map.insert(LEVEL, level);
    let worn = nested(TRIAL_INFO, nested(2, int(1, 15101)));
    let copy = [copy.write_to_bytes().unwrap(), worn].concat();
    let arrival = [int(5, 1), nested(11, copy)].concat();
    let avatar = nested(p.entity.avatar, int(p.entity.avatar_id, NEUVILLETTE.into()));
    let guid = int(p.team.avatar_guid, 7 << 32 | 90);
    let member = [nested(p.team.entity, avatar), guid].concat();
    let team = nested(p.team.member, member);
    let own = AvatarInfo {
        guid: 7 << 32 | 1,
        ..info(10)
    };
    let mut roster = Roster {
        characters: vec![Character::new(&own).unwrap()],
        ..Roster::default()
    };

    roster.command(0, UNNAMED, &arrival);
    roster.command(0, p.team.command, &team);
    assert_eq!(roster.lent().count(), 0);
    let played = roster.played(NEUVILLETTE.into()).unwrap();
    assert_eq!((played.guid, played.lent), (7 << 32 | 1, false));
    let fight = roster.only(&[NEUVILLETTE.into()]);
    assert_eq!(fight.lent_avatars().count(), 0);

    // One that the player does not have stays apart.
    roster.characters[0].avatar = 10000021;
    roster.command(0, UNNAMED, &arrival);
    assert_eq!(roster.lent().count(), 1);
}

#[test]
fn the_shooter_mode_traveler_is_left_out() {
    let traveler = |avatar_id| AvatarInfo {
        avatar_id,
        ..info(10)
    };
    assert!(Character::new(&traveler(10000005)).is_some());
    assert!(Character::new(&traveler(10000134)).is_none());
    assert!(Character::new(&traveler(10000135)).is_none());
}

#[test]
fn joins_equipment_and_counts_sets() {
    let p = protocol::current();
    let piece = |set, slot| {
        let id = (1..100_000)
            .find(|id| gear::artifact(*id).is_some_and(|a| (a.set, a.slot) == (set, slot)));
        Item::Artifact(Artifact {
            id: id.unwrap(),
            level: 21,
            main: 0,
            subs: Vec::new(),
            inactive_subs: Vec::new(),
            locked: false,
            starred: false,
            elixir: false,
        })
    };
    let weapon = Weapon {
        id: 14514,
        level: 90,
        experience: 0,
        ascension: 6,
        refinement: 1,
        locked: false,
    };
    let mut roster = Roster {
        characters: vec![Character::new(&info(10)).unwrap()],
        items: HashMap::from([
            (1, Item::Weapon(weapon.clone())),
            (2, piece(15031, 4)),
            (3, piece(15031, 0)),
            (4, piece(15005, 2)),
            (5, piece(15031, 3)),
        ]),
        ..Roster::default()
    };
    let c = roster.character(NEUVILLETTE.into()).unwrap();
    assert_eq!(roster.weapon(c), Some(&weapon));
    let filled = roster.artifacts(c).map(|a| a.is_some());
    assert_eq!(filled, [true, false, true, true, true]);
    assert_eq!(roster.sets(c), [(15031, 3)]);
    assert_eq!(
        (roster.artifact_count(), roster.all_weapons().count()),
        (4, 1)
    );
    assert!(
        roster
            .all_artifacts()
            .all(|a| a.owner == Some(NEUVILLETTE.into()))
    );
    // An unreadable message does not empty the list.
    assert!(!roster.command(0, p.avatars.command, &[0xff]));
    assert_eq!(roster.characters.len(), 1);
}

/// Integer field of a message, with one- or two-byte values.
fn int(field: u32, value: u64) -> Vec<u8> {
    let varint = |mut v: u64| {
        let mut out = Vec::new();
        while v > 0x7f {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
        out
    };
    [varint(u64::from(field << 3)), varint(value)].concat()
}

#[test]
fn keeps_inactive_substats_apart() {
    // 5-star flower, "+0".
    let reliquary = equip::Detail::Reliquary(Reliquary {
        level: 1,
        append_prop_id_list: vec![501_221, 501_201],
        unactivated_prop_id_list: vec![501_231],
        starred: true,
        elixer_choices: vec![1, 2],
        ..Default::default()
    });
    let equip = Equip {
        is_locked: false,
        detail: Some(reliquary),
        ..Default::default()
    };
    let item = Item::new(23_684, item::Detail::Equip(equip));
    let Some(Item::Artifact(mut artifact)) = item else {
        panic!("not an artifact");
    };
    assert_eq!(artifact.subs, [501_221, 501_201]);
    assert!(artifact.starred && artifact.elixir);
    let inactive = |a: &Artifact| a.inactive().map(|(s, at)| (s.stat, at)).collect::<Vec<_>>();
    let expected = gear::sub_stats(&[501_231])[0].stat;
    assert_eq!(inactive(&artifact), [(expected, 4)]);
    artifact.level = 4;
    assert_eq!(inactive(&artifact), [(expected, 4)]);
    // Data saved by an earlier version.
    let mut saved = serde_json::to_value(&artifact).unwrap();
    for field in ["inactive_subs", "starred", "elixir"] {
        saved.as_object_mut().unwrap().remove(field);
    }
    let saved: Artifact = serde_json::from_value(saved).unwrap();
    assert!(saved.inactive_subs.is_empty() && !saved.starred && !saved.elixir);
}

#[test]
fn follows_a_changed_piece_right_away() {
    let p = protocol::current();
    let plume = |id| {
        Item::Artifact(Artifact {
            id,
            level: 21,
            main: 0,
            subs: Vec::new(),
            inactive_subs: Vec::new(),
            locked: false,
            starred: false,
            elixir: false,
        })
    };
    let mut plumes = (1..100_000).filter(|id| gear::artifact(*id).is_some_and(|a| a.slot == 1));
    let (old, new) = (plumes.next().unwrap(), plumes.next().unwrap());
    let mut owner = Character::new(&info(10)).unwrap();
    owner.equipped = vec![1];
    let mut other = owner.clone();
    (other.avatar, other.guid, other.equipped) = (1, 501, vec![2]);
    let mut roster = Roster {
        characters: vec![owner, other],
        items: HashMap::from([(1, plume(old)), (2, plume(new))]),
        ..Roster::default()
    };
    let shown = |r: &Roster, i: usize| r.artifacts(&r.characters[i])[1].map(|a| a.id);
    let equip = |item: &[u8]| {
        [
            int(p.equip.avatar_guid, 500),
            int(p.equip.slot, 2),
            item.to_vec(),
        ]
        .concat()
    };
    let mut entry = int(p.stats.id, MAX_HP.into());
    entry.push((p.stats.value << 3 | 5) as u8);
    entry.extend(40_000f32.to_le_bytes());
    let mut stats = int(p.stats.avatar_guid, 500);
    stats.push((p.stats.entry << 3 | 2) as u8);
    stats.push(entry.len() as u8);
    stats.extend(entry);

    // Without a recent change, these are combat buffs.
    assert!(!roster.command(0, p.stats.command, &stats));
    assert!(roster.command(1000, p.equip.command, &equip(&int(p.equip.item_guid, 2))));
    assert_eq!((shown(&roster, 0), shown(&roster, 1)), (Some(new), None));
    assert!(roster.command(1500, p.stats.command, &stats));
    assert_eq!(roster.characters[0].stat(MAX_HP), 40_000.0);
    assert!(!roster.command(60_000, p.stats.command, &stats));
    // Already worn, then removed.
    assert!(!roster.command(60_000, p.equip.command, &equip(&int(p.equip.item_guid, 2))));
    assert!(roster.command(60_000, p.equip.command, &equip(&[])));
    assert_eq!(shown(&roster, 0), None);
}

#[test]
fn follows_the_bag() {
    use auto_artifactarium::r#gen::protos::{Equip, Item, Material, Weapon};
    use protobuf::Message as _;

    const UID: u64 = 700_000_000;
    const HOOK: u32 = 100021;
    const SWORD: u32 = 11509;
    /// An ID that no known message has.
    const UNNAMED: u16 = 1;
    let guid = |n: u64| (UID << 32) + n;
    let stack = |n, item_id, count| Item {
        item_id,
        guid: guid(n),
        detail: Some(item::Detail::Material(Material {
            count,
            ..Default::default()
        })),
        ..Default::default()
    };
    let sword = |n, level| Item {
        item_id: SWORD,
        guid: guid(n),
        detail: Some(item::Detail::Equip(Equip {
            detail: Some(equip::Detail::Weapon(Weapon {
                level,
                ..Default::default()
            })),
            ..Default::default()
        })),
        ..Default::default()
    };
    // Items in field 6, and the kind of storage in field 1.
    let message = |items: &[Item]| {
        let mut out = int(1, 1);
        for item in items {
            let bytes = item.write_to_bytes().unwrap();
            out.push(6 << 3 | 2);
            out.push(bytes.len() as u8);
            out.extend(bytes);
        }
        out
    };
    let items = protocol::current().items.command;
    let mut owner = Character::new(&info(10)).unwrap();
    owner.guid = guid(1);
    let mut roster = Roster {
        characters: vec![owner],
        ..Default::default()
    };

    let mut all: Vec<Item> = (10..20).map(|n| stack(n, 112000 + n as u32, 5)).collect();
    all.extend([stack(20, HOOK, 7), sword(21, 1)]);
    assert!(roster.command(0, items, &message(&all)));
    let hooks = |r: &Roster| r.materials().get(&u64::from(HOOK)).copied();
    let levels = |r: &Roster| -> Vec<u32> { r.all_weapons().map(|(w, _)| w.level).collect() };
    assert_eq!((hooks(&roster), roster.materials().len()), (Some(7), 11));
    assert_eq!(roster.count_of(HOOK.into()), 7);

    // Picked up, then a weapon raised, then everything of a kind spent.
    assert!(roster.command(1, UNNAMED, &message(&[stack(20, HOOK, 8)])));
    assert!(!roster.command(1, UNNAMED, &message(&[stack(20, HOOK, 8)])));
    assert!(roster.command(2, UNNAMED, &message(&[sword(21, 20)])));
    assert_eq!((hooks(&roster), levels(&roster)), (Some(8), vec![20]));
    let varint = |v: u64| int(1, v)[1..].to_vec();
    let gone = |n: u64| {
        let list = varint(guid(n));
        [int(1, 1), vec![5 << 3 | 2, list.len() as u8], list].concat()
    };
    assert!(roster.command(3, UNNAMED, &gone(20)));
    assert!(!roster.command(3, UNNAMED, &gone(20)));
    assert_eq!(hooks(&roster), None);

    // Many things at once.
    let many: Vec<Item> = (10..20).map(|n| stack(n, 112000 + n as u32, 6)).collect();
    assert!(roster.command(4, UNNAMED, &message(&many)));
    assert_eq!(roster.materials().values().sum::<u64>(), 60);
    assert_eq!(levels(&roster), [20]);

    // Another player's item.
    let mut other = stack(20, HOOK, 9);
    other.guid += 1 << 32;
    assert!(!roster.command(4, UNNAMED, &message(&[other])));

    // An empty bag must survive an older file, and the other way round.
    let saved = serde_json::to_value(&roster).unwrap();
    assert_eq!(
        serde_json::from_value::<Roster>(saved.clone()).unwrap(),
        roster
    );
    let mut older = saved;
    older.as_object_mut().unwrap().remove("stacks");
    older.as_object_mut().unwrap().remove("wallet");
    assert!(
        serde_json::from_value::<Roster>(older)
            .unwrap()
            .materials()
            .is_empty()
    );
}

#[test]
fn follows_levels_and_talents() {
    const UNNAMED: u16 = 1;
    let mut roster = Roster {
        characters: vec![Character::new(&info(10)).unwrap()],
        ..Roster::default()
    };
    let skills = gear::depot(8701).unwrap().skills;
    let entry = |key: u32, value: &[u8]| {
        let entry = [int(1, key.into()), value.to_vec()].concat();
        [vec![3 << 3 | 2, entry.len() as u8], entry].concat()
    };
    let level = |guid, level| {
        let map = [entry(LEVEL, &int(2, level)), entry(EXPERIENCE, &[])].concat();
        [int(7, guid), map, entry(ASCENSION, &int(2, 6))].concat()
    };
    roster.characters[0].experience = 40;
    assert!(roster.command(0, UNNAMED, &level(500, 81)));
    let c = &roster.characters[0];
    assert_eq!((c.level, c.ascension, c.experience), (81, 6, 0));
    // Nothing new, someone else's, nonsense.
    assert!(!roster.command(0, UNNAMED, &level(500, 81)));
    assert!(!roster.command(0, UNNAMED, &level(501, 85)));
    assert!(!roster.command(0, UNNAMED, &level(500, 4000)));

    // The skill from 9 to 10: request, answer, then the answer again.
    let request = [int(1, 500), int(2, skills[1].into()), int(3, 9)].concat();
    let answer = [request.clone(), int(4, 10)].concat();
    assert!(!roster.command(0, UNNAMED, &request));
    assert!(roster.command(0, UNNAMED, &answer));
    assert!(!roster.command(0, UNNAMED, &answer));
    let c = &roster.characters[0];
    assert_eq!((c.base_talents, c.talents), ([10, 10, 1], [13, 10, 1]));
}

#[test]
fn follows_constellations() {
    let id = protocol::current().constellation.command;
    let mut roster = Roster {
        characters: vec![Character::new(&info(10)).unwrap()],
        ..Roster::default()
    };
    roster.characters[0].constellations = 1;
    let talents = &gear::depot(8701).unwrap().talents;
    assert_eq!(talents.len(), 6);
    let unlock = |guid, rank: usize| [int(7, guid), int(13, talents[rank])].concat();
    // Someone else's, one already known, then the next one, twice.
    assert!(!roster.command(0, id, &unlock(501, 1)));
    assert!(!roster.command(0, id, &unlock(500, 0)));
    assert!(roster.command(0, id, &unlock(500, 1)));
    assert!(!roster.command(0, id, &unlock(500, 1)));
    assert_eq!(roster.characters[0].constellations, 2);
}

#[test]
fn follows_the_element_of_the_traveler() {
    let id = protocol::current().talent_set.command;
    let bytes =
        |field: u8, content: Vec<u8>| [vec![field << 3 | 2, content.len() as u8], content].concat();
    let entry = |field, key, value| bytes(field, [int(1, key), int(2, value)].concat());
    let change = |guid, rest: Vec<u8>| {
        let levels = [(10068, 1), (100_553, 6), (10067, 8)];
        let levels = levels.map(|(skill, level)| entry(1, skill, level)).concat();
        [levels, int(3, 9), int(6, 704), rest, int(13, guid)].concat()
    };
    let lumine = AvatarInfo {
        avatar_id: 10000007,
        skill_depot_id: 701,
        talent_id_list: Vec::new(),
        ..info(1)
    };
    let mut roster = Roster {
        characters: vec![Character::new(&lumine).unwrap()],
        ..Roster::default()
    };
    assert!(gear::depot(roster.characters[0].depot).is_none());

    // Someone else's, then the player's, then the same again.
    assert!(!roster.command(0, id, &change(501, Vec::new())));
    assert!(roster.command(0, id, &change(500, Vec::new())));
    assert!(!roster.command(0, id, &change(500, Vec::new())));
    let c = &roster.characters[0];
    let element = gear::depot(c.depot).and_then(gear::Depot::element);
    assert_eq!(element, Some(Element::Anemo));
    assert_eq!((c.base_talents, c.talents), ([6, 8, 1], [6, 8, 1]));
    assert_eq!(c.constellations, 0);

    // With constellations, one of which raises the burst.
    let raised = [entry(4, 739, 3), bytes(11, vec![71, 72, 73])].concat();
    assert!(roster.command(0, id, &change(500, raised)));
    let c = &roster.characters[0];
    assert_eq!((c.base_talents, c.talents), ([6, 8, 1], [6, 8, 4]));
    assert_eq!(c.constellations, 3);
}

#[test]
fn follows_mora() {
    use auto_artifactarium::r#gen::protos::{PropValue, prop_value};
    use protobuf::Message as _;

    // A map entry, as the game sends one after each change.
    let property = |id: u32, value: i64| {
        let value = PropValue {
            type_: id,
            val: value,
            value: Some(prop_value::Value::Ival(value)),
            ..Default::default()
        };
        let value = value.write_to_bytes().unwrap();
        let entry = [
            int(1, id.into()),
            vec![2 << 3 | 2, value.len() as u8],
            value,
        ]
        .concat();
        [vec![8 << 3 | 2, entry.len() as u8], entry].concat()
    };
    let mut roster = Roster::default();
    assert!(has_wallet(1, &property(10016, 1_234_567)));
    assert!(roster.command(0, 1, &property(10016, 1_234_567)));
    assert_eq!(roster.currency(materials::MORA), Some(1_234_567));
    assert_eq!(roster.currency(materials::PRIMOGEM), None);
    // Stamina, for example.
    assert!(!roster.command(0, 1, &property(10011, 24_000)));
    // Everything spent.
    assert!(roster.command(0, 1, &property(10016, 0)));
    assert_eq!(roster.currency(materials::MORA), Some(0));
}
