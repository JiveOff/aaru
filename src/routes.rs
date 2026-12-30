//! Routes to gather a material: from a teleport point, what to pick up in which order, then
//! the next teleport point.
//!
//! HoYoverse's map recommends some for Teyvat's specialties, which leave out part of the
//! points. Aaru makes its own from all of them, for any material. Both are flat: the site
//! gives the floor of what is underground, and never a height.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::lang::Lang;
use crate::map::{Map, Place, Point};
use crate::water::Water;
use crate::web;

/// Of the site: the teleport points, the specialties of each region and the ores.
const LANDMARKS: u64 = 1;
pub const SPECIALTIES: u64 = 10;
pub const ORES: u64 = 11;

const SHARED: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v2/map/get_recommend_path";
const SPOTS: &str =
    "https://sg-public-api.hoyolab.com/common/map_user/ys_obc/v2/map/spot_kind/get_share_map_spots";
const FLOORS: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v2/map/point_group";

/// In metres. Points closer than this are gathered in one go.
const APART: f32 = 130.;
/// A teleport takes as long as this walk: opening the map, choosing, loading.
const TELEPORT: f32 = 60.;
/// About a minute and a half of running. Farther than this from every teleport point that the
/// player has, what is beside a locked one waits for it. With all of them, 95 % of the steps
/// of each of the 18 kinds measured start within 450 m.
const FAR: f32 = 600.;
/// What can be swum in one go: about ten seconds of the fast swim, which empties the 100 of
/// stamina of a new account. Beyond, each metre of water counts as many more.
const RIVER: f32 = 60.;
const SWIM: f32 = 20.;
/// How far the site's teleport points, placed by hand, can be from the game's. The farthest
/// is at 28 m.
const REACH: f32 = 35.;
/// The same for those of a player's route, placed by other hands. 95 % are within 15 m.
const MARKED: f32 = 60.;
/// The iron of Teyvat would take hundreds of steps: only the best ones.
const MOST_STEPS: usize = 60;
const TRIED: usize = 4;
/// The closest ones can all be across the water.
const LOOKED: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Statue,
    Waypoint,
    Domain,
    /// One of `SPECIALS`, by its number on the site.
    Special(u64),
}

/// The other places to teleport to that the site knows, by its number for them, with their icon.
/// They come with a quest: nothing must show them before.
const SPECIALS: [(u64, &str); 18] = [
    // Nod-Krai Meeting Point.
    (
        693,
        "labels/w-20260715-999b164dfe2839f138df178fb5327423_4211484202869230753",
    ),
    // The Alcor.
    (
        319,
        "labels/w-20240726-4a0f9e1667273d98ebe66fdfb99b331d_4041655545632778907",
    ),
    // Jade Chamber.
    (
        338,
        "labels/w-20240726-5f447e0aa6631d19cddaa725ac504871_8968142801522331020",
    ),
    // Fortress of Meropide.
    (
        761,
        "labels/w-20250908-b46f02fac298898fddb44a5f9852ea58_1420051285049065026",
    ),
    // Palais Mermonia.
    (
        517,
        "labels/w-20241017-fab55fb8ec3cca5cc6341d7cc4cf0377_4822961574418951602",
    ),
    // Tonatiuh.
    (
        658,
        "labels/w-20241122-34a1f0dae64d2cf3da9d4a0e299eafe0_7164719585206860417",
    ),
    // Obsidian Totem Pole.
    (
        659,
        "labels/w-20241122-bf19b26f8ab7d68d46cb3410088ac88b_2431260076850028149",
    ),
    // Canotila.
    (
        685,
        "labels/w-20250421-434886db91cc8ae7cb5f203e26355fb9_6564090287739206640",
    ),
    // Narzissenkreuz Ordo.
    (
        686,
        "labels/w-20250425-434886db91cc8ae7cb5f203e26355fb9_8807361944943701473",
    ),
    // Memory Core.
    (
        790,
        "labels/w-20260309-b3064cd8fb67848222d8db10406cc199_1500099385836242654",
    ),
    // Snezhnaya Meeting Point.
    (
        518,
        "labels/w-20260715-b66cc814ca8ad14429821888a4494d32_1961356929106993092",
    ),
    // High-Speed Transit Station.
    (
        821,
        "labels/w-20260602-8c9123c2d9f6f72527325f0564890161_7126515557255377979",
    ),
    // Space Lifeform Capture Station.
    (
        822,
        "labels/w-20260602-ff32dd4ac0045be44c9eff42290c9282_7993926288901368598",
    ),
    // Hidden Dwelling.
    (
        831,
        "labels/w-20260707-589ba4b65bf2c554863a8b012ea5f180_3004371925445343510",
    ),
    // Special Recruitment Project.
    (
        192,
        "labels/w-20260715-bb6b48a4636228e836995740bfc773b1_138319309918598142",
    ),
    // Zapolyarny Palace.
    (
        830,
        "labels/w-20261009-2446e7e7eca735a183ecee5b1207d969_1208059173427126120",
    ),
    // Novokitezhgrad.
    (
        832,
        "labels/w-20261105-c7b7396e22852977fe1cd06a6b3e8237_2146215123755941050",
    ),
    // Palace of Glacial Reflections.
    (
        887,
        "labels/w-20261105-04923ce94c6dfa1c8bebbbb190389dc2_138827448140308918",
    ),
];

/// Domains that the site leaves out, by their number in the game: the Spiral Abyss, the Imaginarium
/// Theater and the Stygian Onslaught.
pub const ENDGAME: [u64; 3] = [45, 1218, 1628];
/// Added to these numbers to name them among the points of the site, whose own are smaller.
const OURS: u64 = 1 << 40;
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

impl Kind {
    pub const COMMON: [Self; 3] = [Self::Statue, Self::Waypoint, Self::Domain];

