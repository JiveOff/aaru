use std::collections::{BTreeMap, HashMap};

use super::*;
use crate::account::materials::Kind;

const AYAKA: u64 = 10000002;

const MISTSPLITTER: u64 = 11509;

// Ayaka's boss, her talent books from the lowest rank, and a crown.
const PERPETUAL_HEART: u64 = 113023;

const BOOKS: [u64; 3] = [104323, 104324, 104325];

const CROWN: u64 = 104319;

const HERO: u64 = 104003;

/// A new character and her weapon, with this in the bag.
fn roster(level: u32, ascension: u32, talents: [u32; 3], mora: u64, bag: &[(u64, u64)]) -> Roster {
    let stacks: HashMap<String, serde_json::Value> = bag
        .iter()
        .enumerate()
        .map(|(i, (id, count))| {
            let stack = serde_json::json!({"id": id, "count": count});
            (i.to_string(), stack)
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "characters": [{
            "avatar": AYAKA, "guid": 1, "level": level, "ascension": ascension,
            "constellations": 0, "friendship": 1, "depot": 201, "talents": talents,
            "base_talents": talents, "stats": {}, "equipped": [900],
        }],
        "items": {"900": {"Weapon": {
            "id": MISTSPLITTER, "level": 1, "ascension": 0, "refinement": 1,
        }}},
        "stacks": stacks,
        "wallet": {"202": mora},
    }))
    .unwrap()
}

fn goal(level: u32, talents: [u32; 3]) -> Goal {
    Goal {
        avatar: AYAKA,
        level,
        depot: 201,
        talents,
        weapon: None,
    }
}

fn need(plan: &Plan, item: u64) -> (u64, u64, u64) {
    let need = plan.needs.iter().find(|n| n.item == item);
    need.map_or((0, 0, 0), |n| (n.needed, n.owned, n.crafted))
}

#[test]
fn everything_from_the_start() {
    let roster = roster(1, 0, [1; 3], 0, &[]);
    let plans = plan(&[goal(90, [10; 3])], &roster, &Prices::new());
    let plan = &plans[0];
    // Levels, ascensions, talents.
    let mora = 8_362_650 / 5 + 420_000 + 3 * 1_652_500;
    assert_eq!(need(plan, MORA), (mora, 0, 0));
    assert_eq!(need(plan, HERO), (419, 0, 0));
    assert_eq!(need(plan, PERPETUAL_HEART), (46, 0, 0));
    assert_eq!(BOOKS.map(|b| need(plan, b).0), [9, 63, 114]);
    assert_eq!(need(plan, CROWN), (3, 0, 0));
    assert_eq!(plan.needs[0].item, MORA);
    assert!(!plan.ready() && !plan.reached());

    let wanted = Goal {
        weapon: Some(WeaponGoal {
            guid: 900,
            level: 90,
        }),
        ..goal(1, [1; 3])
    };
    let plans = super::plan(&[wanted], &roster, &Prices::new());
    // Levels, then ascensions.
    assert_eq!(need(&plans[0], 104013), (907, 0, 0));
    assert_eq!(need(&plans[0], MORA).0, 906_445 + 225_000);
}

#[test]
fn a_character_still_unknown_costs_as_much_as_the_others() {
    let own = |items: &[(u64, u64)]| items.iter().copied().collect::<BTreeMap<_, _>>();
    let ascensions = [
        (
            Kind::Gems,
            own(&[(104121, 1), (104122, 9), (104123, 9), (104124, 6)]),
        ),
        (Kind::Specialties, own(&[(900001, 168)])),
        (Kind::Bosses, own(&[(900002, 46)])),
        (
            Kind::Enemies,
            own(&[(112011, 18), (112012, 30), (112013, 36)]),
        ),
    ];
    let mut talents = [
        (
            Kind::Talents,
            own(&[(104313, 9), (104314, 63), (104315, 114)]),
        ),
        (
            Kind::Enemies,
            own(&[(112011, 18), (112012, 66), (112013, 93)]),
        ),
        (Kind::WeeklyBosses, own(&[(900003, 18)])),
        (Kind::Precious, own(&[(CROWN, 3)])),
    ];
    let price = Price::new(&ascensions, &talents).unwrap();
    assert_eq!(price.kind(900003), Some(Kind::WeeklyBosses));
    let prices = Prices::from([(19999999, price)]);
    let empty = roster(1, 0, [1; 3], 0, &[(104313, 4)]);
    let wanted = |level, talents| Goal {
        avatar: 19999999,
        depot: Character::newcomer(19999999).depot,
        ..goal(level, talents)
    };
    let plans = plan(&[wanted(90, [10; 3])], &empty, &prices);
    let all = &plans[0];
    assert_eq!(need(all, MORA).0, 8_362_650 / 5 + 420_000 + 3 * 1_652_500);
    assert_eq!(need(all, HERO).0, 419);
    assert_eq!(need(all, 900002), (46, 0, 0));
    assert_eq!(need(all, 112013).0, 36 + 93);
    assert_eq!(need(all, 104313), (9, 4, 0));
    // In the order of the inventory, new items included.
    let place = |item| all.needs.iter().position(|n| n.item == item).unwrap();
    assert!(place(104124) < place(900002) && place(900002) < place(900003));
    assert!(place(900003) < place(900001) && place(900001) < place(112011));

    // Part of the way, and talents that call for ascensions.
    let some = &plan(&[wanted(20, [2, 1, 1])], &empty, &prices)[0];
    assert_eq!((need(some, 104313).0, need(some, 900002).0), (3, 2));
    assert_eq!(wanted(20, [2, 1, 1]).least_level(), 40);
    // Without its price, nothing can be said.
    assert!(plan(&[wanted(90, [10; 3])], &empty, &Prices::new())[0].reached());

    talents[2].1 = own(&[(900003, 12)]);
    assert!(Price::new(&ascensions, &talents).is_none());
}

