//! The game's official map: where things are on it, its background and its chests.
//! Asked to HoYoverse when the page is opened. Nothing of it is in Aaru.

pub mod floors;
pub mod found;
pub mod guide;
pub mod harvest;
pub mod notebook;
mod official;
pub mod passed;
pub mod regions;
pub mod routes;
pub mod stages;
#[cfg(test)]
mod tests;
pub mod teyvat_map;
pub mod ticks;
pub mod tracker;
pub mod trail;
pub mod unfinished;
pub mod water;
pub mod world;
pub mod zones;

use std::collections::HashMap;

use anyhow::{Result, ensure};

pub(crate) use self::official::Point;
pub use self::official::{Difficulty, Group, Kind, Label, Labels, Official, Place, Puzzle};
use self::official::{note, points};
use crate::lang::Lang;
use crate::map::passed::Passed;
use crate::map::world::{Challenge, Chest, State, Task};
use crate::online::web;

/// Side of the images that make up the background, in pixels.
pub const TILE: f32 = 256.;

const POINTS: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v3/map/point/list";

const LABELS: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v2/map/label/tree";

/// On the site, the group of the chests and the one of what gives a chest.
const CHESTS: u64 = 13;

const PUZZLES: u64 = 186;

/// Of the second group, also sent by the game.
const SEELIE: u64 = 18;

const CHALLENGE: u64 = 64;

/// The one with the oculi.
const SPECIAL: u64 = 4;

/// The one with the Mora chests, away from the other chests, and their eight kinds: wood, stone
/// pile, gravel, Fontaine, Natlan, Nod-Krai, Frost Moon, Snezhnaya.
const EXPERIENCE: u64 = 51;

const POINT: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v1/map/point/info";

/// The materials of Teyvat, 24,000 points, make 6 MB.
const HEAVIEST: u64 = 16 * 1024 * 1024;

const IMAGES: &str = "https://act-webstatic.hoyoverse.com/map_manage/map";

/// The worlds that the site has a map of. Teyvat is the first one.
pub static MAPS: [Map; 7] = [
    Map {
        scene: 3,
        id: 2,
        version: "bd70cde160dbd523926208d9fa8961a1",
        folder: "map-bd70cde1",
        size: [36864., 32768.],
        origin: [24207., 16411.],
        coarsest: 4,
        scale: [0.9994, 0.9997],
        shift: [-752.4, 2325.2],
    },
    // Enkanomiya.
    Map {
        scene: 5,
        id: 7,
        version: "2d0a83cf40ca8f5a2ef0b1a5199fc407",
        folder: "map-2d0a83cf",
        size: [4096., 4096.],
        origin: [1849., 1779.],
        coarsest: 4,
        scale: [1.0003, 0.9984],
        shift: [200., 271.8],
    },
    // The Chasm: Underground Mines.
    Map {
        scene: 6,
        id: 9,
        version: "96733f1194aed673f3cdafee4f56b2d2",
        folder: "map-96733f11",
        size: [4096., 4096.],
        origin: [2016., 1956.],
        coarsest: 4,
        scale: [1.0021, 0.9967],
        shift: [545.5, 609.3],
    },
    // Sea of Bygone Eras.
    Map {
        scene: 11,
        id: 34,
        version: "9af6a4747bab91f96c598f8e8a9b7ce5",
        folder: "map-9af6a474",
        size: [4096., 4096.],
        origin: [2144., 2140.],
        coarsest: 4,
        scale: [0.9984, 1.0122],
        shift: [3993.6, 1477.9],
    },
    // Ancient Sacred Mountain.
    Map {
        scene: 101,
        id: 36,
        version: "bb19ccbed47e8d9dca730050219d0b90",
        folder: "map-bb19ccbe",
        size: [4096., 4096.],
        origin: [2200., 1823.],
        coarsest: 4,
        scale: [1.0015, 1.0043],
        shift: [-152.6, 235.4],
    },
    // Frost Moon.
    Map {
        scene: 102,
        id: 40,
        version: "ddd32df1233f47e4f6dd5bbf7294112f",
        folder: "map-ddd32df1",
        size: [10240., 8192.],
        origin: [2617., 4155.],
        coarsest: 3,
        scale: [0.574, 0.5753],
        shift: [3973.5, -353.3],
    },
    // Temple of Space.
    Map {
        scene: 103,
        id: 37,
        version: "03b79379a7f32cee23e5fed9e6a41e38",
        folder: "map-03b79379",
        size: [3072., 3072.],
        origin: [1515., 1416.],
        coarsest: 2,
        scale: [0.949, 0.951],
        shift: [394.9, 158.1],
    },
];

/// How far the site's points, placed by hand, may be from the real chest.
const REACH: f32 = 25.;

