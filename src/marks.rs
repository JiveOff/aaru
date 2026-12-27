//! What the player did to past fights: pinned or deleted. Kept apart from
//! `history.jsonl`, which only ever grows: a deleted fight can be brought back.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Days during which a deleted fight can be brought back.
pub const RESTORABLE_DAYS: u32 = 30;
pub const DAY_MS: i64 = 24 * 3_600_000;

/// Fights are known by the time of their first hit, in Unix milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marks {
    /// Their details are never deleted because of their age.
    pub pinned: BTreeSet<i64>,
    /// And when each was deleted.
    pub deleted: BTreeMap<i64, i64>,
}

impl Marks {
    /// A missing file means that nothing was marked. An unreadable one is an error:
    /// the pinned fights are then unknown, which must not get them deleted.
    pub fn load(path: &Path) -> Result<Self> {
        let json = match fs::read(path) {
            Ok(json) => json,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| path.display().to_string()),
        };
        serde_json::from_slice(&json).with_context(|| path.display().to_string())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Renamed once complete: a power cut must not lose the pinned fights.
        let partial = path.with_extension("tmp");
        let mut file = File::create(&partial)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.sync_all()?;
        fs::rename(&partial, path)?;
        Ok(())
    }

    /// Adds what was marked before the account was known.
    pub fn merge(&mut self, other: Self) {
        self.pinned.extend(other.pinned);
        self.deleted.extend(other.deleted);
    }

    pub fn is_deleted(&self, at: i64) -> bool {
        self.deleted.contains_key(&at)
    }

    /// Deleted, but recently enough to be brought back.
    pub fn is_restorable(&self, at: i64, now: i64) -> bool {
        self.deleted
            .get(&at)
            .is_some_and(|when| now - when < i64::from(RESTORABLE_DAYS) * DAY_MS)
    }

    /// Whether the details of a fight can be erased from the disk. `days`: how long
    /// they are kept; 0: forever.
    pub fn is_outdated(&self, at: i64, days: u32, now: i64) -> bool {
        if self.is_deleted(at) {
            return !self.is_restorable(at, now);
        }
        days > 0 && !self.pinned.contains(&at) && at < now - i64::from(days) * DAY_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_fights_stay_and_deleted_ones_can_come_back() {
        let now = 100 * DAY_MS;
        let day = |n: i64| n * DAY_MS;
        let marks = Marks {
            pinned: [day(1), day(3)].into(),
            deleted: [(day(3), day(50)), (day(99), day(99)), (day(5), day(90))].into(),
        };
        // Pinned; only old; recent.
        assert!(!marks.is_outdated(day(1), 30, now));
        assert!(marks.is_outdated(day(2), 30, now));
        assert!(!marks.is_outdated(day(2), 0, now));
        assert!(!marks.is_outdated(day(98), 30, now));
        // Deleted long ago, even if pinned and kept forever.
        assert!(marks.is_outdated(day(3), 0, now) && !marks.is_restorable(day(3), now));
        // Deleted recently, whatever its age.
        for at in [day(99), day(5)] {
            assert!(!marks.is_outdated(at, 30, now) && marks.is_restorable(at, now));
        }
    }

    #[test]
    fn a_damaged_file_is_not_an_empty_one() {
        let folder = std::env::temp_dir().join(format!("marks-{}", std::process::id()));
        let path = folder.join("marks.json");
        assert_eq!(Marks::load(&path).unwrap(), Marks::default());
        let marks = Marks {
            pinned: [5].into(),
            deleted: [(6, 7)].into(),
        };
        marks.save(&path).unwrap();
        assert_eq!(Marks::load(&path).unwrap(), marks);
        fs::write(&path, "{\"pinned\":[5").unwrap();
        assert!(Marks::load(&path).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
