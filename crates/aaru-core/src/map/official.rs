//! The points of the official map.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::{CHALLENGE, Map, PUZZLES, REACH, SEELIE, Spot};
use crate::lang::Lang;
use crate::map::world::{Chest, Task};
use crate::online::images;
use crate::online::images::CHESTS as CHESTS_FOLDER;

const MORA_CHESTS: [u64; 8] = [129, 359, 329, 366, 596, 723, 819, 838];

/// Characters of a note that fit on a card.
pub(super) const NOTE: usize = 280;

pub(super) static KINDS: LazyLock<HashMap<u64, Kind>> = LazyLock::new(|| {
    let kinds: HashMap<Kind, Vec<u64>> =
        serde_json::from_str(include_str!("../../../../data/chests.json"))
            .expect("data/chests.json");
    let one_by_one = |(kind, ids): (Kind, Vec<u64>)| ids.into_iter().map(move |id| (id, kind));
    kinds.into_iter().flat_map(one_by_one).collect()
});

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
    Oculus(u64),
}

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

    /// Neither a Mora chest nor an oculus.
    pub(super) fn is_chest(self) -> bool {
        !matches!(self, Self::Mora | Self::Oculus(_))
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

impl Task {
    /// Its kind among the puzzles of the site.
    pub fn label(self) -> u64 {
        match self {
            Self::Challenge => CHALLENGE,
            Self::Seelie => SEELIE,
        }
    }

    /// The icon of that kind on the site, for `images`.
    pub fn image(self) -> (&'static str, &'static str) {
        let name = match self {
            Self::Challenge => "a-20221124-80fb45f0539e8a30bebc49674f7d4624_4924044601209939106",
            Self::Seelie => "a-20221124-926971d36ee457985e5c0a2b174656df_5544907598451433132",
        };
        (images::LABELS, name)
    }
}

/// The kind of each point, by their numbers on the site.
pub type Labels = HashMap<u64, u64>;

#[derive(Debug, Default)]
pub struct Official {
    pub spots: Vec<Spot>,
    pub puzzles: Vec<Puzzle>,
    pub(super) names: HashMap<u64, String>,
    /// The kinds of puzzles that this map has.
    pub puzzle_kinds: Vec<Label>,
    /// Everything else, by group: what the site has on this map.
    pub groups: Vec<Group>,
}

impl Official {
    /// The site calls the first two by their nation alone.
    pub(super) fn name_shrines(&mut self, lang: Lang) {
        let names = match lang {
            Lang::English => ["Mondstadt Shrine of Depths", "Liyue Shrine of Depths"],
            Lang::French => [
                "Sanctuaire des profondeurs de Mondstadt",
                "Sanctuaire des profondeurs de Liyue",
            ],
        };
        for (id, name) in [8, 9].into_iter().zip(names) {
            if let Some(known) = self.names.get_mut(&id) {
                name.clone_into(known);
            }
            let mut kinds = self.puzzle_kinds.iter_mut();
            if let Some(kind) = kinds.find(|kind| kind.id == id) {
                name.clone_into(&mut kind.name);
            }
        }
    }

    pub fn name(&self, puzzle: &Puzzle) -> &str {
        self.names.get(&puzzle.label).map_or("", String::as_str)
    }

    /// The puzzle beside a chest: the only word on what locks it, when the game says nothing.
    pub fn beside(&self, map: &Map, chest: &Chest) -> Option<&Puzzle> {
        nearest(map, chest, self.puzzles.iter().map(|p| (p, p.at)))
    }

    pub fn spot(&self, map: &Map, chest: &Chest) -> Option<&Spot> {
        let same = self.spots.iter().filter(|spot| spot.kind == chest.kind);
        nearest(map, chest, same.map(|s| (s, s.at)))
    }
}

pub(super) fn nearest<T>(
    map: &Map,
    chest: &Chest,
    points: impl Iterator<Item = (T, [f32; 2])>,
) -> Option<T> {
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
    pub label: u64,
    pub at: [f32; 2],
}

impl Puzzle {
    /// The game says whether it is done, once the player is near.
    pub fn is_followed(&self) -> bool {
        [CHALLENGE, SEELIE].contains(&self.label)
    }
}

/// Points of the same family, such as the animals.
#[derive(Debug, PartialEq)]
pub struct Group {
    pub id: u64,
    pub name: String,
    pub labels: Vec<Label>,
}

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
    pub(super) x_pos: f32,
    pub(super) y_pos: f32,
    #[serde(default)]
    pub(super) point_group: Option<Floor>,
    #[serde(default, rename = "ext_attrs", deserialize_with = "difficulty")]
    pub(super) difficulty: Option<Difficulty>,
}

/// "Difficulty of Obtaining" on the site. Few points from before 2023 have it, except the oculi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Low,
    Medium,
    High,
}

/// Among the attributes of a point, JSON in a string: 6 for the oculi, 10 for the chests.
fn difficulty<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Difficulty>, D::Error> {
    let text = Option::<String>::deserialize(from)?.unwrap_or_default();
    let attributes: HashMap<String, Value> = serde_json::from_str(&text).unwrap_or_default();
    let value = attributes.get("6").or_else(|| attributes.get("10"));
    Ok(match value.and_then(Value::as_u64) {
        Some(65 | 68) => Some(Difficulty::Low),
        Some(66 | 69) => Some(Difficulty::Medium),
        Some(67 | 70) => Some(Difficulty::High),
        _ => None,
    })
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Floor {
    #[serde(default)]
    pub(super) floor_id: u64,
}

impl Point {
    pub(super) fn floor(&self) -> u64 {
        self.point_group.map_or(0, |floor| floor.floor_id)
    }
}

/// What a player gave about a point, often one without the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    /// Cut when they are too long for a card.
    pub words: String,
    /// The address of its picture, for `images::ask`.
    pub picture: Option<String>,
}

pub(super) fn note(answer: &[u8]) -> Result<Note> {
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
        #[serde(default)]
        img: String,
    }
    let answer: Answer = serde_json::from_slice(answer)?;
    let Info { content, img } = answer.data.context("no point")?.info;
    let mut words = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = words.char_indices().nth(NOTE) {
        words.truncate(end);
        words.push('…');
    }
    let picture = images::is_of_the_map(&img).then_some(img);
    Ok(Note { words, picture })
}

pub(super) fn points(answer: &[u8]) -> Result<Vec<Point>> {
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
    pub(super) fn named(labels: &[u8]) -> Result<Self> {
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
        impl From<Node> for Label {
            fn from(node: Node) -> Self {
                Self {
                    id: node.id,
                    name: node.name,
                    count: node.point_count,
                    image: images::label_name(&node.icon),
                }
            }
        }
        let answer: Answer = serde_json::from_slice(labels)?;
        let mut official = Self::default();
        for group in answer.data.context("no labels")?.tree {
            if group.id == PUZZLES {
                let names = group.children.iter().map(|n| (n.id, n.name.clone()));
                official.names = names.collect();
                let kinds = group.children.into_iter().filter(|n| n.point_count > 0);
                official.puzzle_kinds = kinds.map(Label::from).collect();
                continue;
            }
            // The chests and the oculi have their own rows, and some kinds are not here.
            let labels = group.children.into_iter();
            let labels = labels.filter(|n| n.point_count > 0 && Kind::of_label(n.id).is_none());
            let labels: Vec<Label> = labels.map(Label::from).collect();
            if !labels.is_empty() {
                let (id, name) = (group.id, group.name);
                official.groups.push(Group { id, name, labels });
            }
        }
        Ok(official)
    }
}