    /// Its icon on the official map, for `images`.
    pub fn image(self) -> &'static str {
        match self {
            Self::Statue => "labels/w-20240726-c59585d1fabc9c22ad3fcf94e1622aa8_357413506633071859",
            Self::Waypoint => {
                "labels/w-20240726-7d650757c10b70cb42189f7fca0c9778_7547860493386240880"
            }
            Self::Domain => {
                "labels/w-20240726-3a8e4a03a49bae0a6cbab041c69fa282_5293688420901461881"
            }
            Self::Special(label) => {
                let special = SPECIALS.iter().find(|(known, _)| *known == label);
                special.map_or(Self::Waypoint.image(), |(_, image)| image)
            }
        }
    }

    /// From the number of a kind of points on the site.
    pub fn of_label(label: u64) -> Option<Self> {
        Some(match label {
            2 => Self::Statue,
            3 => Self::Waypoint,
            154 => Self::Domain,
            _ if SPECIALS.iter().any(|(known, _)| *known == label) => Self::Special(label),
            _ => return None,
        })
    }

    pub fn is_special(self) -> bool {
        matches!(self, Self::Special(_))
    }
}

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
    numbers: Vec<u64>,
    pub height: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    Statue,
    Waypoint,
    Domain,
    Special,
}

/// Its number, kind and position in the game.
type Known = (u64, Sort, f32, f32, f32);

static KNOWN: LazyLock<HashMap<u64, Vec<Known>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/teleports.json")).expect("data/teleports.json")
});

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

    fn new(map: &Map, kind: Kind, place: Place) -> Self {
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

    fn is_start(&self) -> bool {
        !matches!(self.kind, Kind::Special(label) if SHUT_IN.contains(&label))
    }
}

/// What separates two places.
#[derive(Clone, Copy)]
struct Ground<'a> {
    map: &'a Map,
    /// `None` below the surface, or when it is not known.
    water: Option<&'a Water>,
}

impl Ground<'_> {
    fn on(self, floor: u64) -> Self {
        let water = self.water.filter(|_| floor == 0);
        Self { water, ..self }
    }

    /// In metres, more than the straight line when it goes across water.
    fn walk(&self, a: [f32; 2], b: [f32; 2]) -> f32 {
        let away = self.map.distance(a, b);
        let Some(water) = self.water.filter(|_| away > RIVER) else {
            return away;
        };
        let wet = water.between(a, b) / self.map.detail();
        away + if wet > RIVER { wet * SWIM } else { 0. }
    }

    fn nearest<'g>(&self, gates: &[&'g Gate], at: [f32; 2]) -> Option<(f32, &'g Gate)> {
        let straight = gates.iter().map(|g| (self.map.distance(g.at, at), *g));
        let mut straight: Vec<_> = straight.collect();
        straight.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f32, &Gate)> = None;
        for (away, gate) in straight {
            // A walk is never shorter than the straight line.
            if best.is_some_and(|(best, _)| best <= away) {
                break;
            }
            let walk = self.walk(gate.at, at);
            if best.is_none_or(|(best, _)| walk < best) {
                best = Some((walk, gate));
            }
        }
        best
    }
}

/// One walk without a teleport.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// `None` when the player has none near enough.
    pub start: Option<Gate>,
    /// A closer one, still locked. Without a start, the one to unlock first.
    pub locked: Option<Gate>,
    pub stops: Vec<Place>,
    /// In metres, in a straight line from one stop to the next.
    pub length: f32,
}

impl Step {
    fn new(ground: Ground, start: Option<&Gate>, stops: Vec<Place>, gates: &Gates) -> Self {
        let map = ground.map;
        let first = stops[0];
        let from = start.map(|gate| ground.walk(gate.at, first.at));
        // Worth unlocking: it would save a teleport's worth of walk.
        let closer = gates.locked.iter().filter(|gate| gate.floor == first.floor);
        let closer: Vec<_> = closer.copied().collect();
        let closer = ground.nearest(&closer, first.at);
        let closer = closer.filter(|(away, _)| from.is_none_or(|from| away + TELEPORT < from));
        let between = stops.windows(2).map(|w| map.distance(w[0].at, w[1].at));
        let straight = start.map(|gate| map.distance(gate.at, first.at));
        Self {
            start: start.cloned(),
            locked: closer.map(|(_, gate)| gate.clone()),
            length: straight.unwrap_or_default() + between.sum::<f32>(),
            stops,
        }
    }

    /// What is only worth going to once this teleport point is unlocked.
    fn later(map: &Map, gate: &Gate, stops: Vec<Place>) -> Self {
        Self {
            start: None,
            locked: Some(gate.clone()),
            length: length(Ground { map, water: None }, gate.at, &stops),
            stops,
        }
    }

    /// The player has to unlock a teleport point first.
    pub fn is_locked(&self) -> bool {
        self.start.is_none() && self.locked.is_some()
    }

    /// Metres for each thing to gather.
    fn price(&self) -> f32 {
        (self.length + TELEPORT) / self.stops.len() as f32
    }
}

struct Gates<'a> {
    open: Vec<&'a Gate>,
    locked: Vec<&'a Gate>,
}

impl<'a> Gates<'a> {
    /// `unlocked`: `None` when nothing was ever read, and all of them count as open. Else, one
    /// that Aaru knows nothing of is left out: it could be in a region that is still closed.
    fn new(all: &'a [Gate], unlocked: Option<&BTreeSet<u64>>) -> Self {
        let all = all.iter();
        let all = all.filter(|gate| gate.is_start() && gate.is_known(unlocked));
        let state = |wanted| {
            let gates = all.clone();
            let gates = gates.filter(move |gate| gate.is_open(unlocked) == Some(wanted));
            gates.collect()
        };
        Self {
            open: unlocked.map_or_else(|| all.clone().collect(), |_| state(true)),
            locked: state(false),
        }
    }

    /// The one to unlock before going there.
    fn before(&self, ground: Ground, place: &Place) -> Option<&'a Gate> {
        let ground = ground.on(place.floor);
        let open = ground.nearest(&on(&self.open, place.floor), place.at);
        let open = open.map_or(f32::MAX, |(away, _)| away);
        if open <= FAR {
            return None;
        }
        let locked = ground.nearest(&on(&self.locked, place.floor), place.at);
        let closer = locked.filter(|(away, _)| away + TELEPORT < open);
        closer.map(|(_, gate)| gate)
    }
}

