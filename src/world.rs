//! What the game sends about the world around the player: chests, and where they are.
//!
//! The server announces the chests near the player, about 100 to 150 m around, unless
//! they were opened before.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::decoder::Direction;
use crate::map::Kind;
use crate::protocol::{self, Command};
use crate::tree::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Guarded, frozen, under brambles…
    Locked,
    Ready,
    Opened,
}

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
    pub player: Option<Player>,
    scene: Option<u64>,
    /// In someone else's world, whose chests are not the player's.
    guest: bool,
    /// Chests around: their number of the moment, and which ones they are.
    around: HashMap<u64, (u64, u64)>,
    avatars: HashSet<u64>,
}

impl World {
    /// The game was closed: only the chests stay.
    pub fn leave(&mut self) {
        *self = Self {
            chests: std::mem::take(&mut self.chests),
            ..Self::default()
        };
    }

    /// Adds the chests saved before. The ones already here are more recent.
    pub fn complete(&mut self, saved: Vec<Chest>) {
        for chest in saved {
            match self.find(chest.group, chest.config) {
                Some(known) => known.opened = known.opened.or(chest.opened),
                None => self.chests.push(chest),
            }
        }
    }

    /// True if a chest changed.
    pub fn command(&mut self, at: i64, dir: Direction, id: u16, message: &[u8]) -> bool {
        let p = protocol::current();
        let mut changed = false;
        for (id, message) in p.open(id, message) {
            let command = p.identify(id);
            let wanted = matches!(
                command,
                Some(
                    Command::Scene
                        | Command::Appear
                        | Command::Combat
                        | Command::ObjectState
                        | Command::ChestOpened
                )
            );
            let Some(message) = wanted.then(|| Message::new(message)).flatten() else {
                continue;
            };
            changed |= match (dir, command) {
                (Direction::Received, Some(Command::Scene)) => {
                    self.enter(message.int(p.scene.id));
                    self.guest = message.int(p.scene.place).is_some_and(|place| place > 1);
                    false
                }
                (Direction::Received, Some(Command::Appear)) => {
                    let entities = message.messages(p.appear.entity);
                    let changes = entities.filter(|entity| self.appear(at, *entity));
                    changes.count() > 0
                }
                (Direction::Received, Some(Command::ObjectState)) => self.change(at, message),
                (Direction::Received, Some(Command::ChestOpened)) => self.open(at, message),
                // What the player's own game says, never someone else's.
                (Direction::Sent, Some(Command::Combat)) => {
                    self.follow(message);
                    false
                }
                _ => false,
            };
        }
        changed
    }

    fn enter(&mut self, scene: Option<u64>) {
        self.scene = scene;
        self.player = None;
        self.around.clear();
        self.avatars.clear();
    }

    /// The scene, outside domains, events and the worlds of others.
    fn world(&self) -> Option<u64> {
        let world = &protocol::current().scene.world;
        self.scene
            .filter(|scene| world.contains(scene) && !self.guest)
    }

    fn find(&mut self, group: u64, config: u64) -> Option<&mut Chest> {
        let mut chests = self.chests.iter_mut();
        chests.find(|c| (c.group, c.config) == (group, config))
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
        let (Some(scene), Some(gadget), Some(place)) =
            (self.world(), entity.message(p.gadget), place)
        else {
            return false;
        };
        let kind = gadget.int(p.gadget_kind).and_then(Kind::of_gadget);
        let (Some(kind), Some(group), Some(config)) = (
            kind,
            gadget.int(p.gadget_group),
            gadget.int(p.gadget_config),
        ) else {
            return false;
        };
        self.around.insert(id, (group, config));
        let state = state(gadget.int(p.gadget_state));
        let chest = Chest {
            group,
            config,
            scene,
            kind,
            at: place,
            state,
            seen: at,
            opened: None,
        };
        match self.find(group, config) {
            Some(known) => {
                let opened = known.opened;
                *known = Chest { opened, ..chest };
            }
            None => self.chests.push(chest),
        }
        true
    }

    fn change(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().object_state;
        let chest = message.int(p.entity).and_then(|id| self.around.get(&id));
        let Some((group, config)) = chest.copied() else {
            return false;
        };
        let state = state(message.int(p.state));
        self.set(at, group, config, state)
    }

    fn open(&mut self, at: i64, message: Message) -> bool {
        let p = &protocol::current().chest_opened;
        match (message.int(p.group), message.int(p.config)) {
            (Some(group), Some(config)) => self.set(at, group, config, State::Opened),
            _ => false,
        }
    }

    fn set(&mut self, at: i64, group: u64, config: u64, state: State) -> bool {
        let Some(chest) = self.find(group, config).filter(|c| c.state != state) else {
            return false;
        };
        chest.state = state;
        chest.seen = at;
        if state == State::Opened {
            chest.opened = Some(at);
        }
        true
    }

    fn follow(&mut self, message: Message) {
        let p = protocol::current();
        let Some(scene) = self.scene else {
            return;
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
            self.player = Some(Player { scene, at, facing });
        }
    }
}

/// A coordinate at zero is left out.
fn position(message: Message, field: u32) -> Option<[f32; 3]> {
    let place = message.message(field)?;
    let place = [1, 2, 3].map(|axis| place.float(axis).unwrap_or_default());
    place.iter().all(|v| v.is_finite()).then_some(place)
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
    fn keeps_what_was_saved() {
        let mut world = in_teyvat();
        received(&mut world, 1, 23648, &chest(77, 0));
        let saved = Chest {
            config: 2,
            opened: Some(9),
            state: State::Opened,
            ..world.chests[0].clone()
        };
        world.complete(vec![saved]);
        assert_eq!(world.chests.len(), 2);
        world.leave();
        assert_eq!(world.chests.len(), 2);
    }
}
