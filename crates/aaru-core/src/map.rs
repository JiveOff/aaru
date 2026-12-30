//! The game's official map: where things are on it, its background and its chests.
//! Asked to HoYoverse when the page is opened. Nothing of it is in Aaru.

pub mod floors;
pub mod found;
pub mod guide;
pub mod harvest;
pub mod notebook;
pub mod passed;
pub mod regions;
pub mod routes;
pub mod teyvat_map;
pub mod ticks;
pub mod tracker;
pub mod trail;
pub mod water;
pub mod world;
pub mod zones;

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::lang::Lang;
use crate::map::passed::Passed;
use crate::map::world::{Challenge, Chest, Task};
use crate::online::images::{self, CHESTS as CHESTS_FOLDER};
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
const MORA_CHESTS: [u64; 8] = [129, 359, 329, 366, 596, 723, 819, 838];
const POINT: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v1/map/point/info";
/// The materials of Teyvat, 24,000 points, make 6 MB.
const HEAVIEST: u64 = 16 * 1024 * 1024;
/// Characters of a note that fit on a card.
const NOTE: usize = 280;
const IMAGES: &str = "https://act-webstatic.hoyoverse.com/map_manage/map";

/// A world, drawn apart from the others.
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

/// The map of this scene of the game.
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

    /// Which points are chests and oculi.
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

    /// The chests, the oculi, the puzzles, and the names of everything else.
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
            let (id, label) = (p.id, p.label_id);
            if let Some(kind) = Kind::of_label(label) {
                let floor = p.floor();
                official.spots.push(Spot {
                    id,
                    kind,
                    at,
                    floor,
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

    /// The Mora chests among these spots that the game did not send to a player who went by. Under
    /// the surface, nothing proves that it would have.
    pub fn likely_opened<'a>(
        &self,
        unseen: &'a [Spot],
        passed: &Passed,
    ) -> impl Iterator<Item = &'a Spot> {
        let mora = unseen.iter();
        let mora = mora.filter(|spot| spot.kind == Kind::Mora && spot.floor == 0);
        mora.filter(|spot| passed.by(self.scene, self.ground(spot.at)))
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

    /// Chests left to take, nearest first when the player is there.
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

/// How far the site's points, placed by hand, may be from the real chest.
const REACH: f32 = 25.;

/// Of a chest or an oculus, as on the official map.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Common,
    Exquisite,
    Precious,
    Luxurious,
    Remarkable,
    /// The small ones that only hold Mora.
    Mora,
    Other,
    /// The item it gives.
    Oculus(u64),
}

static KINDS: LazyLock<HashMap<u64, Kind>> = LazyLock::new(|| {
    let kinds: HashMap<Kind, Vec<u64>> =
        serde_json::from_str(include_str!("../../../data/chests.json")).expect("data/chests.json");
    let one_by_one = |(kind, ids): (Kind, Vec<u64>)| ids.into_iter().map(move |id| (id, kind));
    kinds.into_iter().flat_map(one_by_one).collect()
});

impl Kind {
    /// Item, object of the game, and group of points on the site. Only the first object was
    /// seen in game: the others are known by their name.
    pub const OCULI: [(u64, u64, u64); 8] = [
        (107001, 70590004, 5),
        (107003, 70590021, 6),
        (107014, 70590041, 194),
        (107017, 70590063, 403),
        (107023, 70590074, 508),
        (107028, 70590086, 626),
        (107030, 70590088, 694),
        (107035, 73094157, 833),
    ];

    /// Those of the chests.
    pub const ALL: [Self; 7] = [
        Self::Common,
        Self::Exquisite,
        Self::Precious,
        Self::Luxurious,
        Self::Remarkable,
        Self::Mora,
        Self::Other,
    ];

    /// `None` when this object of the game is not a chest.
    pub fn of_gadget(id: u64) -> Option<Self> {
        let oculus = Self::OCULI.iter().find(|(_, gadget, _)| *gadget == id);
        let oculus = oculus.map(|(item, ..)| Self::Oculus(*item));
        oculus.or_else(|| KINDS.get(&id).copied())
    }

    /// From the number of a group of points on the site.
    pub(crate) fn of_label(id: u64) -> Option<Self> {
        Some(match id {
            17 => Self::Common,
            44 => Self::Exquisite,
            45 => Self::Precious,
            46 => Self::Luxurious,
            269 => Self::Remarkable,
            _ if MORA_CHESTS.contains(&id) => Self::Mora,
            _ => {
                let oculus = Self::OCULI.iter().find(|(.., label)| *label == id);
                return oculus.map(|(item, ..)| Self::Oculus(*item));
            }
        })
    }

    /// Folder and name of its image, for `images`.
    pub fn image(self) -> (&'static str, String) {
        let name = match self {
            Self::Oculus(item) => return ("materials", item.to_string()),
            Self::Common | Self::Other => "common",
            Self::Exquisite => "exquisite",
            Self::Precious => "precious",
            Self::Luxurious => "luxurious",
            Self::Remarkable => "remarkable",
            Self::Mora => "mora",
        };
        (CHESTS_FOLDER, name.to_owned())
    }
}

/// The kind of each point, by their numbers on the site.
pub type Labels = HashMap<u64, u64>;

/// What the site has on a map.
#[derive(Debug, Default)]
pub struct Official {
    pub spots: Vec<Spot>,
    pub puzzles: Vec<Puzzle>,
    names: HashMap<u64, String>,
    /// Everything else, by group: what the site has on this map.
    pub groups: Vec<Group>,
}

impl Official {
    pub fn name(&self, puzzle: &Puzzle) -> &str {
        self.names.get(&puzzle.label).map_or("", String::as_str)
    }

    /// The puzzle beside a chest: the only word on what locks it, when the game says nothing.
    pub fn beside(&self, map: &Map, chest: &Chest) -> Option<&Puzzle> {
        nearest(map, chest, self.puzzles.iter().map(|p| (p, p.at)))
    }

    /// Its point on the site.
    pub fn spot(&self, map: &Map, chest: &Chest) -> Option<&Spot> {
        let same = self.spots.iter().filter(|spot| spot.kind == chest.kind);
        nearest(map, chest, same.map(|s| (s, s.at)))
    }
}

fn nearest<T>(map: &Map, chest: &Chest, points: impl Iterator<Item = (T, [f32; 2])>) -> Option<T> {
    let here = map.place(chest.at);
    let points = points.map(|(point, at)| (point, map.distance(here, at)));
    let near = points.filter(|(_, away)| *away <= REACH);
    near.min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(point, _)| point)
}