/// On this floor. Else on any: the way down is not known.
fn on<'a>(gates: &[&'a Gate], floor: u64) -> Vec<&'a Gate> {
    let same = gates.iter().filter(|gate| gate.floor == floor);
    let same: Vec<_> = same.copied().collect();
    if same.is_empty() {
        gates.to_vec()
    } else {
        same
    }
}

/// Whether the player can go to one of these places from a teleport point that they have.
pub fn is_near(
    map: &Map,
    places: &[Place],
    gates: &[Gate],
    unlocked: Option<&BTreeSet<u64>>,
) -> bool {
    // The water would take too long for a whole list.
    let ground = Ground { map, water: None };
    let gates = Gates::new(gates, unlocked);
    let mut places = places.iter();
    places.any(|place| gates.before(ground, place).is_none())
}

/// Aaru's own, the most worthwhile steps first, then those that wait for a teleport point.
/// A step never goes to another floor.
pub fn compute(
    map: &Map,
    places: &[Place],
    gates: &[Gate],
    unlocked: Option<&BTreeSet<u64>>,
    water: Option<&Water>,
) -> Vec<Step> {
    let ground = Ground { map, water };
    let gates = Gates::new(gates, unlocked);
    let mut floors: BTreeMap<u64, Vec<Place>> = BTreeMap::new();
    for place in places {
        floors.entry(place.floor).or_default().push(*place);
    }
    let mut steps = Vec::new();
    for (floor, places) in floors {
        let ground = ground.on(floor);
        // Those that the player can go to, then those that wait for a teleport point.
        let mut parts: [Vec<(&Gate, Vec<Place>)>; 2] = Default::default();
        for group in groups(ground, places) {
            // Together: a field whose edge is near enough is not cut in two.
            let mut each = group.iter();
            let later = each.all(|place| gates.before(ground, place).is_some());
            let starts = on(if later { &gates.locked } else { &gates.open }, floor);
            let (_, stops) = tour(ground, group, &starts);
            for stops in cut(ground, stops, &starts) {
                // Alone, a part can have a better order, and a better start.
                let (start, stops) = tour(ground, stops, &starts);
                match start {
                    Some(start) => parts[usize::from(later)].push((start, stops)),
                    None => steps.push(Step::new(ground, None, stops, &gates)),
                }
            }
        }
        let [ready, waiting] = parts.map(|parts| join(ground, parts));
        let ready = ready.into_iter();
        steps.extend(ready.map(|(start, stops)| Step::new(ground, Some(start), stops, &gates)));
        let waiting = waiting.into_iter();
        steps.extend(waiting.map(|(start, stops)| Step::later(map, start, stops)));
    }
    let order = |step: &Step| (step.is_locked(), step.price());
    steps.sort_by(|a, b| {
        let (a, b) = (order(a), order(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    steps.truncate(MOST_STEPS);
    steps
}

/// Those that can be reached from each other by walks of `APART` at most.
fn groups(ground: Ground, mut left: Vec<Place>) -> Vec<Vec<Place>> {
    let mut groups = Vec::new();
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut looked = 0;
        while let Some(from) = group.get(looked).copied() {
            looked += 1;
            let near = |place: &mut Place| {
                ground.map.distance(from.at, place.at) <= APART
                    && ground.walk(from.at, place.at) <= APART
            };
            group.extend(left.extract_if(.., near));
        }
        groups.push(group);
    }
    groups
}

/// The best start among the closest ones, and the order from there.
fn tour<'a>(
    ground: Ground,
    stops: Vec<Place>,
    open: &[&'a Gate],
) -> (Option<&'a Gate>, Vec<Place>) {
    let starts = open.iter().copied();
    let starts = closest(starts, LOOKED, |gate| {
        let each = stops.iter().map(|s| ground.map.distance(gate.at, s.at));
        each.fold(f32::MAX, f32::min)
    });
    let starts = closest(starts.into_iter(), TRIED, |gate| {
        let each = stops.iter().map(|stop| ground.walk(gate.at, stop.at));
        each.fold(f32::MAX, f32::min)
    });
    let between = walks(ground, &stops);
    let tours = starts.into_iter().map(|gate| {
        let order = order(ground, gate.at, &stops, &between);
        (length(ground, gate.at, &order), gate, order)
    });
    match tours.min_by(|a, b| a.0.total_cmp(&b.0)) {
        Some((_, gate, order)) => (Some(gate), order),
        None => {
            let first = stops.first().map_or([0.; 2], |stop| stop.at);
            (None, order(ground, first, &stops, &between))
        }
    }
}

/// The closest ones to something.
fn closest<'a>(
    gates: impl Iterator<Item = &'a Gate>,
    count: usize,
    away: impl Fn(&Gate) -> f32,
) -> Vec<&'a Gate> {
    let mut gates: Vec<_> = gates.map(|gate| (away(gate), gate)).collect();
    gates.sort_by(|a, b| a.0.total_cmp(&b.0));
    gates
        .into_iter()
        .take(count)
        .map(|(_, gate)| gate)
        .collect()
}

fn length(ground: Ground, from: [f32; 2], stops: &[Place]) -> f32 {
    let mut last = from;
    let each = stops
        .iter()
        .map(|stop| ground.walk(std::mem::replace(&mut last, stop.at), stop.at));
    each.sum()
}

/// From each stop to each other. Looking for water takes time: once for each pair.
fn walks(ground: Ground, stops: &[Place]) -> Vec<Vec<f32>> {
    let mut walks = vec![vec![0.; stops.len()]; stops.len()];
    for a in 0..stops.len() {
        for b in 0..a {
            let walk = ground.walk(stops[a].at, stops[b].at);
            (walks[a][b], walks[b][a]) = (walk, walk);
        }
    }
    walks
}

/// Always the closest one next, then without the crossings. `between`: see `walks`.
fn order(ground: Ground, from: [f32; 2], stops: &[Place], between: &[Vec<f32>]) -> Vec<Place> {
    // The start comes first.
    let from: Vec<f32> = stops
        .iter()
        .map(|stop| ground.walk(from, stop.at))
        .collect();
    let walk = |a: usize, b: usize| match a {
        0 => from[b - 1],
        _ => between[a - 1][b - 1],
    };
    let mut left: Vec<usize> = (1..=stops.len()).collect();
    let mut path = vec![0];
    while !left.is_empty() {
        let last = path[path.len() - 1];
        let each = left.iter().map(|stop| walk(last, *stop));
        let next = each.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
        path.push(left.swap_remove(next.map_or(0, |(i, _)| i)));
    }
    // Turning a part of the path around: until nothing gets better.
    for _ in 0..40 {
        let mut better = false;
        for i in 1..path.len() {
            for j in i + 1..path.len() {
                let (a, b, c) = (path[i - 1], path[i], path[j]);
                let after = path.get(j + 1);
                let before = walk(a, b) + after.map_or(0., |d| walk(c, *d));
                let turned = walk(a, c) + after.map_or(0., |d| walk(b, *d));
                if turned + 0.1 < before {
                    path[i..=j].reverse();
                    better = true;
                }
            }
        }
        if !better {
            break;
        }
    }
    path[1..].iter().map(|stop| stops[stop - 1]).collect()
}

/// Two steps in one, on foot, where it is shorter than a teleport and the walk from there. The
/// ones that save the most first.
fn join<'a>(ground: Ground, parts: Vec<(&'a Gate, Vec<Place>)>) -> Vec<(&'a Gate, Vec<Place>)> {
    let mut parts: Vec<Option<_>> = parts.into_iter().map(Some).collect();
    // What joining the second one to the first one saves.
    let mut saved: HashMap<(usize, usize), (f32, Vec<Place>)> = HashMap::new();
    let mut changed: Vec<usize> = (0..parts.len()).collect();
    loop {
        for a in std::mem::take(&mut changed) {
            for b in 0..parts.len() {
                for (a, b) in [(a, b), (b, a)] {
                    let (Some(to), Some(from)) = (&parts[a], &parts[b]) else {
                        continue;
                    };
                    if a != b
                        && let Some(joined) = insert(ground, to, from)
                    {
                        saved.insert((a, b), joined);
                    }
                }
            }
        }
        let best = saved.iter().max_by(|a, b| {
            let by_place = || b.0.cmp(a.0);
            a.1.0.total_cmp(&b.1.0).then_with(by_place)
        });
        let Some((&(a, b), _)) = best else {
            return parts.into_iter().flatten().collect();
        };
        let (_, stops) = saved.remove(&(a, b)).expect("just found");
        saved.retain(|(c, d), _| ![a, b].iter().any(|gone| gone == c || gone == d));
        parts[b] = None;
        if let Some((start, joined)) = &mut parts[a] {
            // All of them together can have a better order.
            let between = walks(ground, &stops);
            let better = order(ground, start.at, &stops, &between);
            let shorter = length(ground, start.at, &better) < length(ground, start.at, &stops);
            *joined = if shorter { better } else { stops };
        }
        changed.push(a);
    }
}

