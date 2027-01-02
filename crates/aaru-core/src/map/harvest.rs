//! What the player has gathered or mined, until it grows back, even without a route.
//!
//! Two signs tell it. The game takes a plant away as picked up: 18 of 18 on recordings. For an
//! ore, never seen on one, something to gather goes away beside the player, then the bag gets
//! more of it.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::map::routes;
use crate::map::world::{Gather, Player};
use crate::map::{Map, Place};

/// How far a point of the site, placed by hand, can be from what grows there.
pub const SAME: f32 = 30.;
/// In metres: farther than this from the player, it only went out of sight.
const BESIDE: f32 = 30.;
/// From the last blow on an ore to its pieces in the bag, in milliseconds.
const PICKING: i64 = 15_000;
const HOUR: i64 = 3_600_000;

/// What the game announced on recordings, among what a route can be made for: 13 recordings,
/// 2026-12-29. Come back beside a place, it announced each of these again.
#[rustfmt::skip]
const SEEN: [u64; 28] = [
    100_021, 100_022, 100_023, 100_024, 100_027, 100_028, 100_030, 100_034, 100_055, 100_056,
    100_057, 100_058, 101_001, 101_002, 101_003, 101_004, 101_010, 101_213, 101_220, 101_223,
    101_224, 101_232, 101_233, 101_235, 101_236, 101_238, 101_252, 101_263,
];
/// Withering Purpurbloom: 6 of them were not announced again, nobody knows why.
const UNSURE: u64 = 101_253;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Taken {
    item: u64,
    scene: u64,
    at: [f32; 3],
    /// In milliseconds.
    when: i64,
}

impl Taken {
    fn is_growing(&self, now: i64) -> bool {
        now - self.when < hours(self.item) * HOUR
    }
}