#[derive(Debug, PartialEq)]
pub struct Map {
    /// Its number in the game, and on the site.
    pub scene: u64,
    pub(crate) id: u32,
    /// Where its images are, and the folder that keeps them: the images of another version
    /// are not read again.
    version: &'static str,
    pub folder: &'static str,
    /// In pixels of the most detailed images.
    pub size: [f32; 2],
    /// Where the points given by the site are counted from.
    origin: [f32; 2],
    /// The least detailed images: each level covers twice as much as the one before.
    pub coarsest: u32,
    /// Pixels for a metre of the game, then what to add. Fitted on the waypoints, whose
    /// position the game's files give: off by 1 to 5 m for half of them.
    scale: [f32; 2],
    shift: [f32; 2],
}

pub fn of(scene: u64) -> Option<&'static Map> {
    MAPS.iter().find(|map| map.scene == scene)
}

impl Map {
    /// From the game's coordinates, whose second one is the height, to this map, from its
    /// top left corner. In the game, `x` goes north and `z` west.
    pub fn place(&self, at: [f32; 3]) -> [f32; 2] {
        [
            self.shift[0] - self.scale[0] * at[2] + self.origin[0],
            self.shift[1] - self.scale[1] * at[0] + self.origin[1],
        ]
    }

    /// The other way, without the height.
    pub fn ground(&self, place: [f32; 2]) -> [f32; 3] {
        [
            (self.shift[1] + self.origin[1] - place[1]) / self.scale[1],
            0.,
            (self.shift[0] + self.origin[0] - place[0]) / self.scale[0],
        ]
    }

    /// In metres, between two places of this map.
    pub fn distance(&self, a: [f32; 2], b: [f32; 2]) -> f32 {
        (a[0] - b[0]).hypot(a[1] - b[1]) / self.scale[0]
    }

    /// Pixels of the most detailed images for a metre.
    pub fn detail(&self) -> f32 {
        self.scale[0]
    }

    /// Address of an image of the background, such as "2-17-16": level, column and row.
    pub(crate) fn tile(&self, name: &str) -> Option<String> {
        let mut numbers = name.split('-').map(|n| n.parse::<u32>().ok());
        let (level, x, y) = (numbers.next()??, numbers.next()??, numbers.next()??);
        let side = TILE * 2f32.powi(level.min(self.coarsest) as i32);
        let inside = [x, y]
            .iter()
            .zip(self.size)
            .all(|(n, size)| *n as f32 * side < size);
        let known = numbers.next().is_none() && level <= self.coarsest && inside;
        // The most detailed level has its own name.
        let level = if level == 0 {
            "P0".to_owned()
        } else {
            format!("N{level}")
        };
        let Self { id, version, .. } = self;
        known.then(|| format!("{IMAGES}/{id}/{version}/{x}_{y}_{level}.webp"))
    }

    pub(crate) fn address(&self, page: &str, lang: Lang) -> String {
        let lang = match lang {
            Lang::English => "en-us",
            Lang::French => "fr-fr",
        };
        format!("{page}?map_id={}&app_sn=ys_obc&lang={lang}", self.id)
    }

    /// The points of a whole group, by kind: the site does not give one kind alone.
    pub fn ask_places(&self, group: u64) -> Result<HashMap<u64, Vec<Place>>> {
        let url = self.address(POINTS, Lang::English) + &format!("&label_ids={group}");
        let mut places: HashMap<u64, Vec<Place>> = HashMap::new();
        for p in points(&web::download_up_to(&url, HEAVIEST)?)? {
            let place = self.known(&p);
            places.entry(p.label_id).or_default().push(place);
        }
        Ok(places)
    }

    pub fn ask_labels(&self) -> Result<Labels> {
        let url = self.address(POINTS, Lang::English);
        let url = format!("{url}&label_ids={CHESTS},{SPECIAL},{EXPERIENCE}");
        let points = points(&web::download_up_to(&url, HEAVIEST)?)?;
        Ok(points.iter().map(|p| (p.id, p.label_id)).collect())
    }

    /// What a player wrote about a point, often nothing.
    pub fn ask_note(&self, point: u64, lang: Lang) -> Result<String> {
        let url = self.address(POINT, lang) + &format!("&point_id={point}");
        note(&web::download(&url)?)
    }

    pub(crate) fn known(&self, point: &Point) -> Place {
        Place {
            id: point.id,
            at: self.point(point),
            floor: point.floor(),
        }
    }

    pub(crate) fn point(&self, point: &Point) -> [f32; 2] {
        self.at([point.x_pos, point.y_pos])
    }

