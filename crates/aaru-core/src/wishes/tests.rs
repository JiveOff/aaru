use std::fs;

use super::*;
use crate::wishes::banners::Luck;

fn at(minute: i64) -> NaiveDateTime {
    chrono::DateTime::from_timestamp(1_700_000_000 + minute * 60, 0)
        .unwrap()
        .naive_utc()
}

fn wish(id: u64, minute: i64, stars: u8) -> Wish {
    Wish {
        id,
        gacha: 301,
        time: at(minute),
        stars,
        item: 11301,
        name: String::new(),
        pity: None,
        live: false,
        radiance: None,
    }
}

fn real(minute: i64, stars: u8) -> Wish {
    wish(FIRST_REAL_ID + minute as u64, minute, stars)
}

#[test]
fn counts_pity_per_rarity_and_across_character_banners() {
    let mut history = History::default();
    let mut wishes: Vec<Wish> = [3, 4, 3, 5, 3, 4, 3]
        .into_iter()
        .enumerate()
        .map(|(i, stars)| real(i as i64, stars))
        .collect();
    wishes[3].gacha = 400;
    wishes.push(Wish {
        gacha: 302,
        ..real(9, 3)
    });
    assert_eq!(history.merge(wishes), 8);
    let pulls = history.pulls(Banner::Character);
    let pity: Vec<u32> = pulls.all.iter().map(|p| p.pity).collect();
    // A 5-star does not reset the 4-star count.
    assert_eq!(pity, [1, 2, 1, 4, 1, 4, 1]);
    assert_eq!((pulls.since_five, pulls.since_four), (3, 1));
    assert_eq!(pulls.average(), Some(4.0));
    assert_eq!(history.pulls(Banner::Weapon).since_five, 1);
}

#[test]
fn keeps_an_imported_pity_higher_than_what_is_known() {
    let mut history = History::default();
    history.merge(vec![Wish {
        pity: Some(76),
        ..real(1, 5)
    }]);
    assert_eq!(history.pulls(Banner::Character).all[0].pity, 76);
}

#[test]
fn follows_the_fifty_fifties() {
    const VENTI: u64 = 10000022;
    const DILUC: u64 = 10000016;
    let first: NaiveDateTime = "2020-10-01T12:00:00".parse().unwrap();
    let five = |(minute, item)| Wish {
        item,
        time: first + chrono::TimeDelta::minutes(minute),
        ..real(minute, 5)
    };
    let items = [VENTI, VENTI, DILUC, VENTI, VENTI, 0, VENTI, DILUC];
    let mut history = History::default();
    history.merge((0..).zip(items).map(five).collect());
    let pulls = history.pulls(Banner::Character);
    let luck: Vec<_> = pulls.all.iter().map(|p| p.luck).collect();
    let expected = [
        // Nothing tells whether the first one was guaranteed.
        None,
        Some(Luck::Won),
        Some(Luck::Lost),
        Some(Luck::Guaranteed),
        Some(Luck::Won),
        // Unknown item: the next one cannot be told either.
        None,
        None,
        Some(Luck::Lost),
    ];
    assert_eq!(luck, expected);
    assert_eq!(pulls.odds(), (2, 4));
}

