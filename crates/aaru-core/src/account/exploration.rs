//! World exploration: points earned per area, out of the game's total.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Area {
    /// Key for `Zones::zone`.
    pub id: u64,
    pub total: u64,
}

/// In game order, region by region.
pub static AREAS: LazyLock<Vec<Area>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/exploration.json"))
        .expect("data/exploration.json")
});

/// Highest progress known per area, in thousandths, see `config/exploration_max.toml`.
static MAXIMUMS: LazyLock<HashMap<u64, u64>> = LazyLock::new(|| {
    let table: HashMap<String, u64> =
        toml::from_str(include_str!("../../../../config/exploration_max.toml"))
            .expect("config/exploration_max.toml");
    let areas = table.into_iter();
    areas
        .map(|(id, max)| (id.parse().expect("an area's number"), max))
        .collect()
});

impl Area {
    /// From 0 to 1, rounded down to the thousandth like on the map. The game lets
    /// it exceed the total.
    pub fn ratio(self, points: u64) -> f64 {
        self.true_ratio(points).min(1.0)
    }

    /// The same, above 1 for what the map does not show.
    pub fn true_ratio(self, points: u64) -> f64 {
        (points * 1000 / self.total.max(1)) as f64 / 1000.0
    }

    /// The highest `true_ratio` known. The game does not give it: a player may exceed it.
    pub fn max(self) -> Option<f64> {
        MAXIMUMS.get(&self.id).map(|max| *max as f64 / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_below_one_hundred_until_done() {
        let area = Area { id: 1, total: 273 };
        assert_eq!(area.ratio(277), 1.0);
        assert_eq!(area.ratio(272), 0.996);
        assert_eq!(area.true_ratio(277), 1.014);
        assert!(AREAS.iter().any(|a| a.id == 1 && a.total == 273));
    }

    #[test]
    fn maximums_belong_to_an_area_and_exceed_what_the_map_shows() {
        for (id, max) in MAXIMUMS.iter() {
            assert!(AREAS.iter().any(|a| a.id == *id), "{id}");
            assert!((1001..1300).contains(max), "{id}: {max}");
        }
        let max = |id| Area { id, total: 1 }.max();
        // Starfell Valley, Dragonspine.
        assert_eq!((max(1), max(10)), (Some(1.021), None));
    }

    #[test]
    fn special_areas_reach_their_maximum_with_the_points_seen() {
        for (id, points) in [
            (200, 343),
            (300, 493),
            (600, 3700),
            (800, 2658),
            (900, 5002),
            (910, 1420),
            (920, 562),
            (1000, 3670),
        ] {
            let area = AREAS.iter().find(|a| a.id == id).unwrap();
            assert_eq!(Some(area.true_ratio(points)), area.max(), "{id}");
        }
    }
}
