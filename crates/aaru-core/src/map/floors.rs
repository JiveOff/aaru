//! What is under the ground: its floors, such as B1 and B2, and their plans.
//!
//! The volumes come from the game's files, see `tools/build_floors.py`. The plans are asked to
//! the official map with its points. A floor has its number on that map everywhere here.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::lang::Lang;
use crate::map::Map;
use crate::online::images;
use crate::online::web;

pub(crate) const PLANS: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v2/map/point_group";
/// In metres. The floor stays the same this far outside of it: no blinking on the stairs.
const EDGE: f32 = 3.;
/// Before asking again, when the site did not answer.
const AGAIN: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
#[serde(untagged)]
enum Volume {
    /// Middle and radius.
    Ball {
        ball: [f32; 4],
    },
    /// The bottom and the top, then the middle and the radius seen from above.
    Disc {
        y: [f32; 2],
        disc: [f32; 3],
    },
    Prism {
        y: [f32; 2],
        around: Vec<[f32; 2]>,
    },
    /// A box or a cylinder. `axes`: its rotation, a row after the other.
    Tilted {
        at: [f32; 3],
        axes: [f32; 9],
        half: [f32; 3],
        round: bool,
    },
}

impl Volume {
    /// `edge`: with what is this close to it.
    fn contains(&self, at: [f32; 3], edge: f32) -> bool {
        let level = |[bottom, top]: [f32; 2]| (bottom - edge..=top + edge).contains(&at[1]);
        match self {
            Self::Ball { ball: [x, y, z, r] } => {
                (at[0] - x).hypot(at[1] - y).hypot(at[2] - z) <= r + edge
            }
            Self::Disc { y, disc: [x, z, r] } => {
                level(*y) && (at[0] - x).hypot(at[2] - z) <= r + edge
            }
            Self::Prism { y, around } => level(*y) && is_within(around, [at[0], at[2]], edge),
            Self::Tilted {
                at: middle,
                axes,
                half,
                round,
            } => {
                let from = [0, 1, 2].map(|i| at[i] - middle[i]);
                let [x, y, z] = [0, 1, 2].map(|column| {
                    let turned = (0..3).map(|row| axes[row * 3 + column] * from[row]);
                    turned.sum::<f32>().abs()
                });
                let side = match round {
                    true => x.hypot(z) <= half[0] + edge,
                    false => x <= half[0] + edge && z <= half[2] + edge,
                };
                side && y <= half[1] + edge
            }
        }
    }

    /// In cubic metres, about: to tell the smallest one.
    fn size(&self) -> f32 {
        match self {
            Self::Ball { ball } => 4.2 * ball[3].powi(3),
            Self::Disc { y, disc } => 3.1 * disc[2] * disc[2] * (y[1] - y[0]),
            Self::Prism { y, around } => {
                let ends = sides(around).map(|([ax, az], [bx, bz])| ax * bz - bx * az);
                ends.sum::<f32>().abs() / 2. * (y[1] - y[0])
            }
            Self::Tilted { half, .. } => 8. * half.iter().product::<f32>(),
        }
    }
}

type Side = ([f32; 2], [f32; 2]);

fn sides(around: &[[f32; 2]]) -> impl Iterator<Item = Side> {
    let next = around.iter().cycle().skip(1);
    around.iter().copied().zip(next.copied())
}

fn is_within(around: &[[f32; 2]], [x, z]: [f32; 2], edge: f32) -> bool {
    let crossed = sides(around).filter(|([ax, az], [bx, bz])| {
        (*az > z) != (*bz > z) && x < (bx - ax) * (z - az) / (bz - az) + ax
    });
    crossed.count() % 2 == 1
        || edge > 0.
            && sides(around).any(|([ax, az], [bx, bz])| {
                let (dx, dz) = (bx - ax, bz - az);
                let length = (dx * dx + dz * dz).max(f32::EPSILON);
                let along = (((x - ax) * dx + (z - az) * dz) / length).clamp(0., 1.);
                (x - ax - along * dx).hypot(z - az - along * dz) <= edge
            })
}

struct Layer {
    /// On the official map.
    floor: u64,
    /// The highest one wins.
    priority: i32,
    volumes: Vec<Volume>,
}

impl Layer {
    /// The priority, then the size of the volume: the best is the greatest, then the smallest.
    fn rank(&self, at: [f32; 3], edge: f32) -> Option<(i32, f32)> {
        let around = self.volumes.iter().filter(|v| v.contains(at, edge));
        let size = around.map(Volume::size).min_by(f32::total_cmp)?;
        Some((self.priority, -size))
    }
}