#[test]
fn counts_the_losses_in_a_row_for_radiance() {
    const DILUC: u64 = 10000016;
    // Featured from the start of 5.0, on 2024-08-28.
    const MUALANI: u64 = 10000102;
    let fives = |first: &str, items: &[u64]| {
        let first: NaiveDateTime = first.parse().unwrap();
        let five = |(minute, item): (i64, &u64)| Wish {
            item: *item,
            time: first + TimeDelta::minutes(minute),
            ..real(minute, 5)
        };
        let mut history = History::default();
        history.merge((0..).zip(items).map(five).collect());
        history
    };
    let count = |first: &str, items: &[u64]| {
        let radiance = fives(first, items).radiance();
        radiance.map(|r| (r.losses, r.at_least))
    };
    let since = |items: &[u64]| count("2024-09-01T12:00:00", items);
    assert_eq!(since(&[]), None);
    // Nothing tells what came before.
    assert_eq!(since(&[DILUC]), Some((1, true)));
    assert_eq!(since(&[MUALANI, MUALANI]), Some((0, false)));
    assert_eq!(since(&[MUALANI, MUALANI, DILUC]), Some((1, false)));
    // The guaranteed one changes nothing.
    let lost = [DILUC, MUALANI];
    assert_eq!(since(&lost.repeat(2)), Some((2, true)));
    assert_eq!(since(&lost.repeat(3)), Some((3, false)));
    let won = [&lost.repeat(3)[..], &[MUALANI]].concat();
    assert_eq!(since(&won), Some((0, false)));
    let luck = |items: &[u64]| {
        let history = fives("2024-09-01T12:00:00", items);
        let pulls = history.pulls(Banner::Character);
        (pulls.all.last().and_then(|p| p.luck), pulls.odds())
    };
    assert_eq!(luck(&won), (Some(Luck::Radiance), (1, 4)));
    // One that came earlier cannot be told from a win.
    let early = [&lost.repeat(2)[..], &[MUALANI]].concat();
    assert_eq!(luck(&early), (Some(Luck::Won), (1, 3)));
    // Won by it, the count starts again.
    let twice = [&won[..], &[MUALANI]].concat();
    assert_eq!(luck(&twice), (Some(Luck::Won), (2, 5)));
    // Impossible, so one was missing.
    assert_eq!(since(&lost.repeat(4)), Some((1, true)));
    assert_eq!(since(&[DILUC, 0]), Some((0, true)));
    // Losses from before the rule do not count.
    assert_eq!(count("2020-10-01T12:00:00", &lost), None);
}

#[test]
fn shows_all_banners_by_date_with_their_own_pity() {
    let mut history = History::default();
    let weapon = |minute| Wish {
        gacha: 302,
        ..real(minute, 3)
    };
    history.merge(vec![
        real(1, 3),
        weapon(2),
        real(3, 5),
        weapon(4),
        real(5, 4),
    ]);
    let pulls = history.all_pulls();
    let times: Vec<_> = pulls.all.iter().map(|p| p.wish.time).collect();
    assert_eq!(times, [1, 2, 3, 4, 5].map(at));
    assert_eq!(pulls.all[2].pity, 2);
}

#[test]
fn merging_twice_adds_nothing() {
    let mut history = History::default();
    let wishes = vec![real(1, 3), real(2, 4), real(3, 3)];
    assert_eq!(history.merge(wishes[1..].to_vec()), 2);
    assert_eq!(history.merge(wishes.clone()), 1);
    assert_eq!(history.merge(wishes.clone()), 0);
    assert_eq!(history.wishes, wishes);
    assert_eq!(history.newest(Banner::Character), Some(wishes[2].id));
}

#[test]
fn wishes_without_an_id_only_fill_the_gaps() {
    let mut history = History::default();
    history.merge(vec![real(10, 3), real(11, 3)]);
    // The last one is the game's first record under another ID.
    let mut old = vec![wish(0, 1, 3), wish(0, 1, 4), wish(0, 10, 3)];
    number(&mut old);
    assert_eq!(history.merge(old.clone()), 2);
    assert_eq!(history.merge(old), 0);
    // Another tracker, going further back.
    let mut older = vec![wish(0, 0, 3), wish(7, 1, 3)];
    number(&mut older);
    assert_eq!(history.merge(older), 1);
    assert_eq!(history.wishes.len(), 5);
    // The game's records replace made-up ones.
    assert_eq!(history.merge(vec![real(1, 3)]), 0);
    let times: Vec<_> = history.wishes.iter().map(|w| w.time).collect();
    assert_eq!(times, [at(0), at(1), at(10), at(11)]);
}

