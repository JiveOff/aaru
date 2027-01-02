//! What the game says of the world.

use super::challenge::{Challenge, Progress, Task, progress, task};
use super::chest::{Chest, Cover, State, WILDLIFE, state};
use super::{Enemy, Gather, Monster, Player, World};
use crate::capture::decoder::Direction;
use crate::map::passed::sends;
use crate::map::{Kind, floors, routes};
use crate::protocol::tree::Message;
use crate::protocol::{Command, PROP_HP, props};
use crate::wishes::Banner;
use crate::{protocol, wishes};

/// The end of a dialogue also puts characters in place: it does not start another.
const PLACED_MS: i64 = 4000;

/// From the end of a loading screen to the game's picture, which is 1 to 2 s late. The player walks 2 to 4 s after it.
pub(super) const LOADED_MS: i64 = 1500;

/// The longest one seen took 5.6 s. Its end may have been missed.
pub(super) const LOADING_MS: i64 = 30_000;

/// Between two screens of the wishes, the game says that the menu closed, then opens it again
/// within 0.1 s.
pub(super) const REOPENED_MS: i64 = 500;

fn is_wanted(command: Option<Command>) -> bool {
    matches!(
        command,
        Some(
            Command::Scene
                | Command::Pings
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
                | Command::Props
                | Command::TalkStart
                | Command::TalkEnd
        )
    )
}

impl World {
    pub fn command(&mut self, at: i64, dir: Direction, id: u16, message: &[u8]) -> bool {
        let p = protocol::current();
        let mut changed = false;
        for (id, message) in p.open(id, message) {
            let command = p.identify(id);
            if command.is_none() && dir == Direction::Sent {
                self.hosts.asked(at, id, message);
            }
            let Some(message) = is_wanted(command).then(|| Message::new(message)).flatten() else {
                continue;
            };
            changed |= match (dir, command) {
                (Direction::Received, Some(Command::Scene)) => {
                    self.enter(at, message.int(p.scene.id));
                    self.join_world(message);
                    false
                }
                (Direction::Received, Some(Command::Pings)) => {
                    self.company = message.messages(p.pings.player).count() > 1;
                    if self.company && !self.shared {
                        self.shared = true;
                        self.look_away();
                    }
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
                (Direction::Received, Some(Command::Challenge)) if !self.shared => {
                    let group = message.int(p.challenge.group);
                    group.is_some_and(|group| self.earn(group))
                }
                (Direction::Received, Some(Command::ChestOpened)) if !self.shared => {
                    self.open(at, message)
                }
                (Direction::Received, Some(Command::Disappear)) => self.take(at, message),
                (Direction::Received, Some(Command::Props)) => {
                    self.beat(message);
                    false
                }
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
        self.hosts.enter(at);
        self.player = None;
        self.floor = None;
        self.stop_watching(at);
        self.avatars.clear();
        self.look_away();
    }

    /// What is around is unknown from now on.
    fn look_away(&mut self) {
        self.around.clear();
        self.monsters.clear();
        self.rocks.clear();
        self.gathers.clear();
        self.enemies.clear();
    }

    /// Whose world it is. Those with the player in the last one stay there when they go home.
    fn join_world(&mut self, scene: Message) {
        let p = &protocol::current().scene;
        let numbers = scene.int(p.player).zip(scene.int(p.host));
        let guest = numbers.is_none_or(|(player, host)| player != host);
        let was_guest = std::mem::replace(&mut self.guest, guest);
        self.company &= !was_guest || guest;
        self.shared = guest || self.company;
    }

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

    fn beat(&mut self, message: Message) {
        let p = &protocol::current().props;
        let dead = props(message, p.prop).any(|(prop, value)| prop == PROP_HP && value <= 0.);
        let enemy = message.int(p.entity).filter(|_| dead);
        self.beaten
            .extend(enemy.and_then(|id| self.enemies.remove(&id)));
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
            return self.guard(id, monster, place);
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
            self.meet(found, gadget.int(p.gadget_state));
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
            gadget: number,
            raw_state: gadget.int(p.gadget_state).unwrap_or_default(),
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

    fn meet(&mut self, mut found: Challenge, state: Option<u64>) {
        let Challenge {
            group,
            config,
            task,
            ..
        } = found;
        // The same one, or its Seelie seen alone.
        let known = |c: &Challenge| {
            let alone = c.task == task && c.from == Some(c.at);
            c.group == group && (c.config == config || alone)
        };
        let before = self.challenges.iter().find(|c| known(c));
        found.from = before.and_then(|c| c.from);
        let told = before.map_or(Progress::ToDo, Challenge::told);
        found.progress = progress(task, state, told);
        self.challenges.retain(|c| !known(c));
        self.challenges.push(found);
        if task == Task::Challenge {
            self.earn(group);
        }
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

    pub(super) fn guard(&mut self, id: u64, monster: Message, at: [f32; 3]) -> bool {
        let p = &protocol::current().entity;
        if let Some(kind) = monster.int(p.monster_id) {
            let enemy = Enemy {
                monster: kind,
                at,
                group: monster.int(p.monster_group).unwrap_or(0),
                config: monster.int(p.monster_config).unwrap_or(0),
            };
            self.enemies.insert(id, enemy);
            self.risen.push(enemy);
        }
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

    pub(super) fn change(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().object_state;
        let chest = message.int(p.entity).and_then(|id| self.around.get(&id));
        let Some((group, config)) = chest.copied() else {
            return false;
        };
        let mut challenges = self.challenges.iter_mut();
        if let Some(known) = challenges.find(|c| (c.group, c.config) == (group, config)) {
            let progress = progress(known.task, message.int(p.state), known.told());
            known.seen = at;
            known.marked = None;
            return std::mem::replace(&mut known.progress, progress) != progress;
        }
        let raw = message.int(p.state);
        if let Some(chest) = self.find(group, config) {
            chest.raw_state = raw.unwrap_or_default();
        }
        self.set(at, group, config, state(raw))
    }

    /// An oculus or a Mora chest that goes away was taken, or is too far.
    pub(super) fn take(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().disappear;
        let taken = message.int(p.reason) == Some(p.taken);
        let mut changed = false;
        for id in message.ints(p.entities) {
            self.enemies.remove(&id);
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

    pub(super) fn open(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().chest_opened;
        match (message.int(p.group), message.int(p.config)) {
            (Some(group), Some(config)) => {
                let finished = self.finish_seelie(group);
                self.set(at, group, config, State::Opened) || finished
            }
            _ => false,
        }
    }

    /// Its chest was opened. With several in the group, nothing says whose chest it was.
    pub(super) fn finish_seelie(&mut self, group: u64) -> bool {
        let all = self.challenges.iter_mut();
        let mut seelies = all.filter(|c| c.group == group && c.task == Task::Seelie);
        let (Some(seelie), None) = (seelies.next(), seelies.next()) else {
            return false;
        };
        let changed = seelie.told() != Progress::Done;
        seelie.progress = Progress::Done;
        seelie.marked = None;
        changed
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

    /// What is left to take, was sent before, should be around, and is not. A chest already sent
    /// is no longer hidden by a puzzle.
    fn miss(&mut self) -> bool {
        let Some(player) = self.settled() else {
            return false;
        };
        let mut changed = false;
        for chest in &mut self.chests {
            let known = (chest.group, chest.config);
            if chest.kind != Kind::Other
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

fn position(message: Message, field: u32) -> Option<[f32; 3]> {
    let place = message.message(field)?;
    let place = [1, 2, 3].map(|axis| place.float(axis).unwrap_or_default());
    place.iter().all(|v| v.is_finite()).then_some(place)
}