/// How long it takes to come back, once gathered. From the Genshin Impact Wiki, which gives 46
/// or 48 hours for the specialties depending on the page: the shortest, not to miss any.
/// Players also report that ores come back at midnight of the server, maybe earlier than this.
fn hours(item: u64) -> i64 {
    match item {
        // Iron.
        101_001 => 24,
        // Crystal, magical crystal, amethyst.
        101_003 | 101_004 | 101_006 => 72,
        // The other ores.
        101_002 | 101_005 | 101_008..=101_010 => 48,
        _ => 46,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Harvest {
    taken: Vec<Taken>,
    /// What the game has announced around the player at least once: where one of these is not
    /// announced, there is none.
    announced: BTreeSet<u64>,
    #[serde(skip)]
    owned: Option<BTreeMap<u64, u64>>,
    /// Went away beside the player, not as picked up: mined, maybe.
    #[serde(skip)]
    gone: Vec<Taken>,
}

impl Harvest {
    /// What was saved about the account, now that it is known. What has grown back since is
    /// forgotten: it leaves the disk with the next save.
    pub fn complete(&mut self, saved: Self, now: i64) {
        self.taken.extend(saved.taken);
        self.taken.retain(|taken| taken.is_growing(now));
        self.announced.extend(saved.announced);
    }

    pub fn is_announced(&self, item: u64) -> bool {
        item != UNSURE && (SEEN.contains(&item) || self.announced.contains(&item))
    }

    /// Something to gather came into sight: it is there again. True if that changed anything.
    pub fn appeared(&mut self, scene: u64, what: Gather) -> bool {
        if !routes::is_gathered(what.item) {
            return false;
        }
        let before = self.taken.len();
        self.taken.retain(|taken| {
            (taken.item, taken.scene) != (what.item, scene) || away(taken.at, what.at) > 1.
        });
        self.announced.insert(what.item) | (self.taken.len() != before)
    }

    /// The game took it away as picked up.
    pub fn picked(&mut self, now: i64, scene: u64, what: Gather) -> bool {
        let known = routes::is_gathered(what.item);
        if known {
            self.take(Taken {
                item: what.item,
                scene,
                at: what.at,
                when: now,
            });
        }
        known
    }

    /// It is not there any more, for another reason.
    pub fn vanished(&mut self, now: i64, player: Option<Player>, what: Gather) {
        let beside = player.filter(|player| away(player.at, what.at) <= BESIDE);
        if let Some(player) = beside.filter(|_| routes::is_gathered(what.item)) {
            self.gone.push(Taken {
                item: what.item,
                scene: player.scene,
                at: what.at,
                when: now,
            });
        }
    }

    pub fn count(&mut self, now: i64, player: Option<Player>, owned: BTreeMap<u64, u64>) -> bool {
        self.gone.retain(|gone| now - gone.when <= PICKING);
        let before = self.owned.replace(owned);
        let (Some(before), Some(owned), Some(player)) = (before, &self.owned, player) else {
            return false;
        };
        let more = |item: &u64| owned.get(item) > before.get(item);
        let gone = self.gone.iter().enumerate();
        let gone = gone.filter(|(_, gone)| gone.scene == player.scene && more(&gone.item));
        let nearest =
            gone.min_by(|(_, a), (_, b)| away(a.at, player.at).total_cmp(&away(b.at, player.at)));
        let Some((mined, _)) = nearest else {
            return false;
        };
        let mined = self.gone.remove(mined);
        self.take(mined);
        true
    }

    fn take(&mut self, new: Taken) {
        self.taken.retain(|taken| taken.is_growing(new.when));
        self.taken.push(new);
    }

    /// The game was closed: what is in the bag will be sent again.
    pub fn leave(&mut self) {
        self.owned = None;
        self.gone.clear();
    }

    /// The points of a map where this item has not grown back.
    pub fn growing<'a>(
        &self,
        map: &Map,
        item: u64,
        stops: impl IntoIterator<Item = &'a Place>,
        now: i64,
    ) -> HashSet<u64> {
        let taken = self.taken.iter();
        let taken = taken.filter(|t| (t.item, t.scene) == (item, map.scene) && t.is_growing(now));
        let taken: Vec<_> = taken.map(|taken| map.place(taken.at)).collect();
        if taken.is_empty() {
            return HashSet::new();
        }
        pair(map, &taken, stops)
    }
}

impl Harvest {
    /// The same for the stops of a player's route: the item and how many of it at each.
    pub fn growing_at(&self, map: &Map, stops: &[(Place, u64, usize)], now: i64) -> HashSet<u64> {
        all_gone(stops, |item, stops| self.growing(map, item, stops, now))
    }
}

/// The stops where nothing is left. One with several is only over once all of them are gone.
/// `gone`: which ones are, among places with one thing each, all of the same kind.
pub(super) fn all_gone(
    stops: &[(Place, u64, usize)],
    gone: impl Fn(u64, &[Place]) -> HashSet<u64>,
) -> HashSet<u64> {
    let kinds: BTreeSet<_> = stops.iter().map(|(_, kind, _)| *kind).collect();
    let mut over = HashSet::new();
    for kind in kinds {
        let stops = stops.iter().filter(|stop| stop.1 == kind);
        // Each thing apart, with its place among them as its number.
        let each = stops.flat_map(|(stop, _, count)| std::iter::repeat_n(*stop, *count));
        let each: Vec<_> = each.collect();
        let numbered = each.iter().zip(0..).map(|(stop, id)| Place { id, ..*stop });
        let numbered: Vec<_> = numbered.collect();
        let gone = gone(kind, &numbered);
        let left = each.iter().zip(0..).filter(|(_, id)| !gone.contains(id));
        let left: HashSet<_> = left.map(|(stop, _)| stop.id).collect();
        let stops = each.iter().map(|stop| stop.id);
        over.extend(stops.filter(|id| !left.contains(id)));
    }
    over
}

/// The points that each of these belongs to: one each, the closest pairs first.
pub fn pair<'a>(
    map: &Map,
    found: &[[f32; 2]],
    stops: impl IntoIterator<Item = &'a Place>,
) -> HashSet<u64> {
    let mut pairs = Vec::new();
    for stop in stops {
        let near = found.iter().enumerate();
        let near = near.map(|(i, at)| (map.distance(*at, stop.at), i, stop.id));
        pairs.extend(near.filter(|(away, ..)| *away <= SAME));
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut used, mut paired) = (HashSet::new(), HashSet::new());
    for (_, i, stop) in pairs {
        if !used.contains(&i) && !paired.contains(&stop) {
            used.insert(i);
            paired.insert(stop);
        }
    }
    paired
}

