//! World exploration: points earned per area, out of the game's total.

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
    serde_json::from_str(include_str!("../data/exploration.json")).expect("data/exploration.json")
});

impl Area {
    /// From 0 to 1, rounded down to the thousandth like on the map. The game lets
    /// it exceed the total.
    pub fn ratio(self, points: u64) -> f64 {
        let thousandths = points * 1000 / self.total.max(1);
        thousandths.min(1000) as f64 / 1000.0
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
        assert!(AREAS.iter().any(|a| a.id == 1 && a.total == 273));
    }
}
