//! A challenge of the world, and how far the player is.

use serde::{Deserialize, Serialize};

use crate::protocol;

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
    #[serde(default)]
    pub marked: Option<Progress>,
}

impl Challenge {
    pub fn place(&self) -> [f32; 3] {
        self.from
            .filter(|_| self.progress == Progress::ToDo)
            .unwrap_or(self.at)
    }

    /// Without what the player marked.
    pub(super) fn told(&self) -> Progress {
        self.marked.unwrap_or(self.progress)
    }
}

/// `None` when this object of the game is not one.
pub(super) fn task(gadget: u64) -> Option<Task> {
    let p = protocol::current();
    if p.challenge.starters.contains(&gadget) {
        return Some(Task::Challenge);
    }
    p.seelie.courts.contains(&gadget).then_some(Task::Seelie)
}

/// `before` is what the game last said of it.
pub(super) fn progress(task: Task, value: Option<u64>, before: Progress) -> Progress {
    let p = protocol::current();
    let (running, done) = match task {
        Task::Challenge => (p.challenge.running, p.challenge.done),
        Task::Seelie => (p.seelie.arrived, p.seelie.done),
    };
    match value.unwrap_or_default() {
        state if state == running => Progress::Running,
        state if state == done => Progress::Done,
        // The court of a finished Seelie is placed empty, then filled.
        0 if task == Task::Seelie && before == Progress::Done => Progress::Done,
        0 => Progress::ToDo,
        _ => before,
    }
}
