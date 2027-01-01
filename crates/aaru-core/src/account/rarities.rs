//! Artifacts left out by their rarity, on their page and in the exports.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::account::gear;
use crate::account::roster::Owned;

/// The rarities, in stars, that the player does not want to see nor export. An artifact that a
/// character wears always stays: their build would be wrong without it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HiddenRarities(BTreeSet<u64>);

impl Default for HiddenRarities {
    fn default() -> Self {
        Self([1, 2, 3].into())
    }
}

impl HiddenRarities {
    pub fn none() -> Self {
        Self(BTreeSet::new())
    }

    pub fn has(&self, stars: u64) -> bool {
        self.0.contains(&stars)
    }

    pub fn turn(&mut self, stars: u64) {
        if !self.0.remove(&stars) {
            self.0.insert(stars);
        }
    }

    pub fn hides(&self, owned: &Owned) -> bool {
        let kind = gear::artifact(owned.artifact.id);
        owned.owner.is_none() && kind.is_some_and(|kind| self.has(kind.stars))
    }

    pub fn iter(&self) -> impl Iterator<Item = u64> {
        self.0.iter().copied()
    }
}
