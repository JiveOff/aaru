//! Leads the player along a route: which step, what comes next, and what is gathered.
//!
//! A thing counts as gathered when the game takes it away as picked up, or when the bag gets
//! one more of it beside its place: the first was never seen for an ore. It counts as absent
//! when the player goes there and leaves without, or when the game, which announces what grows
//! around the player, does not announce it.
//!
//! The stops of a player's route are of any kind, and one of them can be several things to
//! gather: see `Target`. Enemies are counted as they die.

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::account::gear;
use crate::map::harvest::{SAME, pair};
use crate::map::notebook::Listed;
use crate::map::routes::{Atlas, Gate, Step};
use crate::map::unfinished::{Stops, Unfinished};
use crate::map::world::{Enemy, Gather, Player};
use crate::map::{Map, Place};

/// In metres, on the map. The player has arrived at the start of a step, or beside it.
const ARRIVED: f32 = 80.;

const LOST: f32 = 500.;

/// On a stop, whose place was put by hand; then gone from it.
const ON_IT: f32 = 10.;

const GONE: f32 = 25.;

/// Everything that grows this close is announced: the game sends squares of 20 m, up to the
/// fourth from the player's, so 80 m at least on each side.
const CLEAR: f32 = 70.;

/// Farther than this between two looks, the player has teleported. What is around does not
/// come all at once then: this long, in milliseconds.
const JUMP: f32 = 50.;

const SETTLED: i64 = 5000;

/// The same for what gets close while they walk.
const NOTICED: i64 = 1500;

/// Those left out in this time are told together, and for as long.
const TOLD: i64 = 5000;

const LOOK_EVERY: i64 = 500;

/// In metres, from a stop to where its enemies appear: a camp is spread out.
const CAMP: f32 = 40.;

/// Once none is left at a stop, more can still come: this long, in milliseconds.
const CLEARED: i64 = 3000;

/// Both signs of the same thing come in this time, in milliseconds.
const TOGETHER: i64 = 1500;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    /// Of a kind of points of the official map, by its number there.
    Label(u64),
    /// Of a player, by its number on Qiqi's Notebook.
    Notebook(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// So many of this item, to count.
    Gather(u64, usize),
    /// So many enemies of this kind to beat.
    Beat(u64, usize),
    /// So many things that Aaru cannot count: over once the player goes on.
    Pass(usize),
    /// A place to go through: over once there.
    Reach,
}