fn away(a: [f32; 3], b: [f32; 3]) -> f32 {
    let [x, y, z] = [0, 1, 2].map(|axis| a[axis] - b[axis]);
    (x * x + y * y + z * z).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MAPS;

    const VALBERRY: u64 = 100_022;
    const IRON: u64 = 101_001;

    fn thing(item: u64, north: f32) -> Gather {
        Gather {
            item,
            at: [1000. + north, 200., 1000.],
        }
    }

    fn player(north: f32) -> Option<Player> {
        Some(Player {
            scene: 3,
            at: [1000. + north, 200., 1000.],
            facing: 0.,
        })
    }

    fn place(id: u64, north: f32) -> Place {
        Place {
            id,
            at: MAPS[0].place([1000. + north, 0., 1000.]),
            floor: 0,
        }
    }

    fn growing(harvest: &Harvest, item: u64, now: i64) -> Vec<u64> {
        let stops = [place(1, 0.), place(2, 20.), place(3, 100.)];
        let all = harvest.growing(&MAPS[0], item, &stops, now);
        let mut all: Vec<_> = all.into_iter().collect();
        all.sort();
        all
    }

    #[test]
    fn a_plant_comes_back_after_its_time_or_when_the_game_shows_it() {
        let mut harvest = Harvest::default();
        assert!(!harvest.picked(0, 3, thing(1, 0.)));
        assert!(harvest.picked(0, 3, thing(VALBERRY, 3.)));
        assert_eq!(growing(&harvest, VALBERRY, 45 * HOUR), [1]);
        assert_eq!(growing(&harvest, VALBERRY, 46 * HOUR), [0; 0]);
        // Two of them, the second one closer to the same point: each has its own.
        harvest.picked(HOUR, 3, thing(VALBERRY, 1.));
        assert_eq!(growing(&harvest, VALBERRY, 2 * HOUR), [1, 2]);
        // It survives a restart.
        let saved = serde_json::to_string(&harvest).unwrap();
        let mut harvest = Harvest::default();
        harvest.complete(serde_json::from_str(&saved).unwrap(), 2 * HOUR);
        let mut later = Harvest::default();
        later.complete(serde_json::from_str(&saved).unwrap(), 60 * HOUR);
        assert_eq!(later, Harvest::default());
        assert_eq!(growing(&harvest, VALBERRY, 2 * HOUR), [1, 2]);
        assert!(harvest.is_announced(VALBERRY) && !harvest.is_announced(100_031));
        for item in [100_031, UNSURE] {
            harvest.appeared(3, thing(item, 0.));
        }
        assert!(harvest.is_announced(100_031) && !harvest.is_announced(UNSURE));
        assert!(harvest.appeared(3, thing(VALBERRY, 3.)));
        assert!(!harvest.appeared(3, thing(VALBERRY, 50.)));
        assert_eq!(growing(&harvest, VALBERRY, 2 * HOUR), [1]);
    }

    #[test]
    fn an_ore_is_mined_when_it_goes_away_and_the_bag_fills() {
        let mut harvest = Harvest::default();
        let bag = |count| BTreeMap::from([(IRON, count)]);
        harvest.count(0, player(0.), bag(5));
        // Out of sight, then one that broke without anything in the bag.
        harvest.vanished(10, player(0.), thing(IRON, 90.));
        harvest.vanished(10, player(0.), thing(IRON, 5.));
        assert!(!harvest.count(20, player(0.), bag(4)));
        assert!(harvest.count(3000, player(0.), bag(5)));
        // Its other pieces.
        assert!(!harvest.count(3100, player(0.), bag(7)));
        assert_eq!(growing(&harvest, IRON, HOUR), [1]);
        assert_eq!(growing(&harvest, IRON, 25 * HOUR), [0; 0]);
        harvest.vanished(10_000, player(100.), thing(IRON, 100.));
        assert!(!harvest.count(40_000, player(100.), bag(8)));
    }
}
