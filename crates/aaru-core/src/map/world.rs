//! What the game sends about the world around the player: chests, challenges, and where
//! they are.
//!
//! The server announces the chests near the player, about 100 to 150 m around, unless
//! they were opened before.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::capture::decoder::Direction;
use crate::map::Kind;
use crate::map::floors;
use crate::map::passed::sends;
use crate::map::routes;
use crate::protocol::tree::Message;
use crate::protocol::{self, Command};
use crate::wishes::{self, Banner};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Guarded, frozen, under brambles…
    Locked,
    Ready,
    Opened,
    /// Only to show a chest that is `missing`: older versions of Aaru could not read it in a file.
    #[serde(skip)]
    LikelyOpened,
}

/// How far from its chest a guard can stand. The farthest one seen was at 17 m; other
/// monsters of the group were more than 100 m away.
const GUARD: f32 = 40.;

/// How the numbers of birds, squirrels and so on begin.
const WILDLIFE: u64 = 28;

/// Its number in the group, and what it is.
type Guard = (u64, u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chest {
    /// With `config`, always the same chest, for every player.
    pub group: u64,
    pub config: u64,
    pub scene: u64,
    pub kind: Kind,
    /// The game's coordinates; the second one is the height.
    pub at: [f32; 3],
    pub state: State,
    /// In Unix milliseconds, the last time the game sent it.
    pub seen: i64,
    /// When Aaru saw the player open it.
    pub opened: Option<i64>,
    /// The monsters around it, while it is locked. Some only come out when the player is
    /// beside the chest.
    #[serde(default)]
    pub(crate) guards: Vec<Guard>,
    /// The reward of a challenge: some only come once that is won.
    #[serde(default)]
    pub challenge: bool,
    /// What to remove to unlock it.
    #[serde(default)]
    pub cover: Option<Cover>,
    /// Marked as opened by the player: what it was before. The game has the last word.
    #[serde(default)]
    pub marked: Option<State>,
    /// To take when it was last sent, but the game no longer sends it to a player who is near.
    #[serde(default)]
    pub missing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cover {
    /// To break.
    Rocks,
    /// To burn.
    Brambles,
    /// To melt.
    Ice,
}

impl Cover {
    fn of(state: Option<u64>) -> Option<Self> {
        let p = &protocol::current().object_state;
        let covers = [
            (p.brambles, Self::Brambles),
            (p.frozen, Self::Ice),
            (p.rock, Self::Rocks),
        ];
        let mut covers = covers.into_iter();
        covers
            .find(|(known, _)| state == Some(*known))
            .map(|(_, cover)| cover)
    }
}

impl State {
    /// For sure or not: there is nothing left to do there.
    pub fn is_opened(self) -> bool {
        matches!(self, Self::Opened | Self::LikelyOpened)
    }
}

impl Chest {
    /// What to show of it.
    pub fn shown(&self) -> State {
        match self.state {
            State::Opened => State::Opened,
            _ if self.missing => State::LikelyOpened,
            state => state,
        }
    }

    /// Each kind of monster that guards it, and how many.
    pub fn guards(&self) -> Vec<(u64, usize)> {
        let mut kinds: Vec<(u64, usize)> = Vec::new();
        for (_, kind) in self.guards.iter().filter(|_| self.state == State::Locked) {
            match kinds.iter_mut().find(|(known, _)| known == kind) {
                Some((_, count)) => *count += 1,
                None => kinds.push((*kind, 1)),
            }
        }
        kinds
    }

    /// True if it was not known.
    fn guarded_by(&mut self, monster: &Monster) -> bool {
        let away = (self.at[0] - monster.at[0]).hypot(self.at[2] - monster.at[2]);
        let new = self.state == State::Locked
            && self.group == monster.group
            && away <= GUARD
            && !self.guards.contains(&monster.guard);
        if new {
            self.guards.retain(|(config, _)| *config != monster.guard.0);
            self.guards.push(monster.guard);
        }
        new
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    /// Or failed: the game does not tell them apart.
    ToDo,
    Running,
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    #[default]
    Challenge,
    Seelie,
}

/// What starts a challenge, or the court of a Seelie. Its reward is a chest of the same
/// group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Challenge {
    /// With `config`, always the same one, for every player.
    pub group: u64,
    pub config: u64,
    pub scene: u64,
    pub at: [f32; 3],
    #[serde(default)]
    pub task: Task,
    /// Where the Seelie waited, when it was first seen.
    #[serde(default)]
    pub from: Option<[f32; 3]>,
    pub progress: Progress,
    /// In Unix milliseconds, the last time the game sent it.
    pub seen: i64,
    /// As for a chest.
    #[serde(default)]
    pub marked: Option<Progress>,
}

impl Challenge {
    /// Where to go.
    pub fn place(&self) -> [f32; 3] {
        self.from
            .filter(|_| self.progress == Progress::ToDo)
            .unwrap_or(self.at)
    }
}

/// A plant, an ore...
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gather {
    pub item: u64,
    pub at: [f32; 3],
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

/// The game tells where the player is about twice a second, even when they stand still. It
/// stops while a scene plays. In milliseconds: it can take up to 1.42 s in a fight.
const SILENCE_MS: i64 = 2000;
/// A dialogue or a loading screen can follow a scene: seen 1.8 s after it.
const BACK_MS: i64 = 2500;
/// A scene can follow a dialogue: seen 2.3 s before 1.5 s of silence.
const TALKED_MS: i64 = 3500;
/// The end of a dialogue also puts characters in place: it does not start another.
const PLACED_MS: i64 = 4000;
/// From the end of a loading screen to the game's picture, seen by Antoine to be late by 1
/// to 2 s. The player walks 2 to 4 s after it.
const LOADED_MS: i64 = 1500;
/// The longest one seen took 5.6 s. Its end may have been missed.
const LOADING_MS: i64 = 30_000;
/// Between two screens of the wishes, the game says that the menu closed, then opens it again
/// within 0.1 s.
const REOPENED_MS: i64 = 500;
/// After a teleport, the game sends what is around little by little.
const SETTLED_MS: i64 = 5000;
/// In metres, between two positions: farther, it is a teleport.
const LEAP: f32 = 60.;

#[derive(Default)]
pub struct World {
    pub chests: Vec<Chest>,
    pub challenges: Vec<Challenge>,
    pub player: Option<Player>,
    /// The floor they are on, on the official map. `None` at the surface.
    pub floor: Option<u64>,
    /// The bag, the map or the pause is open.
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
    /// In a dialogue that holds the player.
    talking: bool,
    /// The last end of a dialogue, or of a step of a quest.
    talked: Option<i64>,
    /// The end of a dialogue, until they walk.
    released: Option<i64>,
    scene: Option<u64>,
    /// In someone else's world, whose chests are not the player's.
    guest: bool,
    /// Chests and challenges around: their number of the moment, and which ones they are.
    around: HashMap<u64, (u64, u64)>,
    /// Those that came since the last loading screen: a chest can come after its guards.
    monsters: Vec<Monster>,
    /// Groups that hold a challenge.
    earned: HashSet<u64>,
    /// Groups with a pile of rocks.
    rocks: HashSet<u64>,
    avatars: HashSet<u64>,
    /// What there is to gather around, by number of the moment.
    gathers: HashMap<u64, Gather>,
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

    /// Another account.
    pub fn forget(&mut self) {
        self.chests.clear();
        self.challenges.clear();
    }

    /// Adds what was saved before. The ones already here are more recent.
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
    }

    /// The player says that a chest is opened, or takes it back.
    pub fn mark_chest(&mut self, group: u64, config: u64, found: bool) {
        if let Some(chest) = self.find(group, config) {
            chest.missing = false;
            mark(&mut chest.state, &mut chest.marked, State::Opened, found);
        }
    }

    /// The same for a challenge or a Seelie.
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

    /// True if a chest or a challenge changed.
    pub fn command(&mut self, at: i64, dir: Direction, id: u16, message: &[u8]) -> bool {
        let p = protocol::current();
        let mut changed = false;
        for (id, message) in p.open(id, message) {
            let command = p.identify(id);
            let wanted = matches!(
                command,
                Some(
                    Command::Scene
                        | Command::Wonderland
                        | Command::Appear
                        | Command::Team
                        | Command::Loading
                        | Command::LoadingEnd
                        | Command::Cast
                        | Command::Menu
                        | Command::Wish
                        | Command::WishScreen
                        | Command::WishList
                        | Command::Combat
                        | Command::ObjectState
                        | Command::Challenge
                        | Command::ChestOpened
                        | Command::Disappear
                        | Command::TalkStart
                        | Command::TalkEnd
                )
            );
            let Some(message) = wanted.then(|| Message::new(message)).flatten() else {
                continue;
            };
            changed |= match (dir, command) {
                (Direction::Received, Some(Command::Scene)) => {
                    self.enter(at, message.int(p.scene.id));
                    self.guest = message.int(p.scene.place).is_some_and(|place| place > 1);
                    false
                }
                // No scene comes there.
                (Direction::Received, Some(Command::Wonderland)) => {
                    self.stop_watching(at);
                    false
                }
                (Direction::Received, Some(Command::Loading)) => {
                    self.loading = Some(at + LOADING_MS);
                    self.wish_screen = None;
                    self.told = None;
                    false
                }
                (Direction::Sent, Some(Command::LoadingEnd)) => {
                    self.loading = Some(at + LOADED_MS);
                    false
                }
                (Direction::Received, Some(Command::Team)) => {
                    self.join(message);
                    false
                }
                (Direction::Sent, Some(Command::Menu)) => {
                    self.turn_menu(at, message.int(p.menu.open) == Some(1));
                    false
                }
                (_, Some(Command::Wish | Command::WishScreen | Command::WishList)) => {
                    self.wish(at, dir, command, message);
                    false
                }
                (_, Some(Command::Cast)) => {
                    self.told = self.told.map(|_| at);
                    // A fight can follow a dialogue at once.
                    self.loading = None;
                    self.talking = false;
                    self.released = None;
                    false
                }
                (Direction::Received, Some(Command::Appear)) => {
                    let entities = message.messages(p.appear.entity);
                    let changes = entities.filter(|entity| self.appear(at, *entity));
                    changes.count() > 0
                }
                (Direction::Received, Some(Command::ObjectState)) => self.change(at, message),
                (Direction::Received, Some(Command::Challenge)) => {
                    let group = message.int(p.challenge.group);
                    group.is_some_and(|group| self.earn(group))
                }
                (Direction::Received, Some(Command::ChestOpened)) => self.open(at, message),
                (Direction::Received, Some(Command::Disappear)) => self.take(at, message),
                // What the player's own game says, never someone else's.
                (Direction::Sent, Some(Command::TalkStart)) => {
                    self.talking = self.talked.is_none_or(|end| at - end >= PLACED_MS);
                    false
                }
                (Direction::Sent, Some(Command::TalkEnd)) => {
                    if std::mem::take(&mut self.talking) {
                        self.released = Some(at);
                    }
                    self.talked = Some(at);
                    false
                }
                (Direction::Sent, Some(Command::Combat)) => self.follow(at, message),
                _ => false,
            };
        }
        changed
    }

    fn turn_menu(&mut self, at: i64, open: bool) {
        self.menu = open;
        if open {
            // Another menu than the wish screen, maybe.
            self.wish_screen = self.wish_screen(at);
            self.menu_closed = None;
        } else {
            self.menu_closed = self.menu_closed.or(Some(at));
        }
    }

    /// The game opens the wish screen, or its server answers with the banners on offer or a result.
    fn wish(&mut self, at: i64, dir: Direction, command: Option<Command>, message: Message) {
        if command == Some(Command::Wish) {
            let banner = message.int(protocol::current().wish.banner);
            let banner = banner.and_then(|code| Banner::of(u16::try_from(code).ok()?));
            self.wished = banner.map(|banner| (at, banner));
        } else if dir == Direction::Received {
            self.banners = wishes::offered(message);
        } else {
            self.wish_screen = Some(at);
            self.menu_closed = None;
        }
    }

    /// When the wish screen opened or last changed banner, if it is still there: it is a menu like the others.
    pub fn wish_screen(&self, now: i64) -> Option<i64> {
        let closed = self.menu_closed;
        self.wish_screen
            .filter(|_| closed.is_none_or(|closed| now - closed < REOPENED_MS))
    }

    fn enter(&mut self, at: i64, scene: Option<u64>) {
        self.scene = scene;
        self.player = None;
        self.floor = None;
        self.stop_watching(at);
        self.around.clear();
        self.monsters.clear();
        self.rocks.clear();
        self.avatars.clear();
        self.gathers.clear();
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
            .filter(|scene| world.contains(scene) && !self.guest)
    }

    /// What there is to gather around: the game announces it about 100 m away.
    pub fn gathers(&self) -> impl Iterator<Item = &Gather> {
        self.gathers.values()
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

    /// Something to gather, if it is.
    fn grow(&mut self, id: u64, gadget: Message, place: [f32; 3]) {
        let p = &protocol::current().entity;
        let gather = gadget.message(p.gadget_gather);
        let item = gather.and_then(|gather| gather.int(p.gather_item));
        let of_kind = || routes::gathered_from(gadget.int(p.gadget_kind)?);
        if let Some(item) = item.or_else(of_kind) {
            let gather = Gather { item, at: place };
            self.gathers.insert(id, gather);
            self.appeared.push(gather);
        }
    }

    fn find(&mut self, group: u64, config: u64) -> Option<&mut Chest> {
        let mut chests = self.chests.iter_mut();
        chests.find(|c| (c.group, c.config) == (group, config))
    }

    /// Some of the player's characters only come with the team.
    fn join(&mut self, message: Message) {
        let p = protocol::current();
        let members = message.messages(p.team.member);
        let entities = members.filter_map(|member| member.message(p.team.entity));
        let avatars = entities.filter(|entity| entity.message(p.entity.avatar).is_some());
        let ids = avatars.filter_map(|entity| entity.int(p.entity.id));
        self.avatars.extend(ids);
    }

    fn appear(&mut self, at: i64, entity: Message) -> bool {
        let p = &protocol::current().entity;
        let Some(id) = entity.int(p.id) else {
            return false;
        };
        let motion = entity.message(p.motion);
        let place = motion.and_then(|m| position(m, protocol::current().motion.position));
        if entity.message(p.avatar).is_some() {
            self.avatars.insert(id);
            return false;
        }
        let (Some(scene), Some(place)) = (self.world(), place) else {
            return false;
        };
        if let Some(monster) = entity.message(p.monster) {
            return self.guard(monster, place);
        }
        let Some(gadget) = entity.message(p.gadget) else {
            return false;
        };
        self.grow(id, gadget, place);
        let (Some(number), Some(group), Some(config)) = (
            gadget.int(p.gadget_kind),
            gadget.int(p.gadget_group),
            gadget.int(p.gadget_config),
        ) else {
            return false;
        };
        if number == protocol::current().rocks.gadget {
            self.rocks.insert(group);
            let chests = self.chests.iter_mut().filter(|c| c.group == group);
            let new = chests.filter(|c| c.cover.is_none());
            return new.map(|chest| chest.cover = Some(Cover::Rocks)).count() > 0;
        }
        let mut found = Challenge {
            group,
            config,
            scene,
            at: place,
            task: Task::Seelie,
            from: None,
            progress: Progress::ToDo,
            seen: at,
            marked: None,
        };
        if number == protocol::current().seelie.guide {
            found.from = Some(place);
            return self.wait(found);
        }
        if let Some(task) = task(number) {
            self.around.insert(id, (group, config));
            found.task = task;
            found.progress = progress(task, gadget.int(p.gadget_state));
            // The same one, or its Seelie seen alone.
            let known =
                |c: &Challenge| c.group == group && (c.config == config || c.from == Some(c.at));
            let before = self.challenges.iter().find(|c| known(c));
            found.from = before.and_then(|c| c.from);
            self.challenges.retain(|c| !known(c));
            self.challenges.push(found);
            if task == Task::Challenge {
                self.earn(group);
            }
            return true;
        }
        let Some(kind) = Kind::of_gadget(number) else {
            return false;
        };
        self.around.insert(id, (group, config));
        let state = state(gadget.int(p.gadget_state));
        let rocks = self.rocks.contains(&group).then_some(Cover::Rocks);
        let cover = Cover::of(gadget.int(p.gadget_state)).or(rocks);
        let mut chest = Chest {
            group,
            config,
            scene,
            kind,
            at: place,
            state,
            seen: at,
            opened: None,
            guards: Vec::new(),
            challenge: self.earned.contains(&group),
            cover,
            marked: None,
            missing: false,
        };
        if let Some(known) = self.find(group, config) {
            chest.opened = known.opened;
            chest.guards = std::mem::take(&mut known.guards);
            chest.challenge |= known.challenge;
            chest.cover = chest.cover.or(known.cover);
        }
        for monster in &self.monsters {
            chest.guarded_by(monster);
        }
        match self.find(group, config) {
            Some(known) => *known = chest,
            None => self.chests.push(chest),
        }
        true
    }

    /// True if a chest was not known to be its reward. An unlocked one beside a challenge
    /// has another group.
    fn earn(&mut self, group: u64) -> bool {
        self.earned.insert(group);
        let chests = self.chests.iter_mut();
        let new = chests.filter(|c| c.group == group && !c.challenge);
        new.map(|chest| chest.challenge = true).count() > 0
    }

    /// A Seelie, which can come before or after its court. Alone, it stands for both.
    fn wait(&mut self, guide: Challenge) -> bool {
        let group = guide.group;
        let courts = self.challenges.iter_mut();
        let mut known = courts.filter(|c| c.group == group && c.task == Task::Seelie);
        let Some(first) = known.next() else {
            self.challenges.push(guide);
            return true;
        };
        // On its way, it is not where it waited.
        let court = std::iter::once(first)
            .chain(known)
            .find(|c| c.from.is_none());
        court.map(|court| court.from = guide.from).is_some()
    }

    fn guard(&mut self, monster: Message, at: [f32; 3]) -> bool {
        let p = &protocol::current().entity;
        let (Some(kind), Some(group), Some(config)) = (
            monster
                .int(p.monster_id)
                .filter(|id| id / 1_000_000 != WILDLIFE),
            monster.int(p.monster_group),
            monster.int(p.monster_config),
        ) else {
            return false;
        };
        let guard = (config, kind);
        let monster = Monster { group, guard, at };
        let known = self.monsters.iter();
        let mut known = known.filter(|m| (m.group, m.guard) == (group, guard));
        if known.next().is_some() {
            return false;
        }
        let mut changed = false;
        for chest in &mut self.chests {
            changed |= chest.guarded_by(&monster);
        }
        self.monsters.push(monster);
        changed
    }

    fn change(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().object_state;
        let chest = message.int(p.entity).and_then(|id| self.around.get(&id));
        let Some((group, config)) = chest.copied() else {
            return false;
        };
        let mut challenges = self.challenges.iter_mut();
        if let Some(known) = challenges.find(|c| (c.group, c.config) == (group, config)) {
            let progress = progress(known.task, message.int(p.state));
            known.seen = at;
            known.marked = None;
            return std::mem::replace(&mut known.progress, progress) != progress;
        }
        let state = state(message.int(p.state));
        self.set(at, group, config, state)
    }

    /// An oculus or a Mora chest that goes away was taken, or is too far.
    fn take(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().disappear;
        let taken = message.int(p.reason) == Some(p.taken);
        let mut changed = false;
        for id in message.ints(p.entities) {
            if let Some(gather) = self.gathers.remove(&id) {
                let away = if taken {
                    &mut self.picked
                } else {
                    &mut self.vanished
                };
                away.push(gather);
            }
            let known = self.around.remove(&id).filter(|_| taken);
            let found = known.and_then(|(group, config)| self.find(group, config));
            let found = found.filter(|c| matches!(c.kind, Kind::Oculus(_) | Kind::Mora));
            if let Some((group, config)) = found.map(|c| (c.group, c.config)) {
                changed |= self.set(at, group, config, State::Opened);
            }
        }
        changed
    }

    fn open(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().chest_opened;
        match (message.int(p.group), message.int(p.config)) {
            (Some(group), Some(config)) => self.set(at, group, config, State::Opened),
            _ => false,
        }
    }

    fn set(&mut self, at: i64, group: u64, config: u64, state: State) -> bool {
        let Some(chest) = self
            .find(group, config)
            .filter(|c| c.state != state || c.marked.is_some() || c.missing)
        else {
            return false;
        };
        chest.state = state;
        chest.seen = at;
        chest.marked = None;
        chest.missing = false;
        if state == State::Opened {
            chest.opened = Some(at);
        }
        true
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

    /// The Mora chests to take that should be around, and are not. The others can be hidden by a
    /// puzzle.
    fn miss(&mut self) -> bool {
        let Some(player) = self.settled() else {
            return false;
        };
        let mut changed = false;
        for chest in &mut self.chests {
            let known = (chest.group, chest.config);
            if chest.kind == Kind::Mora
                && chest.scene == player.scene
                && chest.state != State::Opened
                && !chest.missing
                && sends(player.at, chest.at)
                && !self.around.values().any(|around| *around == known)
            {
                chest.missing = true;
                changed = true;
            }
        }
        changed
    }

    /// True if a chest is missing.
    fn follow(&mut self, now: i64, message: Message) -> bool {
        let p = protocol::current();
        let Some(scene) = self.scene else {
            return false;
        };
        for entry in message.messages(p.combat.entry) {
            if entry.int(p.combat.kind) != Some(p.combat.motion) {
                continue;
            }
            let data = entry.message(p.combat.data);
            // Monsters move in the same messages.
            let data = data.filter(|d| {
                let id = d.int(p.motion.entity);
                id.is_some_and(|id| self.avatars.contains(&id))
            });
            let Some(info) = data.and_then(|d| d.message(p.motion.info)) else {
                continue;
            };
            let Some(at) = position(info, p.motion.position) else {
                continue;
            };
            let turn = info.message(p.motion.rotation).and_then(|r| r.float(2));
            // The game counts from the west.
            let facing = (turn.unwrap_or_default() + 270.).rem_euclid(360.);
            self.floor = floors::at(scene, at, self.floor);
            self.player = Some(Player { scene, at, facing });
            self.settle(now, at);
            if self.silent(now) {
                self.back = Some(now);
            }
            // A teleport starts with a few positions, then none for up to 2 s: not a scene.
            self.told = (!self.loading(now)).then_some(now);
            let state = info.int(p.motion.state);
            self.paused = state == Some(p.motion.paused);
            // They walk: nothing holds them, even if the end of the dialogue was missed.
            if state != Some(p.motion.still) {
                self.talking = false;
                self.released = None;
            }
        }
        self.miss()
    }
}

fn mark<T: Copy + PartialEq>(now: &mut T, before: &mut Option<T>, done: T, found: bool) {
    if found && *now != done {
        *before = Some(std::mem::replace(now, done));
    } else if !found && let Some(before) = before.take() {
        *now = before;
    }
}

/// A coordinate at zero is left out.
fn position(message: Message, field: u32) -> Option<[f32; 3]> {
    let place = message.message(field)?;
    let place = [1, 2, 3].map(|axis| place.float(axis).unwrap_or_default());
    place.iter().all(|v| v.is_finite()).then_some(place)
}

/// `None` when this object of the game is not one.
fn task(gadget: u64) -> Option<Task> {
    let p = protocol::current();
    if p.challenge.starters.contains(&gadget) {
        return Some(Task::Challenge);
    }
    p.seelie.courts.contains(&gadget).then_some(Task::Seelie)
}

fn progress(task: Task, value: Option<u64>) -> Progress {
    let p = protocol::current();
    let (running, done) = match task {
        Task::Challenge => (p.challenge.running, p.challenge.done),
        Task::Seelie => (p.seelie.arrived, p.seelie.done),
    };
    match value.unwrap_or_default() {
        state if state == running => Progress::Running,
        state if state == done => Progress::Done,
        _ => Progress::ToDo,
    }
}

fn state(value: Option<u64>) -> State {
    match value.unwrap_or_default() {
        0 => State::Ready,
        opened if opened == protocol::current().object_state.opened => State::Opened,
        _ => State::Locked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(field: u32, kind: u32) -> Vec<u8> {
        let mut out = Vec::new();
        varint(&mut out, u64::from(field << 3 | kind));
        out
    }

    fn varint(out: &mut Vec<u8>, mut value: u64) {
        while value > 0x7f {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    fn int(field: u32, value: u64) -> Vec<u8> {
        let mut out = key(field, 0);
        varint(&mut out, value);
        out
    }

    fn float(field: u32, value: f32) -> Vec<u8> {
        [key(field, 5), value.to_le_bytes().to_vec()].concat()
    }

    fn message(field: u32, parts: &[Vec<u8>]) -> Vec<u8> {
        let body = parts.concat();
        let mut out = key(field, 2);
        varint(&mut out, body.len() as u64);
        [out, body].concat()
    }

    fn at(x: f32, z: f32) -> Vec<u8> {
        message(1, &[float(1, x), float(2, 200.), float(3, z)])
    }

    /// The chest opened in Sumeru when these numbers were found, guarded by a camp.
    fn chest(id: u64, state: u64) -> Vec<u8> {
        let gadget = [
            int(1, 70211012),
            int(2, 133319035),
            int(3, 35002),
            int(6, state),
        ];
        let parts = [
            int(2, id),
            message(4, &[at(1324., 5888.)]),
            message(13, &gadget),
        ];
        message(7, &parts)
    }

    fn received(world: &mut World, at: i64, id: u16, body: &[u8]) -> bool {
        world.command(at, Direction::Received, id, body)
    }

    fn in_teyvat() -> World {
        let mut world = World::default();
        received(&mut world, 0, 9390, &int(8, 3));
        world
    }

    #[test]
    fn follows_a_chest_until_it_is_opened() {
        let mut world = in_teyvat();
        assert!(received(&mut world, 1, 23648, &chest(77, 101)));
        assert_eq!(world.chests[0].state, State::Locked);
        assert!(received(&mut world, 2, 20205, &int(8, 77)));
        assert_eq!(world.chests[0].state, State::Ready);
        let opened = [int(7, 133319035), int(13, 35002), int(14, 3)].concat();
        assert!(received(&mut world, 3, 6884, &opened));
        assert_eq!(world.chests[0].opened, Some(3));
        // The server says so twice.
        let again = [int(8, 77), int(14, 102)].concat();
        assert!(!received(&mut world, 4, 20205, &again));
        assert_eq!(world.chests.len(), 1);
    }

    #[test]
    fn tells_what_is_gathered_from_what_goes_out_of_sight() {
        let mut world = in_teyvat();
        // Neither has a group. The second one does not say its item.
        let plant = |id, gadget: &[Vec<u8>]| {
            let parts = [int(2, id), message(4, &[at(10., 20.)]), message(13, gadget)];
            message(7, &parts)
        };
        let qingxin = [int(1, 70_540_001), message(13, &[int(1, 100_031)])];
        received(&mut world, 1, 23648, &plant(5, &qingxin));
        received(&mut world, 1, 23648, &plant(6, &[int(1, 70_290_123)]));
        let mut items: Vec<_> = world.gathers().map(|gather| gather.item).collect();
        items.sort_unstable();
        assert_eq!(items, [100_031, 100_958]);
        let gone = |id, reason| [int(11, id), int(5, reason)].concat();
        received(&mut world, 2, 21033, &gone(6, 5));
        assert!(world.take_picked().is_empty());
        received(&mut world, 3, 21033, &gone(5, 6));
        let picked = world.take_picked();
        assert_eq!((picked[0].item, picked[0].at), (100_031, [10., 200., 20.]));
        assert_eq!((world.gathers().count(), world.take_picked().len()), (0, 0));
    }

    #[test]
    fn a_locked_chest_knows_its_guards() {
        let monster = |config, x| {
            let parts = [
                int(2, 900 + config),
                message(4, &[at(x, 5888.)]),
                message(11, &[int(1, 20011201), int(2, 133319035), int(3, config)]),
            ];
            message(7, &parts)
        };
        let mut world = in_teyvat();
        assert!(!received(&mut world, 1, 23648, &monster(1, 1330.)));
        received(&mut world, 2, 23648, &chest(77, 101));
        // An ambush, then the same one again after a walk.
        assert!(received(&mut world, 3, 23648, &monster(2, 1320.)));
        assert!(!received(&mut world, 4, 23648, &monster(2, 1320.)));
        // Of the same group, but far away.
        assert!(!received(&mut world, 5, 23648, &monster(3, 1500.)));
        assert_eq!(world.chests[0].guards(), [(20011201, 2)]);
        // The chest is sent again: its guards are still known.
        received(&mut world, 6, 23648, &chest(78, 101));
        assert_eq!(world.chests[0].guards(), [(20011201, 2)]);
        received(&mut world, 7, 20205, &int(8, 78));
        assert!(world.chests[0].guards().is_empty());
    }

    #[test]
    fn a_chest_can_be_the_reward_of_a_challenge() {
        let mut world = in_teyvat();
        // As the game does: the start first, then the chest.
        assert!(!received(&mut world, 1, 5228, &int(13, 133319035)));
        received(&mut world, 2, 23648, &chest(77, 101));
        assert!(world.chests[0].challenge);
        let mut world = in_teyvat();
        received(&mut world, 1, 23648, &chest(77, 101));
        assert!(!world.chests[0].challenge);
        let starter = [int(1, 70350083), int(2, 133319035), int(3, 9)];
        let parts = [int(2, 5), message(4, &[at(0., 0.)]), message(13, &starter)];
        assert!(received(&mut world, 2, 23648, &message(7, &parts)));
        assert!(world.chests[0].challenge);
        assert_eq!(world.challenges[0].progress, Progress::ToDo);
        // Started, failed, won, then sent again.
        for (state, progress) in [
            (201, Progress::Running),
            (0, Progress::ToDo),
            (202, Progress::Done),
        ] {
            let change = [int(8, 5), int(14, state)].concat();
            assert!(received(&mut world, 3, 20205, &change));
            assert_eq!(world.challenges[0].progress, progress);
        }
        received(&mut world, 4, 23648, &message(7, &parts));
        assert_eq!(world.challenges.len(), 1);
        // The chest is still followed.
        assert_eq!(world.chests[0].state, State::Locked);
    }

    #[test]
    fn a_seelie_waits_away_from_its_court() {
        let object = |id, kind, config, state, x| {
            let gadget = [
                int(1, kind),
                int(2, 133003411),
                int(3, config),
                int(6, state),
            ];
            let parts = [int(2, id), message(4, &[at(x, 0.)]), message(13, &gadget)];
            message(7, &parts)
        };
        let guide = object(8, 70710010, 2, 0, 100.);
        let court = object(9, 70710006, 1, 0, 50.);
        for parts in [[&guide, &court], [&court, &guide]] {
            let mut world = in_teyvat();
            for part in parts {
                assert!(received(&mut world, 1, 23648, part));
                assert_eq!(world.challenges.len(), 1);
            }
            assert_eq!(world.challenges.len(), 1);
            assert_eq!(world.challenges[0].config, 1);
            assert_eq!(world.challenges[0].task, Task::Seelie);
            assert_eq!(world.challenges[0].place()[0], 100.);
            // It moves: where it waited does not change.
            received(&mut world, 2, 23648, &object(8, 70710010, 2, 0, 70.));
            assert_eq!(world.challenges[0].place()[0], 100.);
            for (state, progress) in [(201, Progress::Running), (203, Progress::Done)] {
                let change = [int(8, 9), int(14, state)].concat();
                assert!(received(&mut world, 3, 20205, &change));
                assert_eq!(world.challenges[0].progress, progress);
                assert_eq!(world.challenges[0].place()[0], 50.);
            }
        }
    }

    #[test]
    fn a_seelie_of_the_desert_is_known_as_soon_as_its_court_is() {
        let object = |id, kind, config, state, x| {
            let gadget = [
                int(1, kind),
                int(2, 133310463),
                int(3, config),
                int(6, state),
            ];
            let parts = [int(2, id), message(4, &[at(x, 0.)]), message(13, &gadget)];
            message(7, &parts)
        };
        let mut world = in_teyvat();
        received(&mut world, 1, 23648, &object(8, 70710010, 2, 0, 100.));
        // As saved while its court was not known, then sent once it is done.
        let saved = std::mem::take(&mut world.challenges);
        world.complete(Vec::new(), saved);
        received(&mut world, 2, 23648, &object(9, 70330331, 1, 203, 50.));
        assert_eq!(world.challenges.len(), 1);
        assert_eq!(world.challenges[0].progress, Progress::Done);
        assert_eq!(world.challenges[0].place()[0], 50.);
    }

    #[test]
    fn a_mora_chest_that_goes_away_was_taken() {
        let gadget = [int(1, 70210105), int(2, 133401001), int(3, 1)];
        let parts = [int(2, 7), message(4, &[at(0., 0.)]), message(13, &gadget)];
        let mut world = in_teyvat();
        for (reason, state) in [(5, State::Ready), (6, State::Opened)] {
            received(&mut world, 1, 23648, &message(7, &parts));
            let gone = [int(5, reason), int(11, 7)].concat();
            received(&mut world, 2, 21033, &gone);
            assert_eq!(world.chests[0].state, state);
        }
    }

    #[test]
    fn a_mora_chest_that_no_longer_comes_was_probably_opened() {
        let gadget = [int(1, 70210105), int(2, 133401001), int(3, 1)];
        let parts = [int(2, 7), message(4, &[at(0., 0.)]), message(13, &gadget)];
        let crate_ = message(7, &parts);
        let mut world = in_teyvat();
        received(&mut world, 1, 23648, &crate_);
        let avatar = message(7, &[int(2, 5), message(10, &[int(2, 10000087)])]);
        received(&mut world, 1, 23648, &avatar);
        let walk = |world: &mut World, from: i64, x: f32| {
            (0..=6).fold(false, |changed, second| {
                let info = message(2, &[at(x, 0.), int(4, 4)]);
                let moving = message(11, &[message(4, &[int(1, 5), info]), int(5, 7)]);
                changed | world.command(from + second * 1000, Direction::Sent, 4369, &moving)
            })
        };
        // Beside it, then after a teleport: the game sends it, then does not.
        assert!(!walk(&mut world, 1000, 10.));
        received(&mut world, 9000, 9390, &int(8, 3));
        assert!(world.settled().is_none());
        assert_eq!(world.chests[0].shown(), State::Ready);
        received(&mut world, 9000, 23648, &avatar);
        assert!(!walk(&mut world, 10_000, 200.));
        assert!(walk(&mut world, 20_000, 10.));
        assert_eq!(world.chests[0].shown(), State::LikelyOpened);
        // What is saved can be read by older versions.
        assert_eq!(world.chests[0].state, State::Ready);
        serde_json::to_vec(&world.chests).unwrap();
        assert!(received(&mut world, 30_000, 23648, &crate_));
        assert_eq!(world.chests[0].shown(), State::Ready);
    }

    #[test]
    fn the_game_has_the_last_word_on_what_the_player_marks() {
        let mut world = in_teyvat();
        received(&mut world, 1, 23648, &chest(77, 101));
        let key = (133319035, 35002);
        world.mark_chest(key.0, key.1, true);
        assert_eq!(world.chests[0].state, State::Opened);
        world.mark_chest(key.0, key.1, false);
        assert_eq!(world.chests[0].state, State::Locked);
        world.mark_chest(key.0, key.1, true);
        received(&mut world, 2, 23648, &chest(77, 0));
        assert_eq!(world.chests[0].state, State::Ready);
        world.mark_chest(key.0, key.1, true);
        let opened = [int(7, key.0), int(13, key.1), int(14, 3)].concat();
        assert!(received(&mut world, 3, 6884, &opened));
        assert_eq!(world.chests[0].opened, Some(3));
        // Nothing left to take back.
        world.mark_chest(key.0, key.1, false);
        assert_eq!(world.chests[0].state, State::Opened);
    }

    #[test]
    fn an_oculus_is_picked_up() {
        let gadget = [int(1, 70590004), int(2, 133001803), int(3, 1730)];
        let parts = [int(2, 7), message(4, &[at(0., 0.)]), message(13, &gadget)];
        let oculus = message(7, &parts);
        let mut world = in_teyvat();
        for (reason, state) in [(5, State::Ready), (6, State::Opened)] {
            received(&mut world, 1, 23648, &oculus);
            assert_eq!(world.chests[0].state, State::Ready);
            let gone = [int(5, reason), int(11, 7)].concat();
            received(&mut world, 2, 21033, &gone);
            assert_eq!(world.chests[0].state, state);
        }
        assert_eq!(world.chests[0].kind, Kind::Oculus(107001));
        // Saved like the chests.
        let json = serde_json::to_vec(&world.chests).unwrap();
        assert_eq!(
            serde_json::from_slice::<Vec<Chest>>(&json).unwrap(),
            world.chests
        );
    }

    #[test]
    fn ignores_what_is_not_in_the_open_world() {
        let mut world = World::default();
        assert!(!received(&mut world, 1, 23648, &chest(77, 0)));
        received(&mut world, 2, 9390, &int(8, 20001));
        assert!(!received(&mut world, 3, 23648, &chest(77, 0)));
        // As a guest of someone else.
        received(&mut world, 4, 9390, &[int(8, 3), int(13, 2)].concat());
        assert!(!received(&mut world, 5, 23648, &chest(77, 0)));
    }

    #[test]
    fn only_follows_the_player_s_own_characters() {
        let mut world = in_teyvat();
        let avatar = message(7, &[int(2, 5), message(10, &[int(2, 10000087)])]);
        received(&mut world, 1, 23648, &avatar);
        let moving = |id| {
            let info = message(2, &[at(10., 20.), message(2, &[float(2, 90.)])]);
            message(11, &[message(4, &[int(1, id), info]), int(5, 7)])
        };
        world.command(2, Direction::Sent, 4369, &moving(6));
        assert_eq!(world.player, None);
        world.command(3, Direction::Received, 4369, &moving(5));
        assert_eq!(world.player, None);
        // As the game sends it, in a batch.
        let batch = message(10, &[message(1, &[moving(5)]), int(10, 4369)]);
        world.command(4, Direction::Sent, 4746, &batch);
        let player = world.player.unwrap();
        assert_eq!((player.at, player.facing), ([10., 200., 20.], 0.));
        received(&mut world, 5, 9390, &int(8, 3));
        assert_eq!(world.player, None);
    }

    #[test]
    fn knows_when_the_player_only_watches() {
        let mut world = in_teyvat();
        let avatar = message(5, &[int(2, 5), message(10, &[int(2, 10000087)])]);
        received(&mut world, 1, 6295, &message(10, &[avatar]));
        let stand = |world: &mut World, now, state| {
            let info = message(2, &[at(10., 20.), int(4, state)]);
            let moving = message(11, &[message(4, &[int(1, 5), info]), int(5, 7)]);
            world.command(now, Direction::Sent, 4369, &moving);
        };
        // Not told yet.
        assert!(!world.watching(60_000));
        stand(&mut world, 1000, 2);
        assert!(!world.watching(1000 + SILENCE_MS) && world.watching(1001 + SILENCE_MS));
        // An attack can stop the position.
        world.command(2500, Direction::Sent, 20286, &[]);
        assert!(!world.watching(2500 + SILENCE_MS));
        // Back after a scene, which a dialogue may follow.
        stand(&mut world, 30_000, 2);
        assert!(world.watching(31_400));
        for now in [31_000, 32_000, 30_000 + BACK_MS] {
            stand(&mut world, now, 2);
        }
        assert!(!world.watching(30_000 + BACK_MS));

        world.command(40_000, Direction::Sent, 25063, &[]);
        stand(&mut world, 40_200, 2);
        stand(&mut world, 41_500, 2);
        assert!(world.watching(41_500));
        world.command(41_600, Direction::Sent, 26297, &[]);
        world.command(42_600, Direction::Sent, 25063, &[]);
        // A scene may follow, unless they walk.
        stand(&mut world, 42_700, 2);
        assert!(world.watching(42_700));
        stand(&mut world, 43_000, 4);
        assert!(!world.watching(43_000));
        // A step of a quest without dialogue.
        world.command(43_500, Direction::Sent, 26297, &[]);
        assert!(!world.watching(43_500));
        // The end was missed.
        world.command(50_000, Direction::Sent, 25063, &[]);
        assert!(world.watching(50_000));
        for now in [50_100, 51_100, 52_700] {
            stand(&mut world, now, 4);
        }
        assert!(!world.watching(52_700));
        // A fight starts.
        world.command(52_710, Direction::Sent, 25063, &[]);
        assert!(world.watching(52_710));
        world.command(52_720, Direction::Sent, 20286, &[]);
        assert!(!world.watching(52_720));
        // Silences of ordinary play.
        stand(&mut world, 52_800, 37);
        assert!(!world.watching(60_000));
        stand(&mut world, 60_000, 2);
        assert!(!world.watching(60_000));
        world.command(60_100, Direction::Sent, 830, &int(9, 1));
        assert!(world.menu && !world.watching(60_100));
        world.command(60_200, Direction::Sent, 830, &[]);
        assert!(!world.menu);
        // A teleport, without the end of a scene after it.
        received(&mut world, 60_300, 28255, &[]);
        stand(&mut world, 60_400, 2);
        assert!(world.watching(60_400) && world.watching(63_000));
        world.command(63_000, Direction::Sent, 21559, &[]);
        assert!(world.watching(62_999 + LOADED_MS) && !world.watching(63_000 + LOADED_MS));
        stand(&mut world, 64_600, 2);
        assert!(!world.watching(64_600));
        // Its end was missed.
        received(&mut world, 65_000, 28255, &[]);
        assert!(world.watching(65_000) && !world.watching(65_000 + LOADING_MS));
        // The Wonderland does not tell it.
        received(&mut world, 96_000, 3661, &int(9, 1));
        assert!(!world.watching(99_000));
    }

    #[test]
    fn keeps_what_was_saved() {
        let mut world = in_teyvat();
        received(&mut world, 1, 23648, &chest(77, 0));
        let saved = Chest {
            config: 2,
            opened: Some(9),
            state: State::Opened,
            ..world.chests[0].clone()
        };
        world.complete(vec![saved], Vec::new());
        assert_eq!(world.chests.len(), 2);
        world.leave();
        assert_eq!(world.chests.len(), 2);
    }

    #[test]
    fn brambles_are_a_state_of_the_chest() {
        let mut world = in_teyvat();
        received(&mut world, 1, 23648, &chest(77, 104));
        assert_eq!(world.chests[0].state, State::Locked);
        assert_eq!(world.chests[0].cover, Some(Cover::Brambles));
        received(&mut world, 2, 20205, &int(8, 77));
        assert_eq!(world.chests[0].state, State::Ready);
    }

    #[test]
    fn follows_the_wish_screen_until_its_menu_closes() {
        let mut world = World::default();
        let menu = |world: &mut World, at, open: bool| {
            let message = if open { int(9, 1) } else { Vec::new() };
            world.command(at, Direction::Sent, 830, &message);
        };
        // The pause is not the wish screen.
        menu(&mut world, 1_000, true);
        assert_eq!(world.wish_screen(1_000), None);
        assert_eq!(world.wished, None);
        menu(&mut world, 2_000, false);
        // Whichever of the two comes first.
        for (at, screen_first) in [(10_000, true), (30_000, false)] {
            if !screen_first {
                menu(&mut world, at, true);
            }
            world.command(at, Direction::Sent, 27996, &[]);
            if screen_first {
                menu(&mut world, at, true);
            }
            assert_eq!(world.wish_screen(at + 5_000), Some(at));
            // A wish, as recorded.
            menu(&mut world, at + 5_000, false);
            received(&mut world, at + 5_030, 24736, &int(15, 302));
            assert_eq!(world.wished, Some((at + 5_030, Banner::Weapon)));
            menu(&mut world, at + 5_110, true);
            menu(&mut world, at + 7_622, false);
            menu(&mut world, at + 7_622, true);
            assert_eq!(world.wish_screen(at + 9_000), Some(at));
            menu(&mut world, at + 10_000, false);
            assert_eq!(world.wish_screen(at + 10_100), Some(at));
            assert_eq!(world.wish_screen(at + 10_000 + REOPENED_MS), None);
            // The bag, later.
            menu(&mut world, at + 15_000, true);
            assert_eq!(world.wish_screen(at + 15_000), None);
        }
        // A loading screen, without the end of the menu.
        world.command(50_000, Direction::Sent, 27996, &[]);
        received(&mut world, 51_000, 28255, &[]);
        assert_eq!(world.wish_screen(51_000), None);
    }
}