#[test]
fn only_what_is_left() {
    let roster = roster(80, 6, [10, 8, 1], 0, &[]);
    assert!(plan(&[goal(80, [10, 8, 1])], &roster, &Prices::new())[0].reached());
    // Lower than now.
    assert!(plan(&[goal(20, [1; 3])], &roster, &Prices::new())[0].reached());
    let plans = plan(&[goal(80, [10, 9, 1])], &roster, &Prices::new());
    assert_eq!(need(&plans[0], BOOKS[2]), (12, 0, 0));
    assert_eq!(need(&plans[0], MORA).0, 450_000);
    assert_eq!(need(&plans[0], HERO).0, 0);
    // Unknown to the player.
    let other = Goal {
        avatar: 1,
        ..goal(90, [10; 3])
    };
    assert!(plan(&[other], &roster, &Prices::new())[0].reached());
}

#[test]
fn talents_raise_the_level_they_need() {
    let roster = roster(1, 0, [1; 3], 0, &[]);
    let wanted = goal(20, [1, 2, 1]);
    assert_eq!(wanted.least_level(), 40);
    let plans = plan(&[wanted], &roster, &Prices::new());
    // Two ascensions.
    assert_eq!(need(&plans[0], PERPETUAL_HEART).0, 2);
    assert_eq!(goal(90, [1; 3]).least_level(), 1);
    assert_eq!(goal(1, [10, 1, 1]).least_level(), 80);
}

#[test]
fn crafts_from_the_lower_ranks() {
    // Talent 8 to 9 takes 12 of the best books, here from 10, 4 and 7.
    let bag = [(BOOKS[2], 10), (BOOKS[1], 4), (BOOKS[0], 7)];
    // 2 of them take 6 of the rank below, 2 of those made from 6 of the lowest.
    let mora = 450_000 + 2 * 550 + 2 * 175;
    let roster = roster(90, 6, [8, 1, 1], mora, &bag);
    let plans = plan(&[goal(90, [9, 1, 1])], &roster, &Prices::new());
    assert_eq!(need(&plans[0], BOOKS[2]), (12, 10, 2));
    assert_eq!(need(&plans[0], MORA), (mora, mora, 0));
    assert!(
        plans[0]
            .missing()
            .all(|n| !BOOKS.contains(&n.item) && n.item != MORA)
    );
}

#[test]
fn goals_share_the_bag_in_order() {
    let roster = roster(90, 6, [8, 8, 1], 500_000, &[(BOOKS[2], 13), (HERO, 3)]);
    let goals = [goal(90, [9, 1, 1]), goal(90, [1, 9, 1])];
    let plans = plan(&goals, &roster, &Prices::new());
    assert_eq!(need(&plans[0], BOOKS[2]), (12, 12, 0));
    assert_eq!(need(&plans[1], BOOKS[2]), (12, 1, 0));
    assert_eq!(need(&plans[1], MORA), (450_000, 50_000, 0));
}

#[test]
fn counts_every_kind_of_book() {
    let mut bag = Bag {
        mora: 0,
        items: BTreeMap::from([(HERO, 2), (104002, 3), (104001, 1)]),
    };
    // 2 large, 1 medium, then the small one for the last 500.
    assert_eq!(bag.learn(&TABLE.books.character, 45_500), 46_000);
    assert_eq!(
        bag.items,
        BTreeMap::from([(HERO, 0), (104002, 2), (104001, 0)])
    );
    // Not enough for all of it.
    assert_eq!(bag.learn(&TABLE.books.character, 45_500), 10_000);
    assert_eq!(bag.learn(&TABLE.books.character, 45_500), 0);
}

#[test]
fn starts_one_step_above() {
    let roster = roster(80, 5, [6, 9, 1], 0, &[]);
    let character = roster.character(AYAKA).unwrap();
    let goal = Goal::new(&roster, character);
    assert_eq!((goal.level, goal.talents), (90, [6, 9, 1]));
    assert_eq!(goal.weapon.map(|w| w.level), Some(1));
    assert_eq!(weapon_cap(MISTSPLITTER), Some(90));
    assert_eq!(weapon_cap(11101), Some(70));
    // The Exaiphanes Blade has no known price.
    assert_eq!(weapon_cap(11521), None);
    assert!(can_raise(AYAKA) && !can_raise(10000117));
}