/// What gives a chest once it is solved. Most are never announced by the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puzzle {
    pub id: u64,
    label: u64,
    pub at: [f32; 2],
}

/// Points of the same family, such as the animals.
#[derive(Debug, PartialEq)]
pub struct Group {
    pub id: u64,
    pub name: String,
    pub labels: Vec<Label>,
}

/// Points of the same kind.
#[derive(Debug, PartialEq)]
pub struct Label {
    pub id: u64,
    pub name: String,
    pub count: u64,
    /// For `images`.
    pub image: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub id: u64,
    pub at: [f32; 2],
    /// Its floor on the site, 0 at the surface. The site knows no height.
    pub floor: u64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Point {
    pub(crate) id: u64,
    pub(crate) label_id: u64,
    x_pos: f32,
    y_pos: f32,
    #[serde(default)]
    point_group: Option<Floor>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Floor {
    #[serde(default)]
    floor_id: u64,
}

impl Point {
    fn floor(&self) -> u64 {
        self.point_group.map_or(0, |floor| floor.floor_id)
    }
}

/// Cut when it is too long for a card.
fn note(answer: &[u8]) -> Result<String> {
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
    }
    #[derive(Deserialize)]
    struct Data {
        info: Info,
    }
    #[derive(Deserialize)]
    struct Info {
        #[serde(default)]
        content: String,
    }
    let answer: Answer = serde_json::from_slice(answer)?;
    let content = answer.data.context("no point")?.info.content;
    let mut words = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = words.char_indices().nth(NOTE) {
        words.truncate(end);
        words.push('…');
    }
    Ok(words)
}

fn points(answer: &[u8]) -> Result<Vec<Point>> {
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
    }
    #[derive(Deserialize)]
    struct Data {
        point_list: Vec<Point>,
    }
    let answer: Answer = serde_json::from_slice(answer)?;
    Ok(answer.data.context("no points")?.point_list)
}

impl Official {
    /// Without any point yet.
    fn named(labels: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        struct Answer {
            data: Option<Data>,
        }
        #[derive(Deserialize)]
        struct Data {
            tree: Vec<Node>,
        }
        #[derive(Deserialize)]
        struct Node {
            id: u64,
            name: String,
            #[serde(default)]
            icon: String,
            #[serde(default)]
            point_count: u64,
            #[serde(default)]
            children: Vec<Node>,
        }
        let answer: Answer = serde_json::from_slice(labels)?;
        let mut official = Self::default();
        for group in answer.data.context("no labels")?.tree {
            if group.id == PUZZLES {
                let names = group.children.into_iter().map(|n| (n.id, n.name));
                official.names = names.collect();
                continue;
            }
            // The chests and the oculi have their own rows, and some kinds are not here.
            let labels = group.children.into_iter();
            let labels = labels.filter(|n| n.point_count > 0 && Kind::of_label(n.id).is_none());
            let labels = labels.map(|n| Label {
                id: n.id,
                name: n.name,
                count: n.point_count,
                image: images::label_name(&n.icon),
            });
            let labels: Vec<Label> = labels.collect();
            if !labels.is_empty() {
                let (id, name) = (group.id, group.name);
                official.groups.push(Group { id, name, labels });
            }
        }
        Ok(official)
    }
}

