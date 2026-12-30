//! Where a route starts: teleport points and the like.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use serde::Deserialize;

use super::ENDGAME;
use super::kind::Kind;
use crate::map::{Map, Place};

/// How far the site's teleport points, placed by hand, can be from the game's. The farthest
/// is at 28 m.
const REACH: f32 = 35.;

/// Added to these numbers to name them among the points of the site, whose own are smaller.
pub(super) const OURS: u64 = 1 << 40;

const TEYVAT: u64 = 3;

/// Those inside something, or high above the ground: no route starts from there. The Jade Chamber,
/// the Fortress of Meropide, and the two palaces of Snezhnaya.
const SHUT_IN: [u64; 4] = [338, 761, 830, 887];

/// Points that the site draws far from their place, and their numbers in the game: under the ice of
/// Snezhnaya, everything is about 430 m away.
const DRAWN_ELSEWHERE: [(u64, u64); 4] = [
    (107_300, 2378),
    (106_213, 2231),
    (105_949, 2311),
    (96_380, 19),
];

static KNOWN: LazyLock<HashMap<u64, Vec<Known>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../../data/teleports.json"))
        .expect("data/teleports.json")
});

/// Where the player can teleport to.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    /// On the site.
    pub id: u64,
    pub kind: Kind,
    pub at: [f32; 2],
    pub floor: u64,
    /// In the game: in `Account::unlocked` once the player has it. Several for a domain.
    /// Empty when Aaru's data does not have it yet.
    pub(super) numbers: Vec<u64>,
    pub height: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Sort {
    Statue,
    Waypoint,
    Domain,
    Special,
}

/// Its number, kind and position in the game.
pub(super) type Known = (u64, Sort, f32, f32, f32);

impl Gate {
    /// Those among points of the site, by kind.
    pub fn among(map: &Map, places: &HashMap<u64, Vec<Place>>) -> Vec<Self> {
        let kinds = places.iter();
        let kinds = kinds.filter_map(|(label, places)| Some((Kind::of_label(*label)?, places)));
        let mut gates: Vec<_> = kinds
            .flat_map(|(kind, all)| all.iter().map(move |place| Self::new(map, kind, *place)))
            .collect();
        if !gates.is_empty() && map.scene == TEYVAT {
            gates.extend(Self::endgame(map));
        }
        gates
    }

    fn endgame(map: &Map) -> impl Iterator<Item = Self> {
        let known = KNOWN.get(&map.scene).into_iter().flatten();
        let known = known.filter(|known| ENDGAME.contains(&known.0));
        known.map(|&(id, _, x, y, z)| Self {
            id: OURS + id,
            kind: Kind::Domain,
            at: map.place([x, y, z]),
            floor: 0,
            numbers: vec![id],
            height: Some(y),
        })
    }

    /// Which one of `ENDGAME` a point is. The site has nothing about it.
    pub fn endgame_number(point: u64) -> Option<u64> {
        point.checked_sub(OURS)
    }

    pub(super) fn new(map: &Map, kind: Kind, place: Place) -> Self {
        let known = KNOWN.get(&map.scene).into_iter().flatten();
        let near = |sort| {
            let near = known.clone().filter(move |known| known.1 == sort);
            let near = near.map(|&(id, _, x, y, z)| {
                let away = map.distance(map.place([x, y, z]), place.at);
                (away, id, y)
            });
            let mut near: Vec<_> = near.filter(|(away, ..)| *away <= REACH).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near
        };
        let elsewhere = DRAWN_ELSEWHERE.iter().find(|(id, _)| *id == place.id);
        let known = elsewhere.and_then(|(_, id)| known.clone().find(|known| known.0 == *id));
        let near = match (known, kind) {
            (Some(&(id, _, _, y, _)), _) => vec![(0., id, y)],
            (_, Kind::Statue) => near(Sort::Statue),
            (_, Kind::Waypoint) => near(Sort::Waypoint),
            (_, Kind::Domain) => near(Sort::Domain),
            (_, Kind::Special(_)) => {
                // Those of an event can be next to it. Some are ordinary ones for the game.
                let mut near = [near(Sort::Special), near(Sort::Waypoint)]
                    .into_iter()
                    .find(|near| !near.is_empty())
                    .unwrap_or_default();
                let closest = near.first().map_or(0., |(away, ..)| *away);
                near.retain(|(away, ..)| *away <= closest + 3.);
                near
            }
        };
        Self {
            id: place.id,
            kind,
            at: place.at,
            floor: place.floor,
            height: near.first().map(|(.., height)| *height),
            numbers: near.into_iter().map(|(_, id, _)| id).collect(),
        }
    }

    /// `None` when nothing tells.
    pub fn is_open(&self, unlocked: Option<&BTreeSet<u64>>) -> Option<bool> {
        let unlocked = unlocked.filter(|_| !self.numbers.is_empty())?;
        Some(self.numbers.iter().any(|id| unlocked.contains(id)))
    }

    /// Whether to show it at all: a special one is a surprise until the player has it.
    pub fn is_known(&self, unlocked: Option<&BTreeSet<u64>>) -> bool {
        let quiet = self.kind.is_special() || Self::endgame_number(self.id).is_some();
        !quiet || self.is_open(unlocked) == Some(true)
    }

    pub(super) fn is_start(&self) -> bool {
        !matches!(self.kind, Kind::Special(label) if SHUT_IN.contains(&label))
    }
}