/// A result as the game sends it, reduced to what is read.
fn result(items: &[u64]) -> Vec<u8> {
    let varint = |mut n: u64| {
        let mut out = Vec::new();
        while n > 0x7f {
            out.push(n as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
        out
    };
    let bytes = |field: u64, content: Vec<u8>| {
        [
            varint(field << 3 | 2),
            varint(content.len() as u64),
            content,
        ]
        .concat()
    };
    let mut message = [varint(15 << 3), varint(301)].concat();
    for item in items {
        let item = [varint(1 << 3), varint(*item)].concat();
        message.extend(bytes(13, bytes(15, item)));
    }
    message
}

const RESULT: u16 = 24736;

const LAYLA: u64 = 10000074;

#[test]
fn reads_the_wishes_being_made() {
    let at = 1_700_000_000_900;
    let made_by = |uid| made(at, RESULT, &result(&[1074, 11301]), uid);
    let wishes = made_by(700_000_001);
    let items: Vec<_> = wishes.iter().map(|w| (w.item, w.stars, w.gacha)).collect();
    assert_eq!(items, [(LAYLA, 4, 301), (11301, 3, 301)]);
    // On the server's clock, to the second.
    assert_eq!(wishes[0].time, self::at(60));
    assert_eq!(made_by(800_000_001)[0].time, self::at(8 * 60));
    assert!(made(at, RESULT, &result(&[1074, 99]), 1).is_empty());
    assert!(made(at, RESULT + 1, &result(&[1074]), 1).is_empty());
}

#[test]
fn reads_the_wish_of_a_recent_character() {
    let wishes = made(0, RESULT, &result(&[4149, 4148, 11301]), 1);
    let items: Vec<_> = wishes.iter().map(|w| (w.item, w.stars)).collect();
    assert_eq!(items, [(10000149, 5), (10000148, 4), (11301, 3)]);
    // A constellation, not a character.
    assert_eq!(item_id(1174), 1174);
}

#[test]
fn keeps_what_the_game_says_of_radiance() {
    const ANASTASYA: u64 = 10000149;
    let items = [4149, 11301];
    // Field 400 = 1.
    let played = [result(&items), vec![0x80, 0x19, 1]].concat();
    let told = |message: &[u8]| {
        let wishes = made(0, RESULT, message, 700_000_001);
        wishes.iter().map(|w| w.radiance).collect::<Vec<_>>()
    };
    assert_eq!(told(&played), [Some(true), None]);
    assert_eq!(told(&result(&items)), [Some(false), None]);

    // The game's record does not have it: it comes from the live wish.
    let mut history = History::default();
    history.add_live(made(1_699_996_400_000, RESULT, &played, 700_000_001));
    let record = Wish {
        item: ANASTASYA,
        ..real(0, 5)
    };
    history.merge(vec![record.clone()]);
    history.merge(vec![record]);
    let five = history.wishes.iter().find(|w| w.item == ANASTASYA).unwrap();
    assert_eq!((five.live, five.radiance), (false, Some(true)));
}

#[test]
fn records_take_the_place_of_live_wishes() {
    let live = |minute: i64, items: &[u64]| {
        let at = (1_700_000_000 - 3600 + minute * 60) * 1000;
        made(at, RESULT, &result(items), 700_000_001)
    };
    let mut history = History::default();
    history.merge(vec![real(6, 3)]);
    history.add_live(live(10, &[11301, 11301, 1074]));
    history.add_live(live(11, &[11301]));
    assert_eq!(history.wishes.len(), 5);
    assert_eq!(history.newest(Banner::Character), Some(real(6, 3).id));
    // An older file changes nothing.
    history.merge(vec![real(1, 3)]);
    assert_eq!(history.wishes.len(), 6);
    // The game's history is late: it does not have the last wish yet.
    let mut records: Vec<Wish> = (0..3).map(|i| real(10, 3 + i / 2)).collect();
    for (record, i) in records.iter_mut().zip(100..) {
        record.id += i;
    }
    records[2].item = LAYLA;
    assert_eq!(history.merge(records), 0);
    let live_ones = |history: &History| history.wishes.iter().filter(|w| w.live).count();
    assert_eq!((history.wishes.len(), live_ones(&history)), (6, 1));
    // Reading again changes nothing, then the last record arrives.
    history.merge(vec![real(6, 3)]);
    assert_eq!(live_ones(&history), 1);
    history.merge(vec![real(11, 3)]);
    assert_eq!((history.wishes.len(), live_ones(&history)), (6, 0));
}

#[test]
fn nothing_is_counted_twice_hours_later() {
    let mut history = History::default();
    let ten = [
        14302, 15304, 14304, 11301, 15304, 13303, 11302, 14304, 1074, 11301,
    ];
    let start = 1_700_000_000 - 3600;
    // A single wish, then a ten-pull: the character comes back in both.
    for (second, items) in [(0, &[1074][..]), (42, &ten[..])] {
        let at = (start + second) * 1000;
        history.add_live(made(at, RESULT, &result(items), 700_000_001));
    }
    assert_eq!(history.wishes.len(), 11);
    let items = |history: &History| {
        let mut items: Vec<u64> = history.wishes.iter().map(|w| w.item).collect();
        items.sort_unstable();
        items
    };
    let seen = items(&history);
    // The same from the game, a few seconds apart, in another order.
    let record = |id: u64, second: i64, item: u64| Wish {
        time: at(0) + TimeDelta::seconds(second),
        item: item_id(item),
        ..real(id as i64, wish_files::stars(item_id(item)).unwrap())
    };
    let mut records = vec![record(1, 3, 1074)];
    records.extend(
        (2..)
            .zip(ten.iter().rev())
            .map(|(id, item)| record(id, 45, *item)),
    );

    // From a file without the game's IDs, the live ones also give way.
    let mut file = records.clone();
    file.iter_mut().for_each(|w| w.id = 0);
    number(&mut file);
    let mut imported = history.clone();
    imported.merge(file);
    assert_eq!(items(&imported), seen);

    for _ in 0..2 {
        assert_eq!(history.merge(records.clone()), 0);
        assert_eq!(items(&history), seen);
        assert!(history.wishes.iter().all(|w| w.is_real() && !w.live));
    }
    imported.merge(records);
    assert_eq!(items(&imported), seen);
}

#[test]
fn reads_the_banners_on_offer() {
    let int = |field: u8, value: u16| [field << 3, value as u8 | 0x80, (value >> 7) as u8];
    let list = |codes: &[u16]| {
        let entries = codes.iter().zip(1..).flat_map(|(code, order)| {
            let entry = [&int(4, order)[..], &int(11, *code), b"\x4a\x04http"].concat();
            [vec![6 << 3 | 2, entry.len() as u8], entry].concat()
        });
        int(2, 301).into_iter().chain(entries).collect::<Vec<_>>()
    };
    let read = |list: &[u8]| offered(Message::new(list).unwrap());
    assert_eq!(read(&[]), None);
    assert_eq!(read(&list(&[301, 302])), None, "not understood");
    let usual = read(&list(&[301, 400, 302, 200])).unwrap();
    assert!(!usual.contains(&Banner::Chronicled));
    // With one that Aaru does not know.
    let more = read(&list(&[301, 500, 302, 999, 200])).unwrap();
    assert!(more.contains(&Banner::Chronicled) && more.len() == 4);
}

#[test]
fn counts_the_wishes_after_a_five_star_in_a_ten_pull() {
    let mut history = History {
        timezone: 1,
        ..History::default()
    };
    let mut items = [11301; 10];
    let mut wish = |at, items: &[u64]| {
        history.add_live(made(at, RESULT, &result(items), 700_000_001));
        history.pulls(Banner::Character).since_five
    };
    let start = 1_700_000_000_000;
    assert_eq!(wish(start, &items), 10);
    items[3] = 1002;
    assert_eq!(wish(start + 60_000, &items), 6);
    assert_eq!(wish(start + 90_000, &[11301]), 7);
    items = [11301; 10];
    items[9] = 1002;
    assert_eq!(wish(start + 120_000, &items), 0);
}

#[test]
fn survives_the_disk_and_sets_a_damaged_file_aside() {
    let folder = std::env::temp_dir().join(format!("wishes-{}", std::process::id()));
    let path = folder.join("wishes.json");
    assert_eq!(History::load(&path).unwrap(), History::default());
    let mut history = History::default();
    history.merge(vec![real(1, 5)]);
    history.save(&path).unwrap();
    assert_eq!(History::load(&path).unwrap(), history);
    fs::write(&path, "{").unwrap();
    assert_eq!(History::load(&path).unwrap(), History::default());
    assert!(folder.join("wishes.damaged.json").exists());
    fs::remove_dir_all(&folder).unwrap();
}
