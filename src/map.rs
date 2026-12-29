//! The game's official map: where things are on it, its background and its chests.
//! Asked to HoYoverse when the page is opened. Nothing of it is in Aaru.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::web;
use crate::world::{Chest, State};

/// Side of the images that make up the background, in pixels.
pub const TILE: f32 = 256.;

const POINTS: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v3/map/point/list";
const IMAGES: &str = "https://act-webstatic.hoyoverse.com/map_manage/map";

/// A world, drawn apart from the others.
#[derive(Debug, PartialEq)]
pub struct Map {
    /// Its number in the game, and on the site.
    pub scene: u64,
    id: u32,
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

    /// In metres, between two places of this map.
    pub fn distance(&self, a: [f32; 2], b: [f32; 2]) -> f32 {
        (a[0] - b[0]).hypot(a[1] - b[1]) / self.scale[0]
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

    /// All its chests.
    pub fn ask(&self) -> Result<Vec<Spot>> {
        let chests = "app_sn=ys_obc&lang=en-us&label_ids=13";
        let answer = web::download(&format!("{POINTS}?map_id={}&{chests}", self.id))?;
        self.read(&answer)
    }

    fn read(&self, answer: &[u8]) -> Result<Vec<Spot>> {
        #[derive(Deserialize)]
        struct Answer {
            data: Option<Data>,
        }
        #[derive(Deserialize)]
        struct Data {
            point_list: Vec<Point>,
        }
        #[derive(Deserialize)]
        struct Point {
            id: u64,
            label_id: u64,
            x_pos: f32,
            y_pos: f32,
        }
        let answer: Answer = serde_json::from_slice(answer)?;
        let points = answer.data.context("no points")?.point_list;
        let spots: Vec<Spot> = points
            .into_iter()
            .filter_map(|p| {
                Some(Spot {
                    id: p.id,
                    kind: Kind::of_label(p.label_id)?,
                    at: [p.x_pos + self.origin[0], p.y_pos + self.origin[1]],
                })
            })
            .collect();
        ensure!(!spots.is_empty(), "no chests");
        Ok(spots)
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
            .filter(|c| c.state != State::Opened && c.scene == self.scene);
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

/// Of a chest, as on the official map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, serde::Serialize)]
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
}

static KINDS: LazyLock<HashMap<u64, Kind>> = LazyLock::new(|| {
    let kinds: HashMap<Kind, Vec<u64>> =
        serde_json::from_str(include_str!("../data/chests.json")).expect("data/chests.json");
    let one_by_one = |(kind, ids): (Kind, Vec<u64>)| ids.into_iter().map(move |id| (id, kind));
    kinds.into_iter().flat_map(one_by_one).collect()
});

impl Kind {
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
        KINDS.get(&id).copied()
    }

    /// From the number of a group of points on the site.
    fn of_label(id: u64) -> Option<Self> {
        Some(match id {
            17 => Self::Common,
            44 => Self::Exquisite,
            45 => Self::Precious,
            46 => Self::Luxurious,
            269 => Self::Remarkable,
            _ => return None,
        })
    }

    /// Tells its row from the others.
    pub fn image_id(self) -> &'static str {
        match self {
            Self::Other => "other",
            _ => self.image(),
        }
    }

    /// Name of its image, for `images`.
    pub fn image(self) -> &'static str {
        match self {
            Self::Common | Self::Other => "common",
            Self::Exquisite => "exquisite",
            Self::Precious => "precious",
            Self::Luxurious => "luxurious",
            Self::Remarkable => "remarkable",
            Self::Mora => "mora",
        }
    }
}

/// A chest of the official map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub id: u64,
    pub kind: Kind,
    pub at: [f32; 2],
}

#[cfg(test)]
mod tests {
    use super::*;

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
        }
    }

    #[test]
    fn places_a_known_chest_near_its_point() {
        // Seen in Sumeru; the site has an exquisite chest 12 m away, at (-6631, 1012).
        let answer = br#"{"data":{"point_list":[
            {"id":53335,"label_id":44,"x_pos":-6631,"y_pos":1012},
            {"id":51919,"label_id":17,"x_pos":-6640,"y_pos":1003},
            {"id":1,"label_id":3,"x_pos":0,"y_pos":0}]}}"#;
        let teyvat = &MAPS[0];
        let spots = teyvat.read(answer).unwrap();
        assert_eq!(spots.len(), 2);
        let seen = [chest(Kind::Exquisite, 1324., 5888.)];
        assert!((10. ..14.).contains(&teyvat.distance(teyvat.place(seen[0].at), spots[0].at)));
        let left = teyvat.unseen(&spots, &seen);
        // Another kind is nearer, but it is another chest.
        assert_eq!(left.iter().map(|s| s.id).collect::<Vec<_>>(), [51919]);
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
        }
        assert!(of(20001).is_none());
    }

    #[test]
    fn an_empty_answer_is_a_failure() {
        assert!(MAPS[0].read(br#"{"retcode":-1,"data":null}"#).is_err());
        assert!(MAPS[0].read(br#"{"data":{"point_list":[]}}"#).is_err());
    }

    #[test]
    fn knows_chests_from_what_looks_like_them() {
        assert_eq!(Kind::of_gadget(70211012), Some(Kind::Exquisite));
        assert_eq!(Kind::of_gadget(70217027), Some(Kind::Mora));
        // An investigation spot, and a junk chest.
        assert_eq!(Kind::of_gadget(70210101), None);
        assert_eq!(Kind::of_gadget(70330342), None);
    }
}
