//! The enemies that the player beat, until they come back. They do so by camp: a group of the
//! game, whose enemies come and go together.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::account::gear;
use crate::map::harvest::{all_gone, pair};
use crate::map::world::Enemy;
use crate::map::{Map, Place};
use crate::wishes::server_time;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// How long a camp without an elite takes to come back.
const SMALL: i64 = 12 * HOUR;
/// On the server's clock, when the others do.
const MORNING: i64 = 4 * HOUR;

/// The kinds of enemies of the official map, and the numbers that theirs start with: four
/// digits, or six when they share them with another kind. Without the bosses, back at once, nor the
/// Unusual Hilichurl, which has its own rule: see `wanderer`.
#[rustfmt::skip]
const KINDS: [(u64, &[u64]); 54] = [
    (24, &[2201]), (25, &[2302]), (26, &[2303, 2304]), (27, &[240_101]), (28, &[240_102]),
    (47, &[2601]), (49, &[2603]), (53, &[210_204, 210_205, 210_208]), (54, &[2301]),
    (55, &[210_101, 210_102, 210_103, 210_106, 210_107, 210_112, 210_113, 210_114, 210_116]),
    (56, &[210_104, 210_105, 210_109, 210_110]), (57, &[2103]),
    (58, &[2501, 2502, 2503, 2504, 2506, 2507]), (59, &[2001]),
    (149, &[210_201, 210_202, 210_203, 210_206, 210_207]), (150, &[240_103]), (169, &[2604]),
    (209, &[2508, 2510]), (210, &[2305]),
    (214, &[260_506, 260_507, 260_508, 260_509, 260_510, 260_511]),
    (215, &[240_201, 240_202, 240_203, 240_204]), (221, &[2609, 2612]), (229, &[2006]),
    (257, &[2002]), (265, &[2204, 2205]), (337, &[2202]), (388, &[240_301, 240_302]),
    (389, &[2521, 2531, 2541]), (434, &[2404]), (454, &[2610]), (456, &[2104]),
    (493, &[2615, 2616]), (494, &[2406]), (495, &[200_510, 200_511, 200_514, 200_515]),
    (496, &[2211]), (541, &[2306]), (563, &[261_902]), (585, &[261_402]),
    (603, &[2620, 2621, 2622, 2623, 2624, 2625]), (604, &[2626]), (605, &[240_901]),
    (606, &[2550, 2551]), (607, &[262_701, 262_702]), (612, &[2212]), (669, &[2629]),
    (736, &[263_001, 263_002, 263_003, 263_004]),
    (737, &[200_801, 200_802, 200_803, 200_804, 200_805, 200_806, 200_807]), (738, &[2308]),
    (739, &[2307]), (740, &[2213]), (768, &[2214]), (809, &[241_101]),
    (843, &[251_310, 251_311, 251_312, 251_313, 251_314, 251_315, 251_316, 251_317]),
    (845, &[2631]),
];

/// With one of these, a camp comes back in the morning, the small ones with it.
const ELITES: [u64; 18] = [
    24, 25, 26, 27, 28, 49, 53, 149, 150, 169, 210, 214, 215, 257, 265, 337, 388, 434,
];

/// The others whose delay is known.
const SMALL_ONES: [u64; 12] = [47, 54, 55, 56, 57, 58, 59, 209, 221, 229, 389, 454];

fn kind_of(monster: u64) -> Option<u64> {
    let has = |numbers: &[u64]| {
        let mut numbers = numbers.iter();
        numbers.any(|number| [monster / 10_000, monster / 100].contains(number))
    };
    let kind = KINDS.iter().find(|(_, numbers)| has(numbers));
    kind.map(|(label, _)| *label)
}

