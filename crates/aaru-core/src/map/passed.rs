//! Where the player has been long enough for the game to send everything around: a chest
//! or an oculus that did not come there was probably taken before.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The game sends the smallest objects up to 4 cells of 20 m away, on each axis. One less, for
/// the points of the official map, which are placed by hand.
const CELL: f32 = 20.;
const ORIGIN: f32 = 8.;
const NEAR: i32 = 3;

fn cell(at: [f32; 3]) -> [i32; 2] {
    [at[0], at[2]].map(|v| ((v - ORIGIN) / CELL).floor() as i32)
}

/// In metres: whether the height counts is not known.
const HEIGHT: f32 = 80.;

/// Whether the game would have sent an object there to a player here.
pub(crate) fn sends(player: [f32; 3], object: [f32; 3]) -> bool {
    let (a, b) = (cell(player), cell(object));
    a[0].abs_diff(b[0]) <= NEAR as u32
        && a[1].abs_diff(b[1]) <= NEAR as u32
        && (player[1] - object[1]).abs() <= HEIGHT
}

/// By scene, then by row, the cells where the player has been.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Passed(BTreeMap<u64, BTreeMap<i32, BTreeSet<i32>>>);

impl Passed {
    /// True if they had never been there.
    pub fn add(&mut self, scene: u64, at: [f32; 3]) -> bool {
        let [x, z] = cell(at);
        let rows = self.0.entry(scene).or_default();
        rows.entry(x).or_default().insert(z)
    }

    pub fn by(&self, scene: u64, at: [f32; 3]) -> bool {
        let [x, z] = cell(at);
        let near = |v: i32| v.saturating_sub(NEAR)..=v.saturating_add(NEAR);
        self.0.get(&scene).is_some_and(|rows| {
            let mut rows = rows.range(near(x));
            rows.any(|(_, cells)| cells.range(near(z)).next().is_some())
        })
    }

    pub fn complete(&mut self, saved: Self) {
        for (scene, rows) in saved.0 {
            let known = self.0.entry(scene).or_default();
            for (x, cells) in rows {
                known.entry(x).or_default().extend(cells);
            }
        }
    }

    pub fn count(&self, scene: u64) -> usize {
        let rows = self.0.get(&scene).into_iter().flatten();
        rows.map(|(_, cells)| cells.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_what_the_game_would_have_sent() {
        let mut passed = Passed::default();
        assert!(passed.add(3, [10., 200., -10.]));
        assert!(!passed.add(3, [12., 0., -11.]));
        // From 8 to 28 and -12 to 8, then three cells more on each side, whatever the height.
        assert!(passed.by(3, [87., 0., 67.]) && passed.by(3, [-51., 900., -71.]));
        assert!(!passed.by(3, [89., 0., 0.]) && !passed.by(3, [10., 0., 69.]));
        assert!(!passed.by(5, [10., 0., -10.]));
        assert!(sends([10., 0., -10.], [87., 0., 67.]));
        assert!(!sends([10., 0., -10.], [89., 0., 0.]));
        assert!(!sends([10., 100., -10.], [10., 0., -10.]));
    }

    #[test]
    fn keeps_what_was_saved() {
        let mut saved = Passed::default();
        saved.add(3, [0.; 3]);
        let json = serde_json::to_vec(&saved).unwrap();
        let mut passed = Passed::default();
        passed.add(3, [500., 0., 0.]);
        passed.complete(serde_json::from_slice(&json).unwrap());
        assert!(passed.by(3, [0.; 3]) && passed.by(3, [500., 0., 0.]));
        assert_eq!(passed.count(3), 2);
    }
}
