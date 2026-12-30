//! A chest: where it is, and what keeps it shut.

use serde::{Deserialize, Serialize};

use super::Monster;
use crate::map::Kind;
use crate::protocol;

/// How far from its chest a guard can stand. The farthest one seen was at 17 m; other
/// monsters of the group were more than 100 m away.
const GUARD: f32 = 40.;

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
