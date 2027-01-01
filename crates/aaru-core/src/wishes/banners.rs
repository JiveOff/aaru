//! What the event banners had on offer, to tell a 50/50 won from one lost.

use std::sync::LazyLock;

use chrono::{NaiveDateTime, TimeDelta};
use serde::Deserialize;

use crate::wishes::{self, Banner};

/// Banner dates are given for the Asian server.
const TABLE_TIMEZONE: i32 = 8;

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/banners.json")).expect("data/banners.json")
});

#[derive(Deserialize)]
struct Table {
    character: Vec<Period>,
    weapon: Vec<Period>,
    chronicled: Vec<Period>,
}

#[derive(Deserialize)]
struct Period {
    start: NaiveDateTime,
    end: NaiveDateTime,
    /// The same moment on every server, rather than the same hour.
    start_together: bool,
    end_together: bool,
    /// Its 5-stars.
    featured: Vec<u64>,
}

impl Period {
    /// `time` is the server's, `timezone` its hours from UTC.
    fn covers(&self, time: NaiveDateTime, timezone: i32) -> bool {
        let shift = TimeDelta::hours(i64::from(TABLE_TIMEZONE - timezone));
        let local = |time: NaiveDateTime, together| if together { time - shift } else { time };
        local(self.start, self.start_together) <= time && time <= local(self.end, self.end_together)
    }
}

/// Outcome of a 5-star on a banner that features some.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Luck {
    Won,
    /// Won for certain, after enough losses in a row. One that came earlier is `Won`: the
    /// history does not tell it apart.
    Radiance,
    Lost,
    Guaranteed,
}

/// Whether this 5-star was featured. `None` if the banner has none or is not in
/// the table yet. `time` is the server's, `timezone` its hours from UTC.
pub fn featured(banner: Banner, item: u64, time: NaiveDateTime, timezone: i32) -> Option<bool> {
    let periods = match banner {
        Banner::Character => &TABLE.character,
        Banner::Weapon => &TABLE.weapon,
        _ => return None,
    };
    let current = periods.iter().filter(|p| p.covers(time, timezone));
    let mut current = current.peekable();
    current.peek()?;
    Some(current.any(|p| p.featured.contains(&item)))
}

/// Whether the Chronicled Wish, which comes and goes, is there. `at`: Unix milliseconds. The table
/// can be late: the game's own list comes first, see `wishes::offered`.
pub fn has_chronicled(at: i64, timezone: i32) -> bool {
    let time = wishes::server_time(at, timezone);
    time.is_some_and(|time| TABLE.chronicled.iter().any(|p| p.covers(time, timezone)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VENTI: u64 = 10000022;
    const DILUC: u64 = 10000016;

    fn at(time: &str) -> NaiveDateTime {
        time.parse().unwrap()
    }

    #[test]
    fn knows_what_was_featured() {
        let venti = |time, timezone| featured(Banner::Character, VENTI, at(time), timezone);
        assert_eq!(venti("2020-10-01T12:00:00", 1), Some(true));
        assert_eq!(venti("2020-10-25T12:00:00", 1), Some(false));
        assert_eq!(venti("2019-01-01T12:00:00", 1), None);
        // Opened everywhere at once: still the day before in America.
        assert_eq!(venti("2020-09-27T12:00:00", -5), Some(true));
        assert_eq!(venti("2020-09-27T12:00:00", 8), None);
        let noon = at("2020-10-01T12:00:00");
        assert_eq!(featured(Banner::Character, DILUC, noon, 1), Some(false));
        assert_eq!(featured(Banner::Standard, DILUC, noon, 1), None);
    }

    #[test]
    fn knows_when_the_chronicled_wish_is_there() {
        let there = |time| has_chronicled(at(time).and_utc().timestamp_millis(), 8);
        assert!(there("2024-03-20T12:00:00") && !there("2024-04-20T12:00:00"));
    }

    #[test]
    fn periods_are_complete() {
        for period in [&TABLE.character, &TABLE.weapon, &TABLE.chronicled]
            .into_iter()
            .flatten()
        {
            assert!(period.start < period.end);
            assert!(!period.featured.is_empty());
        }
    }
}