/// A stop of a player's route.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub need: Need,
    /// Of what is there, empty when nothing tells.
    pub name: String,
    /// For `images`.
    pub image: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Guide {
    pub map: &'static Map,
    pub atlas: Arc<Atlas>,
    pub source: Source,
    pub name: String,
    /// For `images`.
    pub image: Option<String>,
    /// What to count in the bag. `None`: being there is enough.
    pub item: Option<u64>,
    /// For the stops that ask for something else than one `item`.
    pub targets: Arc<HashMap<u64, Target>>,
    /// Aaru's own, or the site's. `None` when there is no choice between both.
    pub complete: Option<bool>,
    /// What the lists show of a player's route.
    pub listed: Option<Listed>,
    pub steps: Vec<Step>,
    pub step: usize,
    /// The player is there, and not still to teleport.
    pub here: bool,
    /// When the route was over, in milliseconds.
    pub over: Option<i64>,
    done: HashSet<u64>,
    /// How many were gathered at the stops with several.
    taken: HashMap<u64, usize>,
    /// Since when no enemy is left at the stops where some were beaten.
    cleared: HashMap<u64, i64>,
    absent: HashSet<u64>,
    /// Gathered before this route, and not grown back.
    growing: HashSet<u64>,
    /// Since when the player is close enough to each stop to see what is there.
    close: HashMap<u64, i64>,
    looked: i64,
    /// Where they were at the last look, and since when they are around.
    seen: Option<([f32; 2], i64)>,
    /// The last ones left out without going there, and when.
    skipped: Option<(i64, usize)>,
    owned: HashMap<u64, u64>,
    /// The last things counted by one sign, that the other can still tell.
    told: Vec<(u64, Sign, i64)>,
    at: Option<[f32; 2]>,
    on: Option<Place>,
    /// Place in the step of the last one gathered or left.
    last: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sign {
    Bag,
    Taken,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Now<'a> {
    /// `None`: nothing unlocked near enough, they have to walk to the first stop.
    Teleport(Option<&'a Gate>),
    Walk(Place),
    Finished,
}

impl Guide {
    pub fn new(
        map: &'static Map,
        atlas: Arc<Atlas>,
        source: Source,
        item: Option<u64>,
        name: String,
        image: Option<String>,
        steps: Vec<Step>,
    ) -> Self {
        Self {
            map,
            atlas,
            source,
            name,
            image,
            item,
            targets: Arc::default(),
            complete: None,
            listed: None,
            steps,
            step: 0,
            here: false,
            over: None,
            done: HashSet::new(),
            taken: HashMap::new(),
            cleared: HashMap::new(),
            absent: HashSet::new(),
            growing: HashSet::new(),
            close: HashMap::new(),
            looked: 0,
            seen: None,
            skipped: None,
            owned: HashMap::new(),
            told: Vec::new(),
            at: None,
            on: None,
            last: None,
        }
    }

    /// The same material by another way: what is gathered stays so.
    pub fn change(&mut self, steps: Vec<Step>) {
        self.steps = steps;
        self.start();
    }

    /// What was gathered before and has not grown back, see `Harvest::growing`.
    pub fn leave_out(&mut self, growing: HashSet<u64>) {
        self.growing = growing;
    }

    pub fn start(&mut self) {
        let mut all = 0..self.steps.len();
        let first = all.find(|step| !self.is_over(*step) && !self.steps[*step].is_locked());
        self.begin(first.unwrap_or(0));
    }

    /// Where the player left it, see `unfinished`.
    pub fn resume(&mut self, stops: &Stops) {
        self.done.extend(&stops.done);
        self.absent.extend(&stops.absent);
        self.taken.extend(&stops.taken);
        let has = |step: &Step| step.stops.iter().any(|stop| Some(stop.id) == stops.next);
        let step = self.steps.iter().position(has);
        match step.filter(|step| !self.is_over(*step)) {
            Some(step) => self.begin(step),
            None => self.start(),
        }
    }

    /// From the first step, as if it had never been followed.
    pub fn restart(&mut self) {
        self.done.clear();
        self.absent.clear();
        self.taken.clear();
        self.cleared.clear();
        self.close.clear();
        self.skipped = None;
        self.over = None;
        self.start();
    }

    /// What to keep of it. `None` when there is nothing to take up again: it has just begun,
    /// or it is over.
    pub fn unfinished(&self) -> Option<Unfinished> {
        let next = self.next().first()?.id;
        if self.done.is_empty() && self.taken.is_empty() && self.absent.is_empty() {
            return None;
        }
        Some(Unfinished {
            source: self.source.clone(),
            scene: self.map.scene,
            name: self.name.clone(),
            image: self.image.clone(),
            complete: self.complete,
            listed: self.listed.clone(),
            progress: self.progress(),
            stops: Stops {
                done: self.done.iter().copied().collect(),
                absent: self.absent.iter().copied().collect(),
                taken: self.taken.iter().map(|(id, count)| (*id, *count)).collect(),
                next: Some(next),
            },
        })
    }

    pub fn is_done(&self, stop: u64) -> bool {
        self.done.contains(&stop)
    }

    /// Nothing there: gathered before this route, as far as Aaru knows.
    pub fn is_empty(&self, stop: u64) -> bool {
        self.growing.contains(&stop) || self.absent.contains(&stop)
    }

    pub fn is_left(&self, stop: u64) -> bool {
        !self.is_done(stop) && !self.is_empty(stop)
    }

    /// How many stops were just left out because nothing is there.
    pub fn skipped(&self, now: i64) -> Option<usize> {
        let (when, count) = self.skipped?;
        (now - when <= TOLD).then_some(count)
    }

    pub fn need(&self, stop: u64) -> Need {
        let usual = || {
            self.item
                .map_or(Need::Pass(1), |item| Need::Gather(item, 1))
        };
        self.targets
            .get(&stop)
            .map_or_else(usual, |target| target.need)
    }

    pub fn item_at(&self, stop: u64) -> Option<u64> {
        match self.need(stop) {
            Need::Gather(item, _) => Some(item),
            _ => None,
        }
    }

    /// The picture of what is there, for `images`.
    pub fn image_at(&self, stop: u64) -> Option<&str> {
        let target = self.targets.get(&stop);
        target.map_or(self.image.as_deref(), |target| target.image.as_deref())
    }

    /// What this stop is, when they are not all the same.
    pub fn name_at(&self, stop: u64) -> Option<&str> {
        let target = self.targets.get(&stop)?;
        let name = target.note.as_deref().unwrap_or(&target.name);
        Some(name).filter(|name| !name.is_empty())
    }

    /// How many things are there. A place to go through counts for none.
    fn size(&self, stop: u64) -> usize {
        match self.need(stop) {
            Need::Gather(_, count) | Need::Beat(_, count) | Need::Pass(count) => count,
            Need::Reach => 0,
        }
    }

    pub fn left(&self, stop: u64) -> usize {
        let taken = self.taken.get(&stop).copied().unwrap_or_default();
        if self.is_left(stop) {
            self.size(stop).saturating_sub(taken)
        } else {
            0
        }
    }

    pub fn items(&self) -> HashSet<u64> {
        let targets = self
            .targets
            .values()
            .filter_map(|target| match target.need {
                Need::Gather(item, _) => Some(item),
                _ => None,
            });
        targets.chain(self.item).collect()
    }

    pub fn progress(&self) -> (usize, usize) {
        let all = self.steps.iter().flat_map(|step| &step.stops);
        let count = all.clone().map(|stop| self.size(stop.id)).sum();
        let left: usize = all.map(|stop| self.left(stop.id)).sum();
        (count - left, count)
    }

    pub fn left_in_step(&self) -> usize {
        self.next().iter().map(|stop| self.left(stop.id)).sum()
    }

    fn stops_left(&self, step: usize) -> usize {
        let stops = self.steps.get(step).map_or(&[][..], |step| &step.stops);
        stops.iter().filter(|stop| self.is_left(stop.id)).count()
    }

    pub fn is_over(&self, step: usize) -> bool {
        self.stops_left(step) == 0
    }

    /// What is left in the step, in order: after the last one gathered, then those the
    /// player jumped over.
    pub fn next(&self) -> Vec<Place> {
        let stops = self.steps.get(self.step).map_or(&[][..], |s| &s.stops);
        let after = self.last.map_or(0, |last| last + 1).min(stops.len());
        let (before, after) = stops.split_at(after);
        let all = after.iter().chain(before);
        all.filter(|stop| self.is_left(stop.id)).copied().collect()
    }

    pub fn now(&self) -> Now<'_> {
        match self.next().first() {
            None => Now::Finished,
            Some(next) if self.here => Now::Walk(*next),
            Some(_) => Now::Teleport(self.steps[self.step].start.as_ref()),
        }
    }

    pub fn choose(&mut self, step: usize) {
        if step >= self.steps.len() {
            return;
        }
        if self.is_over(step) {
            for stop in &self.steps[step].stops {
                self.done.remove(&stop.id);
                self.taken.remove(&stop.id);
                self.absent.remove(&stop.id);
                self.growing.remove(&stop.id);
            }
            self.close.clear();
        }
        self.begin(step);
    }

    fn begin(&mut self, step: usize) {
        self.step = step;
        self.here = false;
        self.last = None;
        self.on = None;
        self.look();
    }

    /// True if something else is to be shown, besides the player.
    pub fn follow(&mut self, player: Option<Player>) -> bool {
        let here = player.filter(|player| player.scene == self.map.scene);
        self.at = here.map(|player| self.map.place(player.at));
        let before = (self.step, self.here, self.absent.len(), self.done.len());
        self.look();
        self.leave();
        before != (self.step, self.here, self.absent.len(), self.done.len())
    }

    fn look(&mut self) {
        let Some(step) = self.steps.get(self.step) else {
            return;
        };
        let Some(at) = self.at else {
            self.here = false;
            return;
        };
        let away = |to: [f32; 2]| self.map.distance(at, to);
        let left = step.stops.iter().filter(|stop| self.is_left(stop.id));
        let stop = left.map(|stop| away(stop.at)).fold(f32::MAX, f32::min);
        let start = step.start.as_ref().map_or(f32::MAX, |gate| away(gate.at));
        let nearest = stop.min(start);
        if nearest <= ARRIVED {
            self.here = true;
        } else if nearest > LOST.max(step.length) {
            self.here = false;
        }
    }

    /// Nothing was there, or nothing can tell.
    fn leave(&mut self) {
        let Some(at) = self.at else {
            self.on = None;
            return;
        };
        let away = |stop: &Place| self.map.distance(at, stop.at);
        if let Some(on) = self.on.filter(|on| away(on) > GONE) {
            self.on = None;
            if self.is_left(on.id) {
                let got = self.item_at(on.id).is_none() || self.taken.contains_key(&on.id);
                self.set(on.id, got);
            }
        }
        if !self.here {
            return;
        }
        let next = self.next();
        let near = next.iter().filter(|stop| away(stop) <= ON_IT);
        let near = near.min_by(|a, b| away(a).total_cmp(&away(b)));
        let Some(near) = near.copied() else { return };
        // On to the next one, beside: nothing else would tell that this one is over.
        let before = self.on.replace(near).filter(|on| on.id != near.id);
        if let Some(on) = before.filter(|on| self.is_left(on.id))
            && self.item_at(on.id).is_none()
        {
            self.set(on.id, true);
        }
        if self.need(near.id) == Need::Reach {
            self.on = None;
            self.set(near.id, true);
        }
    }

    /// Which stops of the whole route are empty, from as far as the game tells.
    ///
    /// `announced`: where the game says that something grows, and which item. `sure`: it does
    /// announce this one. True if a stop is not to be shown any more, or is again.
    pub fn look_around(
        &mut self,
        now: i64,
        announced: &[(u64, [f32; 2])],
        sure: impl Fn(u64) -> bool,
    ) -> bool {
        if (0..LOOK_EVERY).contains(&(now - self.looked)) {
            return false;
        }
        self.looked = now;
        let Some(at) = self.at else {
            self.close.clear();
            self.seen = None;
            return false;
        };
        let walked = |from: &([f32; 2], i64)| self.map.distance(from.0, at) <= JUMP;
        let arrived = self.seen.filter(walked).map_or(now, |(_, since)| since);
        self.seen = Some((at, arrived));
        let stops = self.steps.iter().flat_map(|step| &step.stops);
        let stops = stops.filter(|stop| !self.done.contains(&stop.id));
        let there: HashSet<u64> = self
            .items()
            .into_iter()
            .flat_map(|item| {
                let grown = announced.iter().filter(|(known, _)| *known == item);
                let grown: Vec<_> = grown.map(|(_, at)| *at).collect();
                let stops = stops.clone();
                let stops = stops.filter(|stop| self.item_at(stop.id) == Some(item));
                pair(self.map, &grown, stops)
            })
            .collect();
        let clear = CLEAR * self.map.detail();
        let is_close = |stop: &Place| (0..2).all(|axis| (stop.at[axis] - at[axis]).abs() <= clear);
        let (mut close, mut empty) = (HashMap::new(), Vec::new());
        let unseen = stops.filter(|stop| !there.contains(&stop.id) && self.is_left(stop.id));
        for stop in unseen.filter(|stop| is_close(stop)) {
            let Some(item) = self.item_at(stop.id) else {
                continue;
            };
            let since = self.close.get(&stop.id).copied().unwrap_or(now);
            close.insert(stop.id, since);
            if sure(item) && now - since >= NOTICED && now - arrived >= SETTLED {
                empty.push(stop.id);
            }
        }
        self.close = close;
        let mut changed = !empty.is_empty();
        for stop in there {
            changed |= self.absent.remove(&stop) | self.growing.remove(&stop);
        }
        // Fewer than the route says, or taken by someone else: the rest of these is not there.
        let (over, empty): (Vec<_>, Vec<_>) = empty
            .into_iter()
            .partition(|stop| self.taken.contains_key(stop));
        if !empty.is_empty() {
            self.skipped = Some((now, self.skipped(now).unwrap_or(0) + empty.len()));
        }
        self.done.extend(over);
        self.absent.extend(empty);
        if changed {
            self.go_on();
        }
        changed
    }

    /// `owned`: how many of this item are in the bag at this time. True if one was gathered.
    pub fn count(&mut self, now: i64, item: u64, owned: u64) -> bool {
        let before = self.owned.insert(item, owned);
        let more = before.is_some_and(|before| owned > before);
        let at = self.at.filter(|_| more);
        at.is_some_and(|at| self.gather(now, item, Sign::Bag, at))
    }

    pub fn picked(&mut self, now: i64, what: Gather) -> bool {
        if !self.items().contains(&what.item) || self.at.is_none() {
            return false;
        }
        self.gather(now, what.item, Sign::Taken, self.map.place(what.at))
    }

    fn gather(&mut self, now: i64, item: u64, sign: Sign, at: [f32; 2]) -> bool {
        self.told.retain(|(.., then)| now - then <= TOGETHER);
        let mut told = self.told.iter();
        let same = told.position(|(known, told, _)| *known == item && *told != sign);
        if let Some(same) = same {
            self.told.remove(same);
            return false;
        }
        self.told.push((item, sign, now));
        // Maybe one of another step, on the way.
        let steps = std::iter::once(self.step).chain(0..self.steps.len());
        for step in steps {
            let left = self.steps[step].stops.iter();
            let left = left.filter(|stop| !self.is_done(stop.id));
            let left = left.filter(|stop| self.item_at(stop.id) == Some(item));
            let left = left.map(|stop| (self.map.distance(at, stop.at), stop.id));
            let near = left.min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, id)) = near.filter(|(away, _)| *away <= SAME) {
                self.absent.remove(&id);
                self.growing.remove(&id);
                let taken = self.taken.entry(id).or_default();
                *taken += 1;
                let taken = *taken;
                if taken >= self.size(id) {
                    self.set(id, true);
                }
                return true;
            }
        }
        false
    }

    /// `alive`: the enemies around, and where. True if one that just died was to be beaten,
    /// or if a stop is over because none is left there.
    pub fn fight(&mut self, now: i64, beaten: &[Enemy], alive: &[Enemy]) -> bool {
        let mut changed = false;
        for enemy in beaten {
            changed |= self.beat(*enemy);
        }
        let stops = self.steps.iter().flat_map(|step| &step.stops);
        // Fewer than the route says: nothing else would tell that this one is over.
        let empty = stops.filter(|stop| {
            self.taken.contains_key(&stop.id)
                && self.is_left(stop.id)
                && matches!(self.need(stop.id), Need::Beat(..))
                && !alive.iter().any(|enemy| self.is_at(enemy, stop))
        });
        let empty: Vec<u64> = empty.map(|stop| stop.id).collect();
        self.cleared.retain(|stop, _| empty.contains(stop));
        for stop in empty {
            if now - *self.cleared.entry(stop).or_insert(now) >= CLEARED {
                self.set(stop, true);
                changed = true;
            }
        }
        changed
    }

    /// It is one of those to beat at this stop.
    fn is_at(&self, enemy: &Enemy, stop: &Place) -> bool {
        let Need::Beat(monster, _) = self.need(stop.id) else {
            return false;
        };
        // One kind has several numbers in the game, with the same icon.
        let icon = gear::monster_icon(monster);
        let same =
            monster == enemy.monster || icon.is_some() && icon == gear::monster_icon(enemy.monster);
        same && self.map.distance(self.map.place(enemy.at), stop.at) <= CAMP
    }

    fn beat(&mut self, enemy: Enemy) -> bool {
        let at = self.map.place(enemy.at);
        // Maybe one of another step, on the way.
        let steps = std::iter::once(self.step).chain(0..self.steps.len());
        let near = steps.filter_map(|step| {
            let stops = self.steps.get(step)?.stops.iter();
            let stops = stops.filter(|stop| self.is_left(stop.id) && self.is_at(&enemy, stop));
            stops.min_by(|a, b| {
                let away = |stop: &Place| self.map.distance(at, stop.at);
                away(a).total_cmp(&away(b))
            })
        });
        let Some(id) = near.map(|stop| stop.id).next() else {
            return false;
        };
        let taken = self.taken.entry(id).or_default();
        *taken += 1;
        if *taken >= self.size(id) {
            self.set(id, true);
        }
        true
    }

    fn set(&mut self, id: u64, gathered: bool) {
        if gathered {
            self.done.insert(id);
        } else {
            self.absent.insert(id);
        }
        let stops = &self.steps[self.step].stops;
        if let Some(place) = stops.iter().position(|stop| stop.id == id) {
            self.last = Some(place);
            // They went another way: no need to come back to a place to go through.
            let before = stops[..place].iter().map(|stop| stop.id);
            let passed: Vec<_> = before.filter(|id| self.need(*id) == Need::Reach).collect();
            self.done.extend(passed);
        }
        self.go_on();
    }

    fn go_on(&mut self) {
        if self.is_over(self.step) {
            let count = self.steps.len();
            let mut after = (1..count).map(|by| (self.step + by) % count);
            // Only the player knows when they unlock a teleport point for the others.
            let next = after.find(|step| !self.is_over(*step) && !self.steps[*step].is_locked());
            if let Some(next) = next {
                self.begin(next);
            }
        }
    }
}