/// A chest or an oculus of the official map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub id: u64,
    pub kind: Kind,
    pub at: [f32; 2],
    /// As for a `Place`.
    pub floor: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::world::{Progress, State};

    const LABELS_ANSWER: &[u8] = br#"{"data":{"tree":[
        {"id":13,"name":"Chest","children":[{"id":17,"name":"Common","point_count":2}]},
        {"id":4,"name":"Special","children":[{"id":5,"name":"Anemoculus","point_count":66},
            {"id":366,"name":"Fontaine Mora Chest","point_count":297},
            {"id":141,"name":"Agate","point_count":80,"icon":"https://elsewhere/a.png"},
            {"id":325,"name":"Key","point_count":0}]},
        {"id":186,"name":"Puzzle","children":[
            {"id":77,"name":"Small puzzle"},{"id":64,"name":"Time trial"}]}]}}"#;

    fn chest(kind: Kind, x: f32, z: f32) -> Chest {
        Chest {
            group: 1,
            config: 1,
            scene: 3,
            kind,
            at: [x, 0., z],
            state: State::Ready,
            seen: 0,
            opened: None,
            guards: Vec::new(),
            challenge: false,
            cover: None,
            marked: None,
            missing: false,
        }
    }

    #[test]
    fn places_a_known_chest_near_its_point() {
        // Seen in Sumeru; the site has an exquisite chest 12 m away, at (-6631, 1012).
        let answer = br#"{"data":{"point_list":[
            {"id":53335,"label_id":44,"x_pos":-6631,"y_pos":1012},
            {"id":51919,"label_id":17,"x_pos":-6640,"y_pos":1003},
            {"id":2,"label_id":77,"x_pos":-6631,"y_pos":1012},
            {"id":3,"label_id":64,"x_pos":-6631,"y_pos":1012},
            {"id":4,"label_id":5,"x_pos":-6631,"y_pos":1012},
            {"id":5,"label_id":596,"x_pos":-14728,"y_pos":1911},
            {"id":6,"label_id":127,"x_pos":-14728,"y_pos":1911},
            {"id":1,"label_id":3,"x_pos":0,"y_pos":0}]}}"#;
        let teyvat = &MAPS[0];
        let official = teyvat.read(answer, LABELS_ANSWER).unwrap();
        let spots = &official.spots;
        assert_eq!(spots.len(), 4);
        assert_eq!((spots[3].id, spots[3].kind), (5, Kind::Mora));
        let seen = [chest(Kind::Exquisite, 1324., 5888.)];
        assert!((10. ..14.).contains(&teyvat.distance(teyvat.place(seen[0].at), spots[0].at)));
        let left = teyvat.unseen(spots, &seen);
        // Another kind is nearer, but it is another chest.
        assert_eq!(left.iter().map(|s| s.id).collect::<Vec<_>>(), [5, 51919, 4]);
    }

    #[test]
    fn a_mora_chest_not_sent_to_a_player_who_went_by_is_probably_opened() {
        let answer = br#"{"data":{"point_list":[
            {"id":1,"label_id":596,"x_pos":-6631,"y_pos":1012},
            {"id":2,"label_id":596,"x_pos":-6631,"y_pos":1012,"point_group":{"floor_id":7}},
            {"id":3,"label_id":17,"x_pos":-6631,"y_pos":1012},
            {"id":4,"label_id":596,"x_pos":-6731,"y_pos":1012}]}}"#;
        let teyvat = &MAPS[0];
        let spots = teyvat.read(answer, LABELS_ANSWER).unwrap().spots;
        let mut passed = Passed::default();
        let likely = |passed: &Passed| {
            let likely = teyvat.likely_opened(&spots, passed);
            likely.map(|s| s.id).collect::<Vec<_>>()
        };
        assert!(likely(&passed).is_empty());
        passed.add(3, [1324., 200., 5868.]);
        assert_eq!(likely(&passed), [1]);
    }

    #[test]
    fn a_challenge_replaces_its_puzzle() {
        let answer = br#"{"data":{"point_list":[
            {"id":1,"label_id":17,"x_pos":0,"y_pos":0},
            {"id":2,"label_id":77,"x_pos":-6631,"y_pos":1012},
            {"id":3,"label_id":64,"x_pos":-6631,"y_pos":1012}]}}"#;
        let official = MAPS[0].read(answer, LABELS_ANSWER).unwrap();
        assert_eq!(official.name(&official.puzzles[0]), "Small puzzle");
        // Neither the oculi, which have their rows, nor what this map does not have.
        let [group] = &official.groups[..] else {
            panic!("{:?}", official.groups);
        };
        assert_eq!(group.labels.len(), 1);
        assert_eq!((group.labels[0].id, &group.labels[0].image), (141, &None));
        let mut challenge = Challenge {
            group: 1,
            config: 1,
            scene: 3,
            at: [1324., 0., 5888.],
            task: Task::Challenge,
            from: None,
            progress: Progress::Done,
            seen: 0,
            marked: None,
        };
        let left = |c: &Challenge| {
            MAPS[0]
                .unmet(&official.puzzles, std::slice::from_ref(c))
                .len()
        };
        assert_eq!(left(&challenge), 1);
        challenge.at[0] += 100.;
        assert_eq!(left(&challenge), 2);
    }

    #[test]
    fn waypoints_fall_on_those_of_the_site() {
        // Scene, position in the game, and the point of the site.
        for (scene, [x, z], [px, py]) in [
            (5, [-463., 1405.], [-1204.9, 730.5]),
            (103, [-214., 1308.], [-845.2, 363.8]),
            (103, [303., -557.], [923.5, -131.7]),
            (102, [-2151., -1201.], [4664., 882.3]),
        ] {
            let map = of(scene).unwrap();
            let point = [px + map.origin[0], py + map.origin[1]];
            let off = map.distance(map.place([x, 0., z]), point);
            assert!(off < 15., "{scene}: {off}");
            let back = map.ground(map.place([x, 0., z]));
            assert!((back[0] - x).abs() < 0.1 && (back[2] - z).abs() < 0.1);
        }
        assert!(of(20001).is_none());
    }

    #[test]
    fn an_empty_answer_is_a_failure() {
        assert!(
            MAPS[0]
                .read(br#"{"retcode":-1,"data":null}"#, LABELS_ANSWER)
                .is_err()
        );
        assert!(
            MAPS[0]
                .read(br#"{"data":{"point_list":[]}}"#, LABELS_ANSWER)
                .is_err()
        );
    }

    #[test]
    fn knows_chests_from_what_looks_like_them() {
        assert_eq!(Kind::of_gadget(70211012), Some(Kind::Exquisite));
        assert_eq!(Kind::of_gadget(70217027), Some(Kind::Mora));
        assert_eq!(Kind::of_gadget(70590004), Some(Kind::Oculus(107001)));
        // Seen in Natlan and in Sumeru, where they are not called the same.
        assert_eq!(Kind::of_gadget(73003003), Some(Kind::Mora));
        assert_eq!(Kind::of_gadget(70330342), Some(Kind::Mora));
        // An investigation spot.
        // A crate on water, but not the other search points.
        assert_eq!(Kind::of_gadget(70210105), Some(Kind::Mora));
        assert_eq!(Kind::of_gadget(70210101), None);
    }

    #[test]
    fn the_site_tells_what_locks_a_chest() {
        // The chest under brambles of 2026-12-29, and the point beside it.
        let answer = br#"{"data":{"point_list":[
            {"id":564,"label_id":17,"x_pos":510.5,"y_pos":205.5},
            {"id":2755,"label_id":77,"x_pos":474,"y_pos":224.05},
            {"id":4461,"label_id":64,"x_pos":441,"y_pos":191}]}}"#;
        let official = MAPS[0].read(answer, LABELS_ANSWER).unwrap();
        let locked = chest(Kind::Common, 2098.9, -1221.);
        let beside = official.beside(&MAPS[0], &locked).unwrap();
        assert_eq!(official.name(beside), "Small puzzle");
        assert!(official.spot(&MAPS[0], &locked).is_none());
    }

    #[test]
    fn a_note_is_short() {
        let answer = |text: &str| format!(r#"{{"data":{{"info":{{"content":"{text}"}}}}}}"#);
        assert_eq!(
            note(answer(" Defeat\\n3 slimes ").as_bytes()).unwrap(),
            "Defeat 3 slimes"
        );
        assert_eq!(
            note(answer(&"é".repeat(999)).as_bytes())
                .unwrap()
                .chars()
                .count(),
            NOTE + 1
        );
        assert!(note(br#"{"data":null}"#).is_err());
    }
}