/// Whether the points of this kind are enemies that can be followed.
pub fn is_followed(label: u64) -> bool {
    KINDS.iter().any(|(known, _)| *known == label)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Delay {
    Small,
    Morning,
    /// Maybe one, maybe the other: the first of both, not to miss any.
    Unknown,
}

impl Delay {
    fn of(monster: u64) -> Self {
        match kind_of(monster) {
            Some(kind) if ELITES.contains(&kind) => Self::Morning,
            Some(kind) if SMALL_ONES.contains(&kind) => Self::Small,
            _ => Self::Unknown,
        }
    }

    /// Of a camp with both. What is known of an elite wins, then the doubt.
    fn with(self, other: Self) -> Self {
        match (self, other) {
            (Self::Morning, _) | (_, Self::Morning) => Self::Morning,
            (Self::Small, Self::Small) => Self::Small,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Beaten {
    config: u64,
    monster: u64,
    at: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Camp {
    scene: u64,
    group: u64,
    delay: Delay,
    /// The first one beaten, in milliseconds.
    since: i64,
    /// Nobody was left in sight.
    over: bool,
    beaten: Vec<Beaten>,
}

impl Camp {
    fn is(&self, scene: u64, enemy: &Enemy) -> bool {
        (self.scene, self.group) == (scene, enemy.group)
    }

    fn back(&self, timezone: i32) -> i64 {
        let small = self.since + SMALL;
        let clock = server_time(self.since, timezone);
        let clock = clock.map_or(0, |time| time.and_utc().timestamp_millis());
        let morning = self.since + DAY - (clock - MORNING).rem_euclid(DAY);
        match self.delay {
            Delay::Small => small,
            Delay::Morning => morning,
            Delay::Unknown => small.min(morning),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Camps(Vec<Camp>);

impl Camps {
    /// What was saved about the account, now that it is known.
    pub fn complete(&mut self, saved: Self, now: i64, timezone: i32) {
        let new = |camp: &Camp| {
            let mut known = self.0.iter();
            !known.any(|known| (known.scene, known.group) == (camp.scene, camp.group))
        };
        let saved: Vec<_> = saved.0.into_iter().filter(new).collect();
        self.0.extend(saved);
        self.0.retain(|camp| now < camp.back(timezone));
    }

    /// `around`: the enemies still alive. True if that changed anything.
    pub fn beat<'a>(
        &mut self,
        (now, timezone): (i64, i32),
        scene: u64,
        enemy: Enemy,
        around: impl Iterator<Item = &'a Enemy>,
    ) -> bool {
        if enemy.group == 0 || kind_of(enemy.monster).is_none() {
            return false;
        }
        self.0.retain(|camp| now < camp.back(timezone));
        let place = self.0.iter().position(|camp| camp.is(scene, &enemy));
        let place = place.unwrap_or_else(|| {
            self.0.push(Camp {
                scene,
                group: enemy.group,
                delay: Delay::of(enemy.monster),
                since: now,
                over: false,
                beaten: Vec::new(),
            });
            self.0.len() - 1
        });
        let camp = &mut self.0[place];
        camp.delay = camp.delay.with(Delay::of(enemy.monster));
        camp.over = true;
        for left in around.filter(|left| left.group == enemy.group) {
            camp.over = false;
            camp.delay = camp.delay.with(Delay::of(left.monster));
        }
        camp.beaten.retain(|known| known.config != enemy.config);
        camp.beaten.push(Beaten {
            config: enemy.config,
            monster: enemy.monster,
            at: enemy.at,
        });
        true
    }

    /// An enemy came into sight: it is back, or its camp is not over.
    pub fn appeared(&mut self, scene: u64, enemy: &Enemy) -> bool {
        let Some(place) = self.0.iter().position(|camp| camp.is(scene, enemy)) else {
            return false;
        };
        let camp = &mut self.0[place];
        let before = (camp.over, camp.beaten.len());
        camp.over = false;
        camp.beaten.retain(|known| known.config != enemy.config);
        let changed = before != (camp.over, camp.beaten.len());
        if camp.beaten.is_empty() {
            self.0.swap_remove(place);
        }
        changed
    }

    /// The points of this kind whose camp is not back, with when it should be.
    pub fn points(
        &self,
        map: &Map,
        label: u64,
        points: &[Place],
        (now, timezone): (i64, i32),
    ) -> Vec<(u64, i64)> {
        let is_one = |monster| kind_of(monster) == Some(label);
        let mut all = Vec::new();
        for camp in self.gone(map, (now, timezone)) {
            let found = camp.places(map, is_one);
            if !found.is_empty() {
                let back = camp.back(timezone);
                all.extend(pair(map, &found, points).into_iter().map(|id| (id, back)));
            }
        }
        all
    }

    /// The same for the stops of a player's route: the enemy, and how many of it at each.
    pub fn stops(
        &self,
        map: &Map,
        stops: &[(Place, u64, usize)],
        clock: (i64, i32),
    ) -> HashSet<u64> {
        let gone: Vec<_> = self.gone(map, clock).collect();
        all_gone(stops, |monster, stops| {
            // One kind has several numbers in the game, with the same icon.
            let icon = gear::monster_icon(monster);
            let is_one =
                |other| monster == other || icon.is_some() && icon == gear::monster_icon(other);
            let found = gone.iter().flat_map(|camp| camp.places(map, is_one));
            pair(map, &found.collect::<Vec<_>>(), stops)
        })
    }

    fn gone(&self, map: &Map, (now, timezone): (i64, i32)) -> impl Iterator<Item = &Camp> {
        let scene = map.scene;
        let camps = self.0.iter();
        camps.filter(move |camp| camp.over && camp.scene == scene && now < camp.back(timezone))
    }
}

impl Camp {
    fn places(&self, map: &Map, is_one: impl Fn(u64) -> bool) -> Vec<[f32; 2]> {
        let beaten = self.beaten.iter().filter(|beaten| is_one(beaten.monster));
        beaten.map(|beaten| map.place(beaten.at)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MAPS;

    const SLIME: u64 = 20_010_801;
    const HILICHURL: u64 = 21_010_101;
    const MITACHURL: u64 = 21_020_101;
    /// 2027-01-02, 18:00 in Europe.
    const EVENING: i64 = 1_798_909_200_000;
    const CLOCK: (i64, i32) = (EVENING, 1);

    fn enemy(monster: u64, config: u64, north: f32) -> Enemy {
        Enemy {
            monster,
            at: [1000. + north, 200., 1000.],
            group: 7,
            config,
        }
    }

    fn point(id: u64, north: f32) -> Place {
        let at = MAPS[0].place([1000. + north, 200., 1000.]);
        Place { id, at, floor: 0 }
    }

    fn gone(camps: &Camps, label: u64, now: i64) -> Vec<(u64, i64)> {
        let points = [point(1, 5.), point(2, 500.)];
        camps.points(&MAPS[0], label, &points, (now, 1))
    }

    #[test]
    fn every_kind_is_known_once() {
        let mut labels: Vec<_> = KINDS.iter().map(|(label, _)| *label).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), KINDS.len());
        let known = ELITES.iter().chain(&SMALL_ONES);
        assert!(known.into_iter().all(|label| is_followed(*label)));
        assert_eq!(kind_of(21_010_401), Some(56));
        // The Electro Hypostasis.
        assert_eq!(kind_of(20_040_101), None);
    }

    #[test]
    fn a_small_camp_is_back_after_half_a_day() {
        let mut camps = Camps::default();
        let (first, last) = (enemy(SLIME, 1, 0.), enemy(SLIME, 2, 10.));
        assert!(camps.beat(CLOCK, 3, first, [last].iter()));
        assert!(gone(&camps, 59, EVENING).is_empty());
        assert!(camps.beat((EVENING + 1000, 1), 3, last, [].iter()));
        let back = EVENING + SMALL;
        assert_eq!(gone(&camps, 59, EVENING + 1000), [(1, back)]);
        assert!(gone(&camps, 55, EVENING + 1000).is_empty());
        assert!(gone(&camps, 59, back).is_empty());
    }

    #[test]
    fn a_camp_with_an_elite_is_back_in_the_morning() {
        let mut camps = Camps::default();
        let (small, big) = (enemy(HILICHURL, 1, 0.), enemy(MITACHURL, 2, 10.));
        camps.beat(CLOCK, 3, big, [small].iter());
        camps.beat(CLOCK, 3, small, [].iter());
        let morning = EVENING + 10 * HOUR;
        assert_eq!(gone(&camps, 55, EVENING), [(1, morning)]);
        assert_eq!(gone(&camps, 149, EVENING), [(1, morning)]);
        // Right at four: the next day.
        let mut camps = Camps::default();
        camps.beat((morning, 1), 3, big, [].iter());
        assert_eq!(gone(&camps, 149, morning), [(1, morning + DAY)]);
    }

    #[test]
    fn an_enemy_seen_again_is_back() {
        let mut camps = Camps::default();
        let all = [enemy(SLIME, 1, 0.), enemy(SLIME, 2, 10.)];
        camps.beat(CLOCK, 3, all[0], all[1..].iter());
        camps.beat(CLOCK, 3, all[1], [].iter());
        assert!(!camps.appeared(5, &all[0]));
        assert!(camps.appeared(3, &all[0]));
        assert!(gone(&camps, 59, EVENING).is_empty());
        assert!(camps.appeared(3, &all[1]));
        assert_eq!(camps, Camps::default());
    }

    #[test]
    fn a_stop_with_several_needs_them_all() {
        let mut camps = Camps::default();
        camps.beat(CLOCK, 3, enemy(SLIME, 1, 0.), [].iter());
        let stops = |count| [(point(1, 5.), SLIME, count), (point(2, 500.), SLIME, 1)];
        assert_eq!(camps.stops(&MAPS[0], &stops(1), CLOCK), [1].into());
        assert!(camps.stops(&MAPS[0], &stops(2), CLOCK).is_empty());
    }
}
