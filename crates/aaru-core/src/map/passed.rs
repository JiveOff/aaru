//! Where the player has been long enough for the game to send everything around: a chest
//! or an oculus that did not come there was probably taken before.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The game sends the smallest objects up to 4 cells of 20 m away, on each axis. One less, for
/// the points of the official map, which are placed by hand.
const CELL: f32 = 20.;
const ORIGIN: f32 = 8.;
const NEAR: i32 = 3;

pub(crate) type Cell = [i32; 2];

pub(crate) fn cell(at: [f32; 3]) -> Cell {
    [at[0], at[2]].map(|v| ((v - ORIGIN) / CELL).floor() as i32)
}

pub(crate) fn near(a: Cell, b: Cell) -> bool {
    let axes = a.iter().zip(b);
    axes.into_iter().all(|(a, b)| a.abs_diff(b) <= NEAR as u32)
}

/// In metres: whether the height counts is not known.
const HEIGHT: f32 = 80.;

/// Whether the game would have sent an object there to a player here.
pub(crate) fn sends(player: [f32; 3], object: [f32; 3]) -> bool {
    near(cell(player), cell(object)) && (player[1] - object[1]).abs() <= HEIGHT
}

/// By `place`, then by row, the cells where the player has been. Those saved by 0.1.5 at the surface
/// may be of a floor below.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Passed(BTreeMap<u64, BTreeMap<i32, BTreeSet<i32>>>);

/// Above the number of any scene of the open world.
const FLOOR: u64 = 1000;

/// A floor of the official map, 0 at the surface. One number: 0.1.5 can still read the file.
fn place(scene: u64, floor: u64) -> u64 {
    floor * FLOOR + scene
}

impl Passed {
    /// True if they had never been there.
    pub fn add(&mut self, scene: u64, floor: u64, at: [f32; 3]) -> bool {
        let [x, z] = cell(at);
        let rows = self.0.entry(place(scene, floor)).or_default();
        rows.entry(x).or_default().insert(z)
    }

    pub fn by(&self, scene: u64, floor: u64, at: [f32; 3]) -> bool {
        let [x, z] = cell(at);
        let near = |v: i32| v.saturating_sub(NEAR)..=v.saturating_add(NEAR);
        self.0.get(&place(scene, floor)).is_some_and(|rows| {
            let mut rows = rows.range(near(x));
            rows.any(|(_, cells)| cells.range(near(z)).next().is_some())
        })
    }

    pub fn complete(&mut self, saved: Self) {
        for (place, rows) in saved.0 {
            let known = self.0.entry(place).or_default();
            for (x, cells) in rows {
                known.entry(x).or_default().extend(cells);
            }
        }
    }

    /// On every floor.
    pub fn count(&self, scene: u64) -> usize {
        let places = self.0.iter().filter(|(place, _)| *place % FLOOR == scene);
        let rows = places.flat_map(|(_, rows)| rows);
        rows.map(|(_, cells)| cells.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_what_the_game_would_have_sent() {
        let mut passed = Passed::default();
        assert!(passed.add(3, 0, [10., 200., -10.]));
        assert!(!passed.add(3, 0, [12., 0., -11.]));
        // From 8 to 28 and -12 to 8, then three cells more on each side, whatever the height.
        assert!(passed.by(3, 0, [87., 0., 67.]) && passed.by(3, 0, [-51., 900., -71.]));
        assert!(!passed.by(3, 0, [89., 0., 0.]) && !passed.by(3, 0, [10., 0., 69.]));
        assert!(!passed.by(5, 0, [10., 0., -10.]));
        assert!(sends([10., 0., -10.], [87., 0., 67.]));
        assert!(!sends([10., 0., -10.], [89., 0., 0.]));
        assert!(!sends([10., 100., -10.], [10., 0., -10.]));
    }

    #[test]
    fn tells_a_floor_from_another() {
        let mut passed = Passed::default();
        assert!(passed.add(101, 221, [0.; 3]));
        assert!(passed.by(101, 221, [0.; 3]));
        assert!(!passed.by(101, 0, [0.; 3]) && !passed.by(101, 222, [0.; 3]));
        assert!(passed.add(101, 0, [0.; 3]));
        assert_eq!((passed.count(101), passed.count(3)), (2, 0));
    }

    #[test]
    fn keeps_what_was_saved() {
        let mut saved = Passed::default();
        saved.add(3, 0, [0.; 3]);
        let json = serde_json::to_vec(&saved).unwrap();
        let mut passed = Passed::default();
        passed.add(3, 0, [500., 0., 0.]);
        passed.complete(serde_json::from_slice(&json).unwrap());
        assert!(passed.by(3, 0, [0.; 3]) && passed.by(3, 0, [500., 0., 0.]));
        assert_eq!(passed.count(3), 2);
    }
}
