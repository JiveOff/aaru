//! Which way to go: the places in groups, then in order.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::gate::Gate;
use super::{FAR, Step, TELEPORT};
use crate::map::water::Water;
use crate::map::{Map, Place};

/// In metres. Points closer than this are gathered in one go.
const APART: f32 = 130.;

/// What can be swum in one go: about ten seconds of the fast swim, which empties the 100 of
/// stamina of a new account. Beyond, each metre of water counts as many more.
const RIVER: f32 = 60.;

const SWIM: f32 = 20.;

/// The iron of Teyvat would take hundreds of steps: only the best ones.
pub(super) const MOST_STEPS: usize = 60;

const TRIED: usize = 4;

/// The closest ones can all be across the water.
const LOOKED: usize = 24;

/// What separates two places.
#[derive(Clone, Copy)]
pub(super) struct Ground<'a> {
    pub(super) map: &'a Map,
    /// `None` below the surface, or when it is not known.
    pub(super) water: Option<&'a Water>,
}

impl Ground<'_> {
    pub(super) fn on(self, floor: u64) -> Self {
        let water = self.water.filter(|_| floor == 0);
        Self { water, ..self }
    }

    /// In metres, more than the straight line when it goes across water.
    pub(super) fn walk(&self, a: [f32; 2], b: [f32; 2]) -> f32 {
        let away = self.map.distance(a, b);
        let Some(water) = self.water.filter(|_| away > RIVER) else {
            return away;
        };
        let wet = water.between(a, b) / self.map.detail();
        away + if wet > RIVER { wet * SWIM } else { 0. }
    }

    pub(super) fn nearest<'g>(&self, gates: &[&'g Gate], at: [f32; 2]) -> Option<(f32, &'g Gate)> {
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

pub(super) struct Gates<'a> {
    pub(super) open: Vec<&'a Gate>,
    pub(super) locked: Vec<&'a Gate>,
}

impl<'a> Gates<'a> {
    /// `unlocked`: `None` when nothing was ever read, and all of them count as open. Else, one
    /// that Aaru knows nothing of is left out: it could be in a region that is still closed.
    pub(super) fn new(all: &'a [Gate], unlocked: Option<&BTreeSet<u64>>) -> Self {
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
    pub(super) fn before(&self, ground: Ground, place: &Place) -> Option<&'a Gate> {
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
pub(super) fn on<'a>(gates: &[&'a Gate], floor: u64) -> Vec<&'a Gate> {
    let same = gates.iter().filter(|gate| gate.floor == floor);
    let same: Vec<_> = same.copied().collect();
    if same.is_empty() {
        gates.to_vec()
    } else {
        same
    }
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
pub(super) fn closest<'a>(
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

pub(super) fn length(ground: Ground, from: [f32; 2], stops: &[Place]) -> f32 {
    let mut last = from;
    let each = stops
        .iter()
        .map(|stop| ground.walk(std::mem::replace(&mut last, stop.at), stop.at));
    each.sum()
}

/// From each stop to each other. Looking for water takes time: once for each pair.
pub(super) fn walks(ground: Ground, stops: &[Place]) -> Vec<Vec<f32>> {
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