#[derive(Default)]
struct Known {
    /// By scene of the game.
    layers: HashMap<u64, Vec<Layer>>,
    /// As the game writes them: -1 for B1, 2 for L2.
    levels: HashMap<u64, i32>,
}

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct Row {
        floor: u64,
        level: i32,
        priority: i32,
        volumes: Vec<Volume>,
    }
    #[derive(Deserialize)]
    struct Table {
        plans: HashMap<String, HashMap<String, Vec<u64>>>,
    }
    let table: Table =
        toml::from_str(include_str!("../../../../config/floors.toml")).expect("config/floors.toml");
    let number = |text: &str| text.parse::<u64>().expect("a number in config/floors.toml");
    let mut places = HashMap::new();
    for (scene, plans) in &table.plans {
        for (plan, floors) in plans {
            places.extend(floors.iter().map(|f| (*f, (number(scene), number(plan)))));
        }
    }
    let rows: Vec<Row> = serde_json::from_str(include_str!("../../../../data/floors.json"))
        .expect("data/floors.json");
    let mut known = Known::default();
    for row in rows {
        let Some(&(scene, floor)) = places.get(&row.floor) else {
            continue;
        };
        if row.level != 0 {
            known.levels.insert(floor, row.level);
        }
        known.layers.entry(scene).or_default().push(Layer {
            floor,
            priority: row.priority,
            volumes: row.volumes,
        });
    }
    known
});

/// The floor of this place of the game. `None` at the surface. `before`: the floor of who is
/// there, until now.
pub fn at(scene: u64, at: [f32; 3], before: Option<u64>) -> Option<u64> {
    let layers = KNOWN.layers.get(&scene)?;
    let best = |edge: f32, among: Option<u64>| {
        let layers = layers.iter().filter(|l| among.is_none_or(|f| f == l.floor));
        let around = layers.filter_map(|layer| Some((layer.rank(at, edge)?, layer.floor)));
        around.max_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)))
    };
    let now = best(0., None);
    let kept = before.and_then(|floor| best(EDGE, Some(floor)));
    match (kept, now) {
        (Some((kept, floor)), Some((now, _))) if kept.0 >= now.0 => Some(floor),
        (Some((_, floor)), None) => Some(floor),
        _ => now.map(|(_, floor)| floor),
    }
}

/// A floor and its plan.
#[derive(Debug, PartialEq)]
pub struct Floor {
    pub id: u64,
    /// Such as "B1".
    pub label: String,
    pub name: String,
    /// Its left, top, right and bottom on the map.
    pub area: [f32; 4],
    /// Of its plan, for `images`.
    pub image: String,
}

impl Floor {
    /// `margin`: with what is this close to it, on the map.
    pub fn has(&self, at: [f32; 2], margin: f32) -> bool {
        let [left, top, right, bottom] = self.area;
        (left - margin..=right + margin).contains(&at[0])
            && (top - margin..=bottom + margin).contains(&at[1])
    }

    fn size(&self) -> f32 {
        (self.area[2] - self.area[0]) * (self.area[3] - self.area[1])
    }
}

/// Everything under the ground of a map.
#[derive(Debug, Default)]
pub struct Floors {
    /// A place after the other, each with its floors from the highest.
    places: Vec<Vec<Floor>>,
    of_points: HashMap<u64, u64>,
}

impl Floors {
    pub fn get(&self, id: u64) -> Option<&Floor> {
        self.places.iter().flatten().find(|floor| floor.id == id)
    }

    /// This floor, if its plan covers this place of the map.
    pub fn around(&self, id: Option<u64>, at: [f32; 2]) -> Option<&Floor> {
        self.get(id?).filter(|floor| floor.has(at, 0.))
    }

    /// The floor of a point of the official map. `None` at the surface.
    pub fn of_point(&self, id: u64) -> Option<u64> {
        self.of_points.get(&id).copied()
    }

    /// The floors of the place that has this one.
    pub fn beside(&self, id: u64) -> &[Floor] {
        let mut places = self.places.iter();
        let place = places.find(|place| place.iter().any(|floor| floor.id == id));
        place.map_or(&[], Vec::as_slice)
    }