/// The stops of the second one where they fit best among those of the first one, and how many
/// metres that saves. `None` when a teleport is as fast.
fn insert(
    ground: Ground,
    (start, to): &(&Gate, Vec<Place>),
    (other, from): &(&Gate, Vec<Place>),
) -> Option<(f32, Vec<Place>)> {
    let (first, last) = (from.first()?, from.last()?);
    let alone = TELEPORT + ground.walk(other.at, first.at);
    let ways = (0..=to.len()).flat_map(|i| [(i, false), (i, true)]);
    let added = |(i, turned): (usize, bool), walk: &dyn Fn([f32; 2], [f32; 2]) -> f32| {
        let before = i.checked_sub(1).map_or(start.at, |i| to[i].at);
        let (enter, leave) = if turned { (last, first) } else { (first, last) };
        let after = to.get(i).map_or(0., |after| {
            walk(leave.at, after.at) - walk(before, after.at)
        });
        walk(before, enter.at) + after
    };
    // Looking for water takes time: not for what is too far anyway.
    let straight = |a, b| ground.map.distance(a, b);
    let near = ways.filter(|way| match ground.water {
        // The way that it replaces can be the one across the water.
        Some(_) => {
            let (i, _) = *way;
            let before = i.checked_sub(1).map_or(start.at, |i| to[i].at);
            straight(before, first.at).min(straight(before, last.at)) < alone
        }
        None => added(*way, &straight) < alone,
    });
    let costs = near.map(|way| (added(way, &|a, b| ground.walk(a, b)), way));
    let (cost, (i, turned)) = costs.min_by(|a, b| a.0.total_cmp(&b.0))?;
    (cost < alone).then(|| {
        let mut stops = to.clone();
        let mut from = from.clone();
        if turned {
            from.reverse();
        }
        stops.splice(i..i, from);
        (alone - cost, stops)
    })
}

/// Where a teleport is faster than the walk.
fn cut(ground: Ground, stops: Vec<Place>, open: &[&Gate]) -> Vec<Vec<Place>> {
    let mut parts: Vec<Vec<Place>> = Vec::new();
    for stop in stops {
        let last = parts.last().and_then(|part| part.last());
        let walk = last.map(|last| ground.walk(last.at, stop.at));
        let teleport = ground
            .nearest(open, stop.at)
            .map(|(away, _)| away + TELEPORT);
        match parts.last_mut() {
            Some(part) if walk.zip(teleport).is_none_or(|(walk, there)| walk <= there) => {
                part.push(stop);
            }
            _ => parts.push(vec![stop]),
        }
    }
    parts
}

/// A route recommended by the site, before its steps are asked.
#[derive(Clone, Debug, PartialEq)]
struct Shared {
    path: String,
    share: String,
    index: u64,
}

/// A step as a player made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    /// The teleport point that they say to start from.
    pub from: Option<[f32; 2]>,
    /// In the order to go, one at least.
    pub stops: Vec<Place>,
}

/// What the routes of a map are made of.
#[derive(Debug, Default)]
pub struct Atlas {
    pub gates: Vec<Gate>,
    /// By kind of points on the site.
    shared: HashMap<u64, Shared>,
    floors: HashMap<u64, String>,
}