    /// From the coordinates of the site.
    pub(crate) fn at(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x + self.origin[0], y + self.origin[1]]
    }

    pub fn ask(&self, lang: Lang) -> Result<Official> {
        let labels = web::download(&self.address(LABELS, lang))?;
        let points = self.address(POINTS, lang);
        let url = format!("{points}&label_ids={CHESTS},{PUZZLES},{SPECIAL},{EXPERIENCE}");
        self.read(&web::download_up_to(&url, HEAVIEST)?, &labels)
    }

    fn read(&self, answer: &[u8], labels: &[u8]) -> Result<Official> {
        let points = points(answer)?;
        let mut official = Official::named(labels)?;
        for p in points {
            let at = self.point(&p);
            let (id, label, difficulty) = (p.id, p.label_id, p.difficulty);
            if let Some(kind) = Kind::of_label(label) {
                let floor = p.floor();
                official.spots.push(Spot {
                    id,
                    kind,
                    at,
                    floor,
                    difficulty,
                });
            } else if official.names.contains_key(&label) {
                official.puzzles.push(Puzzle { id, label, at });
            }
        }
        ensure!(!official.spots.is_empty(), "no chests");
        Ok(official)
    }

    /// The puzzles, without the challenges and the Seelies that the game has shown.
    pub fn unmet<'a>(&self, puzzles: &'a [Puzzle], known: &[Challenge]) -> Vec<&'a Puzzle> {
        let mut left: Vec<&Puzzle> = puzzles.iter().collect();
        for challenge in known.iter().filter(|c| c.scene == self.scene) {
            let label = match challenge.task {
                Task::Challenge => CHALLENGE,
                Task::Seelie => SEELIE,
            };
            // The site gives a Seelie either where it waits or at its court.
            let places = [challenge.from.unwrap_or(challenge.at), challenge.at];
            let places = places.map(|at| self.place(at));
            left.retain(|puzzle| {
                let near = |at: &[f32; 2]| self.distance(*at, puzzle.at) <= REACH;
                puzzle.label != label || !places.iter().any(near)
            });
        }
        left
    }

    /// The spots that the game did not send to a player who went by, though it would have if they
    /// were left to take. Under the surface, nothing proves that it would.
    pub fn likely_opened<'a>(
        &self,
        unseen: &'a [Spot],
        puzzles: &[Puzzle],
        chests: &[Chest],
        passed: &Passed,
    ) -> impl Iterator<Item = &'a Spot> {
        let near = |a, b| self.distance(a, b) <= REACH;
        let went_by = unseen
            .iter()
            .filter(|spot| spot.floor == 0 && passed.by(self.scene, self.ground(spot.at)));
        went_by.filter(move |spot| {
            // The site and the game do not always agree on the kind of a chest.
            let mut to_take = chests
                .iter()
                .filter(|c| c.scene == self.scene && c.kind.is_chest() && c.state != State::Opened);
            let sent = spot.kind.is_chest() && to_take.any(|c| near(self.place(c.at), spot.at));
            let beside_puzzle = || puzzles.iter().any(|puzzle| near(puzzle.at, spot.at));
            !sent && spot.always_there(beside_puzzle)
        })
    }

    /// The spots where the game has not shown a chest yet.
    pub fn unseen<'a>(&self, spots: &'a [Spot], chests: &[Chest]) -> Vec<&'a Spot> {
        let mut left: Vec<&Spot> = spots.iter().collect();
        for chest in chests.iter().filter(|c| c.scene == self.scene) {
            let here = self.place(chest.at);
            let near = left
                .iter()
                .enumerate()
                .filter(|(_, spot)| chest.kind == Kind::Other || chest.kind == spot.kind);
            let near = near.map(|(i, spot)| (i, self.distance(here, spot.at)));
            let nearest = near.min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = nearest.filter(|(_, distance)| *distance <= REACH) {
                left.swap_remove(i);
            }
        }
        left
    }

    pub fn to_take<'a>(
        &self,
        chests: &'a [Chest],
        from: Option<[f32; 2]>,
    ) -> Vec<(&'a Chest, Option<f32>)> {
        let left = chests
            .iter()
            .filter(|c| !c.shown().is_opened() && c.scene == self.scene);
        let mut left: Vec<_> = left
            .map(|c| (c, from.map(|from| self.distance(from, self.place(c.at)))))
            .collect();
        left.sort_by(|a, b| {
            let far = |d: Option<f32>| d.unwrap_or_default();
            far(a.1).total_cmp(&far(b.1))
        });
        left
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub id: u64,
    pub kind: Kind,
    pub at: [f32; 2],
    /// As for a `Place`.
    pub floor: u64,
    pub difficulty: Option<Difficulty>,
}

impl Spot {
    /// Whether the game sends it from the start, or only after a puzzle or a quest: often the case
    /// of the best chests, and of the oculi that are not easy to get.
    fn always_there(&self, beside_puzzle: impl FnOnce() -> bool) -> bool {
        match (self.kind, self.difficulty) {
            (Kind::Mora, _) => true,
            (Kind::Oculus(_), difficulty) => difficulty == Some(Difficulty::Low),
            (Kind::Common | Kind::Exquisite, Some(Difficulty::Low)) => true,
            (Kind::Common | Kind::Exquisite, Some(Difficulty::High)) => false,
            (Kind::Common | Kind::Exquisite, _) => !beside_puzzle(),
            _ => false,
        }
    }
}
