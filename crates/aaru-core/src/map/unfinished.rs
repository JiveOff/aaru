//! The routes left before their end, to take them up again later, even after a restart.
//!
//! What is over is kept by stop, and not by step: the same route can be cut in other steps
//! once the player unlocks a teleport point.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::map::guide::Source;
use crate::map::notebook::Listed;

/// The oldest ones are forgotten beyond this.
const MOST: usize = 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stops {
    pub done: BTreeSet<u64>,
    /// Nothing was there.
    pub absent: BTreeSet<u64>,
    /// How many were gathered or beaten at the stops with several.
    pub taken: BTreeMap<u64, usize>,
    /// Where the player was going.
    pub next: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    pub source: Source,
    pub scene: u64,
    pub name: String,
    /// For `images`.
    pub image: Option<String>,
    /// See `Guide::complete`.
    pub complete: Option<bool>,
    /// What the lists show of a player's route.
    pub listed: Option<Listed>,
    /// How many things are over, and in all.
    pub progress: (usize, usize),
    pub stops: Stops,
}

/// The last one followed comes last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf(Vec<Unfinished>);

impl Shelf {
    pub fn of(&self, source: &Source, scene: u64) -> Option<&Unfinished> {
        let mut all = self.0.iter();
        all.find(|route| route.source == *source && route.scene == scene)
    }

    /// From the last one followed to the oldest.
    pub fn latest(&self) -> impl Iterator<Item = &Unfinished> {
        self.0.iter().rev()
    }

    pub fn keep(&mut self, route: Unfinished) {
        self.forget(&route.source, route.scene);
        self.0.push(route);
        let old = self.0.len().saturating_sub(MOST);
        self.0.drain(..old);
    }

    /// True if there was one.
    pub fn forget(&mut self, source: &Source, scene: u64) -> bool {
        let before = self.0.len();
        self.0
            .retain(|route| route.source != *source || route.scene != scene);
        self.0.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(label: u64) -> Unfinished {
        Unfinished {
            source: Source::Label(label),
            scene: 3,
            name: "Qingxin".into(),
            image: None,
            complete: None,
            listed: None,
            progress: (1, 5),
            stops: Stops {
                taken: BTreeMap::from([(4, 2)]),
                ..Stops::default()
            },
        }
    }

    #[test]
    fn keeps_one_of_each_route_the_last_one_first() {
        let mut shelf = Shelf::default();
        for label in [1, 2, 1] {
            shelf.keep(route(label));
        }
        let order: Vec<_> = shelf.latest().map(|r| r.source.clone()).collect();
        assert_eq!(order, [Source::Label(1), Source::Label(2)]);
        let mut player = route(0);
        player.source = Source::Notebook("68b5".into());
        shelf.keep(player);
        let json = serde_json::to_string(&shelf).unwrap();
        assert_eq!(serde_json::from_str::<Shelf>(&json).unwrap(), shelf);
        assert!(shelf.of(&Source::Label(1), 5).is_none());
        assert!(shelf.forget(&Source::Label(1), 3) && !shelf.forget(&Source::Label(1), 3));
        for label in 0..100 {
            shelf.keep(route(label));
        }
        assert_eq!(shelf.latest().count(), MOST);
        assert_eq!(shelf.latest().next().unwrap().source, Source::Label(99));
    }
}