impl Atlas {
    pub fn ask(map: &Map, lang: Lang) -> Result<Self> {
        let gates = Gate::among(map, &map.ask_places(LANDMARKS)?);
        ensure!(!gates.is_empty(), "no teleport points");
        // Both can be missing: the routes of Aaru do without.
        let shared = web::download(&map.address(SHARED, lang)).and_then(|a| shared(&a));
        let floors = web::download(&map.address(FLOORS, lang)).and_then(|a| floors(&a));
        for e in [shared.as_ref().err(), floors.as_ref().err()]
            .into_iter()
            .flatten()
        {
            eprintln!("incomplete routes: {e:#}");
        }
        Ok(Self {
            gates,
            shared: shared.unwrap_or_default(),
            floors: floors.unwrap_or_default(),
        })
    }

    pub fn has_official(&self, label: u64) -> bool {
        self.shared.contains_key(&label)
    }

    /// The name of a floor, such as "B1". Empty at the surface.
    pub fn floor(&self, id: u64) -> &str {
        self.floors.get(&id).map_or("", String::as_str)
    }

    /// The route recommended by the site. `places`: what the map has now, as some of its
    /// points are gone.
    pub fn ask_official(&self, map: &Map, label: u64, places: &[Place]) -> Result<Vec<Vec<Place>>> {
        let shared = self.shared.get(&label).context("no route for it")?;
        let question = serde_json::json!({
            "map_id": map.id.to_string(),
            "path_id": shared.path,
            "share_id": shared.share,
            "index": shared.index,
            "app_sn": "ys_obc",
            "lang": "en-us",
        });
        let steps = sections(map, &web::ask(SPOTS, &question)?, places)?;
        ensure!(!steps.is_empty(), "an empty route");
        Ok(steps)
    }

    /// With a start that the player has. Those without one come last.
    pub fn start(
        &self,
        map: &Map,
        steps: &[Vec<Place>],
        unlocked: Option<&BTreeSet<u64>>,
        water: Option<&Water>,
    ) -> Vec<Step> {
        let ground = Ground { map, water };
        let gates = Gates::new(&self.gates, unlocked);
        let step = |stops: &Vec<Place>| {
            if let Some(gate) = gates.before(ground, &stops[0]) {
                return Step::later(map, gate, stops.clone());
            }
            let ground = ground.on(stops[0].floor);
            let start = ground.nearest(&on(&gates.open, stops[0].floor), stops[0].at);
            Step::new(ground, start.map(|(_, gate)| gate), stops.clone(), &gates)
        };
        let mut steps: Vec<_> = steps.iter().map(step).collect();
        steps.sort_by_key(Step::is_locked);
        steps
    }

    /// The steps of a player's route, in their order and from the teleport points they chose.
    /// Where the one who follows it does not have one, from the nearest of theirs.
    pub fn follow(
        &self,
        map: &Map,
        walks: Vec<Walk>,
        unlocked: Option<&BTreeSet<u64>>,
    ) -> Vec<Step> {
        let ground = Ground { map, water: None };
        let all: Vec<_> = self.gates.iter().collect();
        let open = Gates::new(&self.gates, unlocked).open;
        let step = |walk: Walk| {
            let marked = walk.from.and_then(|from| ground.nearest(&all, from));
            let marked = marked.filter(|(away, _)| *away <= MARKED);
            let marked = marked.map(|(_, gate)| gate);
            let locked = marked.filter(|gate| gate.is_open(unlocked) == Some(false));
            let first = walk.stops[0].at;
            let near = || {
                let near = ground.nearest(&open, first);
                near.filter(|(away, _)| *away <= FAR).map(|(_, gate)| gate)
            };
            let start = marked.filter(|_| locked.is_none()).or_else(near);
            let from = start.map_or(first, |gate| gate.at);
            Step {
                start: start.cloned(),
                locked: locked.filter(|gate| gate.is_known(unlocked)).cloned(),
                length: length(ground, from, &walk.stops),
                stops: walk.stops,
            }
        };
        walks.into_iter().map(step).collect()
    }
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
}

fn data<T: serde::de::DeserializeOwned>(answer: &[u8]) -> Result<T> {
    let answer: Answer<T> = serde_json::from_slice(answer)?;
    answer.data.context("no answer")
}

fn shared(answer: &[u8]) -> Result<HashMap<u64, Shared>> {
    #[derive(Deserialize)]
    struct Data {
        list: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        path_id: String,
        main_label_id: u64,
        /// The page of the site, with what to ask in its parameters.
        url: String,
    }
    let mut routes = HashMap::new();
    for entry in data::<Data>(answer)?.list {
        let parameters = entry.url.rsplit('?').next().unwrap_or_default();
        let get = |name: &str| {
            let mut all = parameters.split('&').filter_map(|p| p.split_once('='));
            all.find(|(known, _)| *known == name)
                .map(|(_, value)| value)
        };
        let share = get("share_id").unwrap_or_default().to_owned();
        let index = get("index").and_then(|index| index.parse().ok());
        let route = Shared {
            path: entry.path_id,
            share,
            index: index.unwrap_or_default(),
        };
        routes.entry(entry.main_label_id).or_insert(route);
    }
    Ok(routes)
}

/// The site writes its numbers in both ways.
#[derive(Deserialize)]
#[serde(untagged)]
enum Number {
    Digits(u64),
    Text(String),
}

impl Number {
    fn get(&self) -> Option<u64> {
        match self {
            Self::Digits(number) => Some(*number),
            Self::Text(text) => text.parse().ok(),
        }
    }
}

fn floors(answer: &[u8]) -> Result<HashMap<u64, String>> {
    #[derive(Deserialize)]
    struct Data {
        list: Vec<Building>,
    }
    #[derive(Deserialize)]
    struct Building {
        floors: Vec<Floor>,
    }
    #[derive(Deserialize)]
    struct Floor {
        id: u64,
        floor_name: String,
    }
    let floors = data::<Data>(answer)?.list.into_iter();
    let floors = floors.flat_map(|building| building.floors);
    // The site writes "Abandoned Station_B1".
    Ok(floors
        .map(|floor| (floor.id, floor.floor_name.replace('_', " ")))
        .collect())
}

