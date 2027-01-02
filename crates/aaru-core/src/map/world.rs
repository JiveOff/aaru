//! What the game sends about the world around the player: chests, challenges, and where
//! they are.
//!
//! The server announces the chests near the player, about 100 to 150 m around, unless
//! they were opened before.

mod challenge;
mod chest;
mod hosts;
mod packets;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

pub use self::challenge::{Challenge, Progress, Task};
use self::chest::Guard;
pub use self::chest::{Chest, Cover, State};
use self::hosts::Hosts;
use crate::protocol;
use crate::wishes::Banner;

/// The game tells where the player is about twice a second, even when they stand still. It
/// stops while a scene plays. In milliseconds: it can take up to 1.42 s in a fight.
const SILENCE_MS: i64 = 2000;

/// A dialogue or a loading screen can follow a scene: seen 1.8 s after it.
const BACK_MS: i64 = 2500;

/// A scene can follow a dialogue: seen 2.3 s before 1.5 s of silence.
const TALKED_MS: i64 = 3500;

/// After a teleport, the game sends what is around little by little.
const SETTLED_MS: i64 = 5000;

/// In metres, between two positions: farther, it is a teleport.
const LEAP: f32 = 60.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gather {
    pub item: u64,
    pub at: [f32; 3],
}

/// An enemy or an animal, where it came into sight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enemy {
    pub monster: u64,
    pub at: [f32; 3],
    /// Its camp, and its number there. 0 when the game does not say.
    pub group: u64,
    pub config: u64,
}

struct Monster {
    group: u64,
    guard: Guard,
    at: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub scene: u64,
    pub at: [f32; 3],
    /// Clockwise from the north, in degrees.
    pub facing: f32,
}

#[derive(Default)]
pub struct World {
    pub chests: Vec<Chest>,
    pub challenges: Vec<Challenge>,
    pub player: Option<Player>,
    /// The floor they are on, on the official map. `None` at the surface.
    pub floor: Option<u64>,
    pub menu: bool,
    /// Since when it is closed, once it has been open.
    menu_closed: Option<i64>,
    /// When the wish screen opened, or last changed banner. It may be closed since then: see `wish_screen`.
    wish_screen: Option<i64>,
    /// When the last wish was made, by one or by ten, and on which banner.
    pub wished: Option<(i64, Banner)>,
    /// The banners on offer, once that screen has been opened. `None` too if not understood.
    pub banners: Option<Vec<Banner>>,
    /// When the game last told where the player is, or that they attack: some attacks stop
    /// their position for 6.8 s.
    told: Option<i64>,
    /// Since when, without a teleport nor a silence, and the last position with its time.
    settled: Option<(i64, i64, [f32; 3])>,
    /// The last position can be followed by a silence that means nothing.
    paused: bool,
    /// When it did again, after a silence.
    back: Option<i64>,
    /// When the loading screen goes away, at the latest.
    loading: Option<i64>,
    talking: bool,
    /// The last end of a dialogue, or of a step of a quest.
    talked: Option<i64>,
    /// The end of a dialogue, until they walk.
    released: Option<i64>,
    scene: Option<u64>,
    /// In someone else's world, whose chests are not the player's.
    guest: bool,
    /// Several players around, as far as the game last said.
    company: bool,
    /// There was company since the last loading screen, or nobody can tell: nothing is noted.
    shared: bool,
    hosts: Hosts,
    /// Chests and challenges around: their number of the moment, and which ones they are.
    around: HashMap<u64, (u64, u64)>,
    /// Those that came since the last loading screen: a chest can come after its guards.
    monsters: Vec<Monster>,
    earned: HashSet<u64>,
    rocks: HashSet<u64>,
    avatars: HashSet<u64>,
    /// What there is to gather around, by number of the moment.
    gathers: HashMap<u64, Gather>,
    /// Alive and around, by number of the moment.
    enemies: HashMap<u64, Enemy>,
    /// Dead since `take_beaten`, whoever did it.
    beaten: Vec<Enemy>,
    /// Came into sight since `take_risen`.
    risen: Vec<Enemy>,
    /// Picked up since `take_picked`, by someone in this world.
    picked: Vec<Gather>,
    /// Out of sight since `take_vanished`, or destroyed.
    vanished: Vec<Gather>,
    /// Came into sight since `take_appeared`.
    appeared: Vec<Gather>,
}

impl World {
    /// The game was closed: only the chests and the challenges stay.
    pub fn leave(&mut self) {
        *self = Self {
            chests: std::mem::take(&mut self.chests),
            challenges: std::mem::take(&mut self.challenges),
            ..Self::default()
        };
    }

    pub fn forget(&mut self) {
        self.chests.clear();
        self.challenges.clear();
    }

