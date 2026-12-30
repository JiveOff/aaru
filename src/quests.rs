//! Which World Quests the points of the official map stand for.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(untagged)]
enum Quest {
    One(u64),
    /// The game only gives one of them.
    Either(Vec<u64>),
}

impl Quest {
    fn is_among(&self, finished: &BTreeSet<u64>) -> bool {
        match self {
            Self::One(id) => finished.contains(id),
            Self::Either(ids) => ids.iter().any(|id| finished.contains(id)),
        }
    }
}

/// By number of the point on the site.
static POINTS: LazyLock<HashMap<u64, Vec<Quest>>> = LazyLock::new(|| {
    let points: HashMap<String, Vec<Quest>> =
        toml::from_str(include_str!("../config/quest_points.toml"))
            .expect("config/quest_points.toml");
    let number = |id: String| id.parse().expect("the number of a point");
    points
        .into_iter()
        .map(|(id, quests)| (number(id), quests))
        .collect()
});

/// Whether nothing is left to do at this point: all its quests are among the finished ones.
/// False for a point whose quests are not known.
pub fn is_done(point: u64, finished: &BTreeSet<u64>) -> bool {
    let quests = POINTS.get(&point).filter(|quests| !quests.is_empty());
    quests.is_some_and(|quests| quests.iter().all(|quest| quest.is_among(finished)))
}

#[cfg(test)]
mod tests {
    use super::is_done;

    #[test]
    fn a_point_is_done_with_all_its_quests() {
        // The Festering Fang and In the Mountains.
        let finished = |ids: &[u64]| is_done(7113, &ids.iter().copied().collect());
        assert!(!finished(&[]));
        assert!(!finished(&[70102]));
        assert!(finished(&[70102, 70141]));
        assert!(!is_done(1, &[70102].into()));
        // Not to be Missed, or Time Waits For No Man.
        assert!(is_done(1700, &[20602].into()) && is_done(1700, &[20603].into()));
    }
}