/// The walks of a route. A teleport point in the middle of one starts another.
fn sections(map: &Map, answer: &[u8], places: &[Place]) -> Result<Vec<Vec<Place>>> {
    #[derive(Deserialize)]
    struct Data {
        path: Path,
    }
    #[derive(Deserialize)]
    struct Path {
        sections: Vec<Section>,
    }
    #[derive(Deserialize)]
    struct Section {
        #[serde(default)]
        relation: Vec<Link>,
        #[serde(default)]
        system_points: Vec<Point>,
    }
    #[derive(Deserialize)]
    struct Link {
        start_id: Number,
        end_id: Number,
    }
    let places: HashMap<u64, Place> = places.iter().map(|p| (p.id, *p)).collect();
    let mut steps = Vec::new();
    for section in data::<Data>(answer)?.path.sections {
        let points: HashMap<u64, Point> =
            section.system_points.iter().map(|p| (p.id, *p)).collect();
        let links = section.relation.iter();
        let links = links.filter_map(|l| Some((l.start_id.get()?, l.end_id.get()?)));
        let links: Vec<(u64, u64)> = links.collect();
        // One after the other: no route seen has a branch.
        let first = links.first().map(|(start, _)| *start);
        let path: Vec<u64> = if links.is_empty() {
            section.system_points.iter().map(|p| p.id).collect()
        } else {
            let ends = links.iter().map(|(_, end)| *end);
            first.into_iter().chain(ends).collect()
        };
        let mut stops = Vec::new();
        for point in path.iter().filter_map(|id| points.get(id)) {
            if Kind::of_label(point.label_id).is_some() {
                steps.push(std::mem::take(&mut stops));
            } else if let Some(place) = places.get(&point.id) {
                debug_assert!(map.distance(place.at, map.point(point)) < 100.);
                stops.push(*place);
            }
        }
        steps.push(stops);
    }
    steps.retain(|stops| !stops.is_empty());
    Ok(steps)
}

/// The item that a kind of points of the site gives, for its specialties and its ores: their
/// names are not always the same in the game.
#[rustfmt::skip]
static ITEMS: [(u64, u64); 72] = [
    (29, 100022), (30, 100027), (31, 100056), (32, 100031), (33, 100055), (34, 100034),
    (35, 100023), (36, 100029), (37, 100057), (38, 100030), (39, 100025), (40, 100058),
    (41, 100021), (42, 100028), (43, 100024), (78, 100033), (185, 101206), (196, 101201),
    (197, 101205), (198, 101204), (199, 101202), (211, 101203), (227, 101207), (228, 101208),
    (266, 101209), (400, 101215), (401, 101217), (402, 101213), (413, 101214), (430, 101225),
    (431, 101220), (462, 101222), (468, 101224), (469, 101223), (500, 101232), (501, 101233),
    (502, 101235), (503, 101236), (545, 101237), (546, 101239), (548, 101238), (549, 101240),
    (566, 101241), (611, 101247), (613, 101250), (614, 101249), (615, 101248), (655, 101253),
    (656, 101252), (673, 101254), (674, 101255), (699, 101257), (700, 101261), (701, 101263),
    (770, 101268), (771, 101269), (813, 101272), (818, 101270), (847, 101275), (848, 101276),
    (849, 101277), (875, 101273), (876, 101274),
    (15, 101002), (16, 101003), (80, 101004), (139, 101006), (142, 101005), (172, 101001),
    (202, 101008), (507, 101009), (702, 101010),
];

pub fn item_of(label: u64) -> Option<u64> {
    let known = ITEMS.iter().find(|(known, _)| *known == label);
    known.map(|(_, item)| *item)
}

/// Whether a route can be made for this item.
pub fn is_gathered(item: u64) -> bool {
    ITEMS.iter().any(|(_, known)| *known == item)
}

static GATHERS: LazyLock<HashMap<u64, u64>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/gathers.json")).expect("data/gathers.json")
});

