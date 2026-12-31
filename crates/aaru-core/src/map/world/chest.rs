//! A chest: where it is, and what keeps it shut.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::Monster;
use crate::map::Kind;
use crate::protocol;

/// How far from its chest a guard can stand. The farthest one seen was at 17 m; other
/// monsters of the group were more than 100 m away.
const GUARD: f32 = 40.;

/// The chests that the game's data gives an icon to when they appear or unlock, by group
/// (`tools/build_earned.py`). One of them is never free from the start: none of the 669 free ones
/// of the old scene scripts but 5, and none of the 73 seen ready in game (2026-12-31, Mondstadt
/// only). The opposite does not hold: one locked chest in ten is not there, nor those under
/// brambles, rocks or ice.
static EARNED: LazyLock<HashMap<u64, Vec<u64>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../../data/earned.json")).expect("data/earned.json")
});

/// How the numbers of birds, squirrels and so on begin.
pub(super) const WILDLIFE: u64 = 28;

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

/// Its number in the group, and what it is.
pub(super) type Guard = (u64, u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chest {
    /// With `config`, always the same chest, for every player.
    pub group: u64,
    pub config: u64,
    pub scene: u64,
    pub kind: Kind,
    /// The number of its model, and its state as the game writes it. 0 up to 0.1.5.
    #[serde(default)]
    pub gadget: u64,
    #[serde(default)]
    pub raw_state: u64,
    /// The game's coordinates; the second one is the height.
    pub at: [f32; 3],
    pub state: State,
    /// In Unix milliseconds, the last time the game sent it.
    pub seen: i64,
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
    Rocks,
    Brambles,
    Ice,
}

impl Cover {
    pub(super) fn of(state: Option<u64>) -> Option<Self> {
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
    /// Given by a camp, a puzzle, a challenge or a Seelie, for sure. `false` says nothing.
    pub fn is_earned(&self) -> bool {
        let configs = EARNED.get(&self.group);
        configs.is_some_and(|configs| configs.contains(&self.config))
    }

    /// Aaru saw what keeps it shut, or kept it.
    pub fn is_explained(&self) -> bool {
        self.challenge || self.cover.is_some() || !self.guards.is_empty()
    }

    pub fn shown(&self) -> State {
        match self.state {
            State::Opened => State::Opened,
            _ if self.missing => State::LikelyOpened,
            state => state,
        }
    }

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
    pub(super) fn guarded_by(&mut self, monster: &Monster) -> bool {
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

pub(super) fn state(value: Option<u64>) -> State {
    match value.unwrap_or_default() {
        0 => State::Ready,
        opened if opened == protocol::current().object_state.opened => State::Opened,
        _ => State::Locked,
    }
}
