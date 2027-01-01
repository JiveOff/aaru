//! The first rotation of a real fight, from a file that Aaru exported. Times are in milliseconds
//! since its first hit.

use std::sync::LazyLock;

use aaru_core::combat::Element;
use serde::Deserialize;

pub const TEAM: [(u64, Element); 4] = [
    (10000149, Element::Cryo),
    (10000147, Element::Electro),
    (10000150, Element::Cryo),
    (10000058, Element::Electro),
];

/// Characters are places in `TEAM`.
#[derive(Deserialize)]
pub struct Recorded {
    /// Who was on the field, and the words of their turn each time that they change: the first
    /// time, they come in.
    pub(super) turns: Vec<(usize, Vec<(i32, String)>)>,
    /// By whom, and the damage.
    pub(super) hits: Vec<(i32, usize, f64)>,
    pub(super) buffs: Vec<Given>,
}

#[derive(Deserialize)]
pub struct Given {
    pub by: usize,
    pub image: (String, String),
    /// Who has it while they are played.
    pub on: Vec<usize>,
    pub from: i32,
    pub until: Option<i32>,
    /// `None`: nobody knows when it ends.
    pub lasts: Option<i32>,
}

static FIGHT: LazyLock<Recorded> = LazyLock::new(|| {
    let fight = include_str!("../../../assets/onboarding/fight.json");
    serde_json::from_str(fight).expect("the fight of the first launch is part of the program")
});

pub fn seconds(ms: i32) -> f32 {
    ms as f32 / 1000.
}

impl Recorded {
    pub fn get() -> &'static Self {
        &FIGHT
    }

    /// Every image that it shows, such as "avatars/10000149".
    pub fn images(&self) -> impl Iterator<Item = String> + '_ {
        let team = TEAM.iter().map(|(avatar, _)| format!("avatars/{avatar}"));
        let buffs = self.buffs.iter().map(|buff| &buff.image);
        team.chain(buffs.map(|(folder, name)| format!("{folder}/{name}")))
    }

    /// What each one has dealt, in order of the team.
    pub(super) fn dealt(&self, now: f32) -> [f64; 4] {
        let mut dealt = [0.; 4];
        for (_, by, damage) in self.hits.iter().filter(|(at, ..)| seconds(*at) <= now) {
            dealt[*by] += damage;
        }
        dealt
    }
}