/// What an object of the game gives once gathered.
pub fn gathered_from(gadget: u64) -> Option<u64> {
    GATHERS.get(&gadget).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MAPS;

    fn place(id: u64, x: f32, y: f32) -> Place {
        Place {
            id,
            at: [20_000. + x, 15_000. + y],
            floor: 0,
        }
    }

    fn gate(id: u64, x: f32, y: f32) -> Gate {
        let place = place(id, x, y);
        Gate {
            id,
            kind: Kind::Waypoint,
            at: place.at,
            floor: 0,
            numbers: vec![id],
            height: None,
        }
    }

    fn ids(steps: &[Step]) -> Vec<(u64, Vec<u64>)> {
        let start = |step: &Step| step.start.as_ref().map_or(0, |gate| gate.id);
        let stops = |step: &Step| step.stops.iter().map(|stop| stop.id).collect();
        steps
            .iter()
            .map(|step| (start(step), stops(step)))
            .collect()
    }

    #[test]
    fn a_route_goes_from_close_to_close_and_teleports_over_the_gaps() {
        let places = [
            place(1, 50., 0.),
            place(3, 150., 5.),
            place(2, 100., 0.),
            place(4, 200., 0.),
            place(5, 2000., 0.),
        ];
        let gates = [gate(10, 0., 0.), gate(11, 2010., 100.)];
        let steps = compute(&MAPS[0], &places, &gates, None, None);
        assert_eq!(ids(&steps), [(10, vec![1, 2, 3, 4]), (11, vec![5])]);
        assert!((200. ..210.).contains(&steps[0].length));
    }

    #[test]
    fn a_teleport_replaces_a_long_walk() {
        // 120 m apart, with a waypoint beside the last one.
        let places = [0., 120., 240.].map(|x| place(1 + x as u64, x, 0.));
        let gates = [gate(10, -10., 0.), gate(11, 240., 10.)];
        let steps = compute(&MAPS[0], &places, &gates, None, None);
        assert_eq!(steps.len(), 2);
        assert_eq!(ids(&steps)[1], (10, vec![1, 121]));
    }

    #[test]
    fn only_starts_from_what_is_unlocked() {
        let places = [place(1, 0., 0.)];
        let gates = [gate(10, 10., 0.), gate(11, 500., 0.)];
        let open = |ids: &[u64]| -> Vec<Step> {
            let unlocked = ids.iter().copied().collect();
            compute(&MAPS[0], &places, &gates, Some(&unlocked), None)
        };
        assert_eq!(ids(&open(&[10, 11])), [(10, vec![1])]);
        assert!(open(&[10, 11])[0].locked.is_none());
        let far = &open(&[11])[0];
        assert_eq!(far.start.as_ref().map(|gate| gate.id), Some(11));
        assert_eq!(far.locked.as_ref().map(|gate| gate.id), Some(10));
        let none = &open(&[1])[0];
        assert!(none.is_locked());
        assert_eq!(none.locked.as_ref().map(|gate| gate.id), Some(10));
        // Seen in Snezhnaya on 2026-12-29: Aaru's data does not have this one, and every route
        // of an account that had nothing there started from it.
        let unknown = Gate {
            numbers: Vec::new(),
            ..gate(12, 0., 0.)
        };
        let gates = [unknown, gate(11, 500., 0.)];
        let start = |unlocked: Option<&BTreeSet<u64>>| {
            let steps = compute(&MAPS[0], &places, &gates, unlocked, None);
            steps[0].start.as_ref().map(|gate| gate.id)
        };
        assert_eq!(start(Some(&[11].into())), Some(11));
        assert_eq!(start(Some(&[1].into())), None);
        assert_eq!(start(None), Some(12));
    }

    #[test]
    fn what_is_beside_a_locked_point_waits_for_it() {
        // Seven of them far away, and only one close.
        let mut places: Vec<_> = (2..9).map(|id| place(id, 5000. + id as f32, 0.)).collect();
        places.push(place(1, 100., 0.));
        let gates = [gate(10, 0., 0.), gate(11, 5000., 0.)];
        let (map, open) = (&MAPS[0], Some(&[10].into()));
        let steps = compute(map, &places, &gates, open, None);
        assert_eq!(steps.len(), 2);
        assert!(!steps[0].is_locked() && steps[1].is_locked());
        assert_eq!((steps[1].stops.len(), steps[1].length.round()), (7, 8.));
        assert!(is_near(map, &places, &gates, open) && !is_near(map, &places[..7], &gates, open));
        // A field that starts near enough stays whole.
        let field: Vec<_> = (5..9).map(|i| place(i, i as f32 * 100., 0.)).collect();
        let near = [gate(10, 0., 0.), gate(11, 900., 0.)];
        let steps = compute(map, &field, &near, open, None);
        assert_eq!(ids(&steps), [(10, vec![5, 6, 7, 8])]);
        assert!(compute(map, &field[2..], &near, open, None)[0].is_locked());
        // Nothing to unlock closer: it is a long walk.
        let walk = compute(map, &places, &gates[..1], open, None);
        assert!(walk.iter().all(|step| !step.is_locked()));
        let atlas = Atlas {
            gates: gates.into(),
            ..Atlas::default()
        };
        let steps = atlas.start(
            map,
            &[places[..7].to_vec(), places[7..].to_vec()],
            open,
            None,
        );
        assert_eq!(steps[0].stops[0].id, 1);
        assert!(steps[1].is_locked());
    }

    #[test]
    fn a_step_stays_on_its_floor() {
        let below = |id, x| Place {
            floor: 78,
            ..place(id, x, 0.)
        };
        let places = [
            place(1, 0., 0.),
            below(2, 10.),
            place(3, 20., 0.),
            below(4, 30.),
        ];
        let mut deep = gate(11, 100., 0.);
        deep.floor = 78;
        let steps = compute(&MAPS[0], &places, &[gate(10, 40., 0.), deep], None, None);
        let mut steps = ids(&steps);
        steps.sort();
        assert_eq!(steps, [(10, vec![3, 1]), (11, vec![4, 2])]);
    }

    #[test]
    fn the_teleport_points_of_the_site_are_found_in_the_game() {
        // A statue, a waypoint and a domain of the site, far from each other.
        let map = &MAPS[0];
        for (kind, x, y) in [
            (Kind::Statue, 517., 404.),
            (Kind::Waypoint, 374., 146.),
            (Kind::Domain, -791., -926.),
        ] {
            let at = map.at([x, y]);
            let gate = Gate::new(
                map,
                kind,
                Place {
                    id: 1,
                    at,
                    floor: 0,
                },
            );
            assert!(
                !gate.numbers.is_empty() && gate.height.is_some(),
                "{kind:?}"
            );
            let all = gate.numbers.iter().copied().collect();
            assert_eq!(gate.is_open(Some(&all)), Some(true));
            assert_eq!(gate.is_open(Some(&BTreeSet::new())), Some(false));
        }
        let nowhere = Place {
            id: 1,
            at: [0.; 2],
            floor: 0,
        };
        assert!(Gate::new(map, Kind::Statue, nowhere).numbers.is_empty());
    }

    #[test]
    fn reads_the_routes_of_the_site() {
        let list = br#"{"data":{"list":[{"id":5,"path_id":"8e1a","main_label_id":32,
            "url":"https://act.hoyolab.com/map#/map/2?share_id=77&index=15&lang=fr-fr"}]}}"#;
        let routes = shared(list).unwrap();
        let route = &routes[&32];
        assert_eq!(
            (route.path.as_str(), route.share.as_str(), route.index),
            ("8e1a", "77", 15)
        );
        let answer = br#"{"data":{"path":{"sections":[
            {"relation":[{"start_id":9,"start_type":1,"end_id":2,"end_type":1},
                {"start_id":2,"end_id":1},{"start_id":1,"end_id":8},{"start_id":8,"end_id":3},
                {"start_id":3,"end_id":4}],
             "system_points":[{"id":1,"label_id":32,"x_pos":10,"y_pos":0},
                {"id":2,"label_id":32,"x_pos":0,"y_pos":0},{"id":9,"label_id":3,"x_pos":0,"y_pos":5},
                {"id":3,"label_id":32,"x_pos":50,"y_pos":0},{"id":8,"label_id":2,"x_pos":0,"y_pos":5},
                {"id":4,"label_id":32,"x_pos":60,"y_pos":0}]},
            {"relation":[],"system_points":[]}]}}}"#;
        let map = &MAPS[0];
        // The fourth one is no longer on the map.
        let places = [(1, 10.), (2, 0.), (3, 50.)].map(|(id, x)| Place {
            id,
            at: map.at([x, 0.]),
            floor: 0,
        });
        let steps = sections(map, answer, &places).unwrap();
        let steps: Vec<Vec<u64>> = steps
            .iter()
            .map(|s| s.iter().map(|p| p.id).collect())
            .collect();
        assert_eq!(steps, [vec![2, 1], vec![3]]);
        let answer = br#"{"data":{"list":[{"id":9,"name":"","floors":[
            {"id":372,"floor_name":"Station_B1","overlay":{}}]}]}}"#;
        assert_eq!(floors(answer).unwrap()[&372], "Station B1");
        assert!(floors(br#"{"retcode":-2005,"data":null}"#).is_err());
    }

    #[test]
    fn knows_what_the_points_give() {
        assert_eq!(item_of(32), Some(100_031));
        assert_eq!(item_of(3), None);
        assert_eq!(gathered_from(70_540_029), Some(100_031));
    }

    #[test]
    fn many_points_do_not_take_long() {
        // As many as the iron of Teyvat, spread as if by chance.
        let spread = |seed: u64| (seed * 7919 % 10_007) as f32;
        let places: Vec<Place> = (0..1600)
            .map(|i| place(i, spread(i), spread(i * 31 + 7)))
            .collect();
        let gates: Vec<Gate> = (0..600)
            .map(|i| gate(i, spread(i * 13 + 3), spread(i * 17 + 5)))
            .collect();
        let steps = compute(&MAPS[0], &places, &gates, None, None);
        assert_eq!(steps.len(), MOST_STEPS);
        let price = steps.iter().map(Step::price);
        assert!(price.is_sorted());
    }

    #[test]
    fn two_steps_are_one_when_the_walk_is_shorter_than_a_teleport() {
        // Seen on 2026-12-29 with the Valberry: three steps in a star around one waypoint.
        let gates = [gate(10, 0., 0.)];
        let places = [
            place(1, 300., -100.),
            place(2, 300., 100.),
            place(3, 160., 20.),
        ];
        let steps = compute(&MAPS[0], &places, &gates, None, None);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].stops.len(), 3);
        // On opposite sides, the teleport is faster.
        let places = [place(1, 300., 0.), place(2, -300., 0.)];
        assert_eq!(compute(&MAPS[0], &places, &gates, None, None).len(), 2);
        // Across a lake too.
        let map = &MAPS[0];
        let water = Water::made(map, |at| (20_050. ..20_200.).contains(&at[0]));
        let places = [place(1, 0., 300.), place(2, 250., 300.)];
        let gates = [gate(10, 0., 0.), gate(11, 250., 0.)];
        let steps = compute(map, &places, &gates, None, Some(&water));
        assert_eq!(steps.len(), 2);
    }

    #[test]
    fn a_route_goes_around_the_water() {
        // A lake 200 m wide between 300 and 500, with a closer waypoint across it.
        let map = &MAPS[0];
        let water = Water::made(map, |at| (20_300. ..20_500.).contains(&at[0]));
        let places = [place(1, 520., 0.), place(2, 540., 0.), place(3, 280., 0.)];
        let gates = [gate(10, 250., 0.), gate(11, 1200., 0.)];
        let steps = compute(map, &places, &gates, None, Some(&water));
        let mut steps = ids(&steps);
        steps.sort();
        assert_eq!(steps, [(10, vec![3]), (11, vec![2, 1])]);
        // Only the other side is unlocked.
        let open = Some(&[10].into());
        let steps = compute(map, &places, &gates, open, Some(&water));
        assert!(!steps[0].is_locked() && steps[1].is_locked());
        assert_eq!(steps[1].locked.as_ref().map(|gate| gate.id), Some(11));
        // Below the ground, the lake is not there.
        let below = places.map(|place| Place { floor: 78, ..place });
        let steps = compute(map, &below, &gates, open, Some(&water));
        assert!(steps.iter().all(|step| !step.is_locked()));
    }

    #[test]
    fn special_teleport_points_stay_quiet_until_the_player_has_them() {
        let map = &MAPS[0];
        let place = |id, at| Place {
            id,
            at: map.place(at),
            floor: 0,
        };
        let jade = place(1, [-834., 466., 450.]);
        let palace = Place {
            at: [0., 0.],
            ..place(107_300, [0.; 3])
        };
        let landing = place(2, [9295., 423., 6448.]);
        let places = HashMap::from([(338, vec![jade]), (887, vec![palace]), (518, vec![landing])]);
        let gates = Gate::among(map, &places);
        let known = |unlocked: Option<&BTreeSet<u64>>| {
            let known = gates.iter().filter(|gate| gate.is_known(unlocked));
            let mut known: Vec<_> = known.map(|gate| gate.id).collect();
            known.sort_unstable();
            known
        };
        // Neither before the first login, nor in gray.
        assert!(known(None).is_empty() && known(Some(&[10].into())).is_empty());
        let all = [468, 2378, 2131, 45].into();
        assert_eq!(known(Some(&all)), [1, 2, 107_300, OURS + 45]);
        assert_eq!(Gate::endgame_number(OURS + 45), Some(45));
        assert_eq!(Gate::endgame_number(107_300), None);
        // Nobody walks out of the Jade Chamber.
        let starts = Gates::new(&gates, Some(&all));
        let mut starts: Vec<_> = starts.open.iter().map(|gate| gate.id).collect();
        starts.sort_unstable();
        assert_eq!(starts, [2, OURS + 45]);
        assert!(Gates::new(&gates, None).open.is_empty());
        assert!(Gates::new(&gates, Some(&[10].into())).locked.is_empty());
    }
}