    pub fn complete(&mut self, saved: Vec<Chest>, challenges: Vec<Challenge>) {
        for challenge in challenges {
            let known = (challenge.group, challenge.config);
            if !self.challenges.iter().any(|c| (c.group, c.config) == known) {
                self.challenges.push(challenge);
            }
        }
        for chest in saved {
            match self.find(chest.group, chest.config) {
                Some(known) => known.opened = known.opened.or(chest.opened),
                None => self.chests.push(chest),
            }
        }
        // Up to 0.1.5, a finished Seelie could stay to do.
        let opened = self.chests.iter().filter(|c| c.opened.is_some());
        for group in opened.map(|c| c.group).collect::<Vec<_>>() {
            self.finish_seelie(group);
        }
    }

    pub fn mark_chest(&mut self, group: u64, config: u64, found: bool) {
        if let Some(chest) = self.find(group, config) {
            chest.missing = false;
            mark(&mut chest.state, &mut chest.marked, State::Opened, found);
        }
    }

    pub fn mark_challenge(&mut self, group: u64, config: u64, found: bool) {
        let mut challenges = self.challenges.iter_mut();
        if let Some(known) = challenges.find(|c| (c.group, c.config) == (group, config)) {
            mark(
                &mut known.progress,
                &mut known.marked,
                Progress::Done,
                found,
            );
        }
    }

    /// A loading screen. Until the game tells where the player is, nothing is known.
    fn stop_watching(&mut self, at: i64) {
        // It can come between a scene and the next.
        self.back = self.held(at).then_some(at);
        self.told = None;
        self.settled = None;
        self.menu = false;
        self.wish_screen = None;
        self.talking = false;
        self.released = None;
    }

    /// The scene, outside domains, events and the worlds of others.
    pub fn world(&self) -> Option<u64> {
        let world = &protocol::current().scene.world;
        self.scene
            .filter(|scene| world.contains(scene) && !self.shared)
    }

    /// In co-op, as a guest or a host, and until the next loading screen alone.
    pub fn shared(&self) -> bool {
        self.shared
    }

    /// What there is to gather around: the game announces it about 100 m away.
    pub fn gathers(&self) -> impl Iterator<Item = &Gather> {
        self.gathers.values()
    }

    pub fn enemies(&self) -> impl Iterator<Item = &Enemy> {
        self.enemies.values()
    }

    pub fn take_beaten(&mut self) -> Vec<Enemy> {
        std::mem::take(&mut self.beaten)
    }

    pub fn take_risen(&mut self) -> Vec<Enemy> {
        std::mem::take(&mut self.risen)
    }

    pub fn take_picked(&mut self) -> Vec<Gather> {
        std::mem::take(&mut self.picked)
    }

    pub fn take_vanished(&mut self) -> Vec<Gather> {
        std::mem::take(&mut self.vanished)
    }

    pub fn take_appeared(&mut self) -> Vec<Gather> {
        std::mem::take(&mut self.appeared)
    }

    /// Whether a chest was last seen in this player's own world, as far as the game said.
    pub fn at_home(&self, uid: u64, chest: &Chest, now: i64) -> bool {
        self.hosts.at_home(uid, chest.seen, now)
    }

    fn find(&mut self, group: u64, config: u64) -> Option<&mut Chest> {
        let mut chests = self.chests.iter_mut();
        chests.find(|c| (c.group, c.config) == (group, config))
    }

    fn silent(&self, now: i64) -> bool {
        !self.paused && self.told.is_some_and(|told| now - told > SILENCE_MS)
    }

    fn loading(&self, now: i64) -> bool {
        self.loading.is_some_and(|end| now < end)
    }

    /// The player only watches: a loading screen, a scene, or a dialogue that holds them.
    pub fn watching(&self, now: i64) -> bool {
        self.loading(now) || self.held(now)
    }

    fn held(&self, now: i64) -> bool {
        self.talking
            || self.silent(now)
            || self.back.is_some_and(|back| now - back < BACK_MS)
            || self.released.is_some_and(|end| now - end < TALKED_MS)
    }

    /// The player, once the game has had the time to send everything around.
    pub fn settled(&self) -> Option<Player> {
        let (since, last, _) = self.settled?;
        let here = self.player.filter(|p| self.world() == Some(p.scene));
        here.filter(|_| last - since >= SETTLED_MS)
    }

    fn settle(&mut self, now: i64, at: [f32; 3]) {
        let since = self.settled.filter(|(_, last, before)| {
            let away = (at[0] - before[0]).hypot(at[2] - before[2]);
            now - last <= SILENCE_MS && away <= LEAP
        });
        let since = since.map_or(now, |(since, ..)| since);
        self.settled = (!self.loading(now)).then_some((since, now, at));
    }
}

fn mark<T: Copy + PartialEq>(now: &mut T, before: &mut Option<T>, done: T, found: bool) {
    if found && *now != done {
        *before = Some(std::mem::replace(now, done));
    } else if !found && let Some(before) = before.take() {
        *now = before;
    }
}
