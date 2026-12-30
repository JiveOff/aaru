//! A route as its author drew it.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::kinds::{Kind, Kinds, What};
use super::question::{data, one_line};
use crate::map;
use crate::map::guide::{Need, Target};
use crate::map::routes::Walk;
use crate::map::{Map, Place};
use crate::names::Names;

/// A route longer than this is not one.
const MOST_POINTS: usize = 5000;

/// Added to the place in the route of a point that a player put themselves.
const OWN: u64 = 1 << 40;

/// The game's world for a layer of the site, then what to multiply and to add to go from the
/// game to the site: x from `z`, y from `x`. Fitted on their teleport points and the game's:
/// half of them are within 4 m.
const LAYERS: [(u64, u64, [f32; 2], [f32; 2]); 7] = [
    (0, 3, [0.9997, 0.9997], [-338.2, -897.0]),
    (1, 5, [0.9995, 0.9991], [-212.7, -268.5]),
    (2, 6, [1.0029, 1.0012], [-627.8, -807.9]),
    (3, 11, [0.9975, 0.9931], [-3496.3, -1413.2]),
    (7, 101, [0.9998, 0.9984], [474.5, 382.7]),
    (12, 103, [0.9527, 0.9494], [-395.8, -156.8]),
    (14, 102, [0.574, 0.5732], [1462.2, 831.6]),
];

/// A point of the site.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Spot {
    kind: String,
    x: f32,
    y: f32,
    layer: u64,
    count: usize,
}

/// What is kept of all their points.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Points {
    pub(super) mark: Option<String>,
    /// When they were asked, in milliseconds.
    pub(super) asked: i64,
    pub(super) spots: HashMap<u64, Spot>,
}

pub(super) fn spots(answer: &[u8]) -> Result<HashMap<u64, Spot>> {
    #[derive(Deserialize)]
    struct Entry {
        #[serde(rename = "markerId")]
        id: u64,
        value: String,
        x: f32,
        y: f32,
        layer: u64,
        #[serde(default)]
        quantity: Option<f64>,
    }
    // One that is badly written does not take the others away.
    let entries: Vec<Value> = data(answer)?;
    let entries = entries
        .into_iter()
        .filter_map(|entry| Entry::deserialize(entry).ok());
    let spots: HashMap<_, _> = entries
        .map(|entry| {
            let spot = Spot {
                kind: entry.value,
                x: entry.x,
                y: entry.y,
                layer: entry.layer,
                count: entry
                    .quantity
                    .map_or(1, |count| count.clamp(1., 99.) as usize),
            };
            (entry.id, spot)
        })
        .collect();
    ensure!(!spots.is_empty(), "no points");
    Ok(spots)
}

/// A point of a route.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub(super) enum Mark {
    Known(u64),
    /// Put by the player, with a name of their own.
    Own {
        name: String,
        value: String,
        x: f32,
        y: f32,
        layer: u64,
    },
    Unreadable(serde::de::IgnoredAny),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Drawn {
    pub(super) markers: Vec<Mark>,
}

/// A route, with what is at each of its points.
#[derive(Debug, Default)]
pub struct Route {
    /// By world, in the order of the route.
    pub(super) walks: Vec<(u64, Vec<Walk>)>,
    pub targets: Arc<HashMap<u64, Target>>,
    /// How many points could not be found.
    pub missing: usize,
}

fn place(layer: u64, [x, y]: [f32; 2]) -> Option<(&'static Map, [f32; 2])> {
    let known = LAYERS.iter().find(|(known, ..)| *known == layer)?;
    let (_, scene, scale, shift) = known;
    let map = map::of(*scene)?;
    let (west, north) = ((x - shift[0]) / scale[0], (y - shift[1]) / scale[1]);
    let at = map.place([north, 0., west]);
    at.iter().all(|v| v.is_finite()).then_some((map, at))
}

impl Route {
    pub(super) fn new(
        drawn: Drawn,
        spots: &HashMap<u64, Spot>,
        kinds: &Kinds,
        names: &Names,
    ) -> Self {
        let mut route = Self::default();
        let mut targets = HashMap::new();
        // The teleport point that the next stops start from.
        let mut from: Option<(u64, [f32; 2])> = None;
        let mut fresh = true;
        for (i, mark) in drawn.markers.into_iter().take(MOST_POINTS).enumerate() {
            let (id, spot, own) = match mark {
                Mark::Known(id) => (id, spots.get(&id).cloned(), None),
                Mark::Own {
                    name,
                    value,
                    x,
                    y,
                    layer,
                } => {
                    let spot = Spot {
                        kind: value,
                        x,
                        y,
                        layer,
                        count: 1,
                    };
                    (OWN + i as u64, Some(spot), Some(one_line(&name)))
                }
                Mark::Unreadable(_) => (0, None, None),
            };
            let placed = spot.and_then(|spot| Some((place(spot.layer, [spot.x, spot.y])?, spot)));
            let Some(((map, at), spot)) = placed else {
                route.missing += 1;
                continue;
            };
            let kind = kinds.get(&spot.kind);
            if kind.is_some_and(|kind| kind.what == What::Gate) {
                from = Some((map.scene, at));
                fresh = true;
                continue;
            }
            // Already in the route: it is gathered once.
            if targets.contains_key(&id) {
                continue;
            }
            let need = match kind.map(|kind| &kind.what) {
                Some(What::Item(item)) => Need::Gather(*item, spot.count),
                Some(What::Monster(_)) => Need::Pass(spot.count),
                _ if own.is_some() => Need::Reach,
                _ => Need::Pass(spot.count),
            };
            let target = Target {
                need,
                name: kind.map(|kind| kind.name(names)).unwrap_or_default(),
                image: kind.and_then(Kind::image),
                note: own.filter(|name| !name.is_empty()),
            };
            targets.insert(id, target);
            let world = route
                .walks
                .iter()
                .position(|(scene, _)| *scene == map.scene);
            let world = world.unwrap_or_else(|| {
                route.walks.push((map.scene, Vec::new()));
                route.walks.len() - 1
            });
            let walks = &mut route.walks[world].1;
            if fresh || walks.is_empty() {
                let from = from.filter(|(scene, _)| *scene == map.scene);
                let from = from.map(|(_, at)| at);
                walks.push(Walk {
                    from,
                    stops: Vec::new(),
                });
                fresh = false;
            }
            // The site has numbers for its floors, not the same as the official map's.
            let stop = Place { id, at, floor: 0 };
            walks.last_mut().expect("just added").stops.push(stop);
        }
        route.targets = Arc::new(targets);
        route
    }

    /// The world with the most of its stops.
    pub fn main_world(&self) -> Option<&'static Map> {
        let stops = |walks: &[Walk]| walks.iter().map(|walk| walk.stops.len()).sum::<usize>();
        let (scene, _) = self.walks.iter().max_by_key(|(_, walks)| stops(walks))?;
        map::of(*scene)
    }

    pub fn walks(&self, map: &Map) -> Vec<Walk> {
        let walks = self.walks.iter().find(|(scene, _)| *scene == map.scene);
        walks.map(|(_, walks)| walks.clone()).unwrap_or_default()
    }

    /// Steps in the other worlds.
    pub fn elsewhere(&self, map: &Map) -> usize {
        let others = self.walks.iter().filter(|(scene, _)| *scene != map.scene);
        others.map(|(_, walks)| walks.len()).sum()
    }
}