    /// The floors of the smallest place that is there.
    pub fn under(&self, at: [f32; 2]) -> &[Floor] {
        let here = self.places.iter().filter_map(|place| {
            let floors = place.iter().filter(|floor| floor.has(at, 0.));
            let size = floors.map(Floor::size).min_by(f32::total_cmp)?;
            Some((size, place))
        });
        let smallest = here.min_by(|a, b| a.0.total_cmp(&b.0));
        smallest.map_or(&[], |(_, place)| place.as_slice())
    }

    fn read(map: &Map, answer: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        struct Answer {
            data: Option<Data>,
        }
        #[derive(Deserialize)]
        struct Data {
            list: Vec<Place>,
        }
        #[derive(Deserialize)]
        struct Place {
            floors: Vec<Row>,
        }
        #[derive(Deserialize)]
        struct Row {
            id: u64,
            floor_name: String,
            #[serde(default)]
            floor_name_short: String,
            overlay: Option<Overlay>,
            #[serde(default)]
            point_ids: Vec<u64>,
        }
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Overlay {
            url: String,
            l_x: f32,
            l_y: f32,
            r_x: f32,
            r_y: f32,
        }
        let answer: Answer = serde_json::from_slice(answer)?;
        let list = answer.data.context("no floors")?.list;
        let mut floors = Self::default();
        for place in list {
            // The labels of the site are not always in the right order.
            let is_named = |row: &Row| KNOWN.levels.contains_key(&row.id);
            let named = place.floors.iter().any(is_named);
            let mut shown = Vec::new();
            for (i, row) in place.floors.into_iter().enumerate() {
                let Some(plan) = row.overlay else { continue };
                let Some(image) = images::floor_name(&plan.url) else {
                    continue;
                };
                let [left, top] = map.at([plan.l_x, plan.l_y]);
                let [right, bottom] = map.at([plan.r_x, plan.r_y]);
                if !(left < right && top < bottom) {
                    continue;
                }
                let label = match KNOWN.levels.get(&row.id) {
                    Some(level) if *level < 0 => format!("B{}", -level),
                    Some(level) => format!("L{level}"),
                    None if !named || row.floor_name_short.is_empty() => format!("B{}", i + 1),
                    None => row.floor_name_short,
                };
                floors
                    .of_points
                    .extend(row.point_ids.into_iter().map(|point| (point, row.id)));
                shown.push(Floor {
                    id: row.id,
                    name: plain(&row.floor_name).to_owned(),
                    label,
                    area: [left, top, right, bottom],
                    image,
                });
            }
            if !shown.is_empty() {
                shown.sort_by_key(|floor| -height(&floor.label));
                floors.places.push(shown);
            }
        }
        Ok(floors)
    }
}

/// From its label, to sort the floors.
fn height(label: &str) -> i32 {
    let level = label.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0);
    if label.starts_with('B') {
        -level
    } else {
        level
    }
}

/// Without the level that the site often adds: "Abandoned Station_B1", "L5 - Top Level".
fn plain(name: &str) -> &str {
    let is_level = |text: &str| {
        let digits = text.strip_prefix(['B', 'L']);
        digits.is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    };
    let name = match name.rsplit_once('_') {
        Some((name, level)) if is_level(level) => name,
        _ => name,
    };
    match name.split_once(" - ") {
        Some((level, name)) if is_level(level) => name,
        _ => name,
    }
}

enum Asked {
    Asking,
    Failed(Instant),
    Found(Arc<Floors>),
}

static ASKED: LazyLock<Mutex<HashMap<(u64, Lang), Asked>>> = LazyLock::new(Mutex::default);

