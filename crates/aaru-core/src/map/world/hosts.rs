//! Whose world the player is in. The chests around come from its owner's account, and the
//! server names nobody: only the game's own questions about the scenes do ("which points of
//! scene 3 has 700000001 unlocked?"). It asks them after a login and after joining someone,
//! 1 to 6 s after the loading screen (measured by Teyvat.me Capture on 31 visits).

use std::collections::{HashMap, HashSet};

use crate::protocol;
use crate::protocol::tree::{Message, Value};

/// Another question can hold the same numbers by chance: a command is only believed once it
/// asked about that many scenes of the same player.
const SCENES: usize = 3;

/// Such a question holds two or three short numbers.
const LONGEST: usize = 24;

/// Without a name since the loading screen, the owner has not changed. In milliseconds.
const SETTLED: i64 = 15_000;

const UIDS: std::ops::Range<u64> = 100_000_000..10_000_000_000;

#[derive(Default)]
pub(super) struct Hosts {
    entered: Option<i64>,
    /// Since the last loading screen.
    named: bool,
    /// From when, and who.
    owners: Vec<(i64, u64)>,
    asked: HashMap<(u16, u64), HashSet<u64>>,
    believed: HashSet<u16>,
}

impl Hosts {
    pub fn enter(&mut self, at: i64) {
        self.entered = Some(at);
        self.named = false;
    }

    /// Something that the game asks its server.
    pub fn asked(&mut self, at: i64, id: u16, message: &[u8]) {
        let Some((owner, scene)) = question(message) else {
            return;
        };
        if !self.believed.contains(&id) {
            let scenes = self.asked.entry((id, owner)).or_default();
            scenes.insert(scene);
            if scenes.len() < SCENES {
                return;
            }
            self.believed.insert(id);
            self.asked.retain(|(known, _), _| *known != id);
        }
        self.named = true;
        if self.owners.last().is_none_or(|(_, last)| *last != owner) {
            // What came since the loading screen was already in that world.
            self.owners.push((self.entered.unwrap_or(at), owner));
        }
    }

    /// Whether what was seen then was in this player's own world, as far as the game said.
    pub fn at_home(&self, uid: u64, then: i64, now: i64) -> bool {
        let just_entered = |entered| then >= entered && now - entered < SETTLED;
        if !self.named && self.entered.is_some_and(just_entered) {
            return false;
        }
        let owner = self.owners.iter().rev().find(|(from, _)| then >= *from);
        owner.is_none_or(|(_, owner)| *owner == uid)
    }
}

/// The owner of a world and one of its scenes. The third number, if any, is a yes or no.
fn question(message: &[u8]) -> Option<(u64, u64)> {
    if message.len() > LONGEST {
        return None;
    }
    let (mut owner, mut scene) = (None, None);
    let worlds = &protocol::current().scene.world;
    for (_, value) in Message::new(message)?.fields() {
        let Value::Varint(value) = value else {
            return None;
        };
        let place = match value {
            0 | 1 => continue,
            uid if UIDS.contains(&uid) => &mut owner,
            id if worlds.contains(&id) => &mut scene,
            _ => return None,
        };
        if place.replace(value).is_some() {
            return None;
        }
    }
    owner.zip(scene)
}
