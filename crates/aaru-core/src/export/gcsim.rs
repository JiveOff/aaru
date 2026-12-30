//! A fight rewritten for gcsim: team, gear and the rotation played.
//! Also on one line, the way rotations are written on KeqingMains.

mod config;
mod notation;
mod rotation;
#[cfg(test)]
mod tests;

pub use self::config::{Problem, config};
pub use self::notation::{Stay, Turn, notation, stays, stays_so_far, turns, word};
pub use self::rotation::{Action, rotation, rotation_so_far, rotation_start};