/// The floors of this map, asked once. `None` until they are there.
pub fn of(map: &'static Map, lang: Lang) -> Option<Arc<Floors>> {
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (map.scene, lang);
    match asked.get(&key) {
        Some(Asked::Found(floors)) => return Some(floors.clone()),
        Some(Asked::Asking) => return None,
        Some(Asked::Failed(at)) if at.elapsed() < AGAIN => return None,
        _ => {}
    }
    asked.insert(key, Asked::Asking);
    drop(asked);
    thread::spawn(move || {
        let found = web::download(&map.address(PLANS, lang)).and_then(|a| Floors::read(map, &a));
        let answer = match found {
            Ok(floors) => Asked::Found(Arc::new(floors)),
            Err(e) => {
                eprintln!("no floors for the map: {e:#}");
                Asked::Failed(Instant::now())
            }
        };
        let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
        asked.insert(key, answer);
    });
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MAPS;
    use std::collections::HashSet;

    #[test]
    fn a_volume_knows_what_it_holds() {
        let prism = Volume::Prism {
            y: [10., 20.],
            around: vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]],
        };
        assert!(prism.contains([5., 15., 5.], 0.));
        assert!(!prism.contains([5., 21., 5.], 0.) && prism.contains([5., 21., 5.], 3.));
        assert!(!prism.contains([12., 15., 5.], 0.) && prism.contains([12., 15., 5.], 3.));
        assert_eq!(prism.size(), 1000.);
        // Lying along x.
        let pipe = Volume::Tilted {
            at: [100., 0., 0.],
            axes: [0., -1., 0., 1., 0., 0., 0., 0., 1.],
            half: [2., 50., 2.],
            round: true,
        };
        assert!(pipe.contains([145., 0., 1.], 0.));
        assert!(!pipe.contains([100., 45., 0.], 0.));
    }

    #[test]
    fn finds_the_floor_and_stays_on_it_near_its_edge() {
        let layers = &KNOWN.layers[&3];
        let single = layers.iter().find_map(|layer| match &layer.volumes[..] {
            [Volume::Prism { y, around }] => {
                let count = around.len() as f32;
                let middle = [0, 1].map(|i| around.iter().map(|p| p[i]).sum::<f32>() / count);
                let alone = |up: f32| at(3, [middle[0], up, middle[1]], None);
                (alone(y[1] - 0.5) == Some(layer.floor) && alone(y[1] + 1.).is_none())
                    .then_some((layer.floor, [middle[0], y[1] + 1., middle[1]]))
            }
            _ => None,
        });
        let (floor, above) = single.expect("a floor under the surface");
        assert_eq!(at(3, above, Some(floor)), Some(floor));
        assert_eq!(
            at(3, [above[0], above[1] + EDGE, above[2]], Some(floor)),
            None
        );
        // Another world has nothing there.
        assert_eq!(at(5, above, Some(floor)), None);
    }

    #[test]
    fn reads_the_floors_of_the_site() {
        let answer = br#"{"retcode":0,"data":{"list":[
            {"id":1,"floors":[
                {"id":9001,"floor_name":"L1 - Cellar","floor_name_short":"B2","point_ids":[7,8],
                 "overlay":{"url":"https://act-upload.hoyoverse.com/map_manage/20250101/ab_12.png",
                            "l_x":-100,"l_y":-50,"r_x":100,"r_y":50}},
                {"id":9000,"floor_name":"Station_B1","point_ids":[9],"floor_name_short":"B1",
                 "overlay":{"url":"https://act.hoyoverse.com/map_manage/20250101/cd.png",
                            "l_x":0,"l_y":0,"r_x":10,"r_y":10}}]},
            {"id":2,"floors":[
                {"id":9002,"floor_name":"Nowhere","overlay":{"url":"https://example.com/a.png"}},
                {"id":9003,"floor_name":"No plan","overlay":null}]}]}}"#;
        let floors = Floors::read(&MAPS[0], answer).unwrap();
        let middle = MAPS[0].at([0., 0.]);
        let names = |floors: &[Floor]| {
            let names = floors.iter().map(|f| format!("{} {}", f.label, f.name));
            names.collect::<Vec<_>>()
        };
        assert_eq!(names(floors.under(middle)), ["B1 Cellar", "B2 Station"]);
        assert!(floors.under(MAPS[0].at([500., 0.])).is_empty());
        assert_eq!(floors.of_point(8), Some(9001));
        assert_eq!(floors.of_point(1), None);
        assert_eq!(floors.get(9001).unwrap().image, "floors/f-20250101-ab_12");
        assert!(floors.get(9002).is_none() && floors.beside(9003).is_empty());
        assert!(Floors::read(&MAPS[0], br#"{"retcode":-1,"data":null}"#).is_err());
    }

    #[test]
    fn the_name_goes_without_its_level() {
        assert_eq!(plain("Abandoned Station_B1"), "Abandoned Station");
        assert_eq!(plain("L5 - Top Level"), "Top Level");
        assert_eq!(plain("Mural - 1"), "Mural - 1");
    }

    /// With the answers of the site in a folder: `FLOORS=/tmp/m cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the site's answers"]
    fn every_floor_has_its_label() {
        let folder = std::env::var("FLOORS").unwrap();
        for map in &MAPS {
            let Ok(answer) = std::fs::read(format!("{folder}/g{}.json", map.id)) else {
                continue;
            };
            for place in Floors::read(map, &answer).unwrap().places {
                let labels: HashSet<_> = place.iter().map(|f| &f.label).collect();
                if labels.len() < place.len() {
                    println!("{place:#?}");
                }
            }
        }
    }
}
