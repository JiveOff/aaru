//! The points of the official map that the player marked as found, one by one in Aaru.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::map::Map;

/// By number of the map on the site, the number of each point.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found(BTreeMap<u32, BTreeSet<u64>>);

impl Found {
    pub fn has(&self, map: &Map, point: u64) -> bool {
        self.0.get(&map.id).is_some_and(|p| p.contains(&point))
    }

    pub fn mark(&mut self, map: &Map, point: u64, found: bool) {
        let points = self.0.entry(map.id).or_default();
        if found {
            points.insert(point);
        } else {
            points.remove(&point);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MAPS;

    #[test]
    fn a_point_is_found_on_its_map_until_taken_back() {
        let mut found = Found::default();
        found.mark(&MAPS[0], 5, true);
        assert!(found.has(&MAPS[0], 5) && !found.has(&MAPS[1], 5));
        let json = serde_json::to_vec(&found).unwrap();
        assert_eq!(serde_json::from_slice::<Found>(&json).unwrap(), found);
        found.mark(&MAPS[0], 5, false);
        assert!(!found.has(&MAPS[0], 5));
    }
}
