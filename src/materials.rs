//! What the bag holds besides weapons and artifacts, from `data/materials.json`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

pub const RESIN: u64 = 106;
pub const PRIMOGEM: u64 = 201;
pub const MORA: u64 = 202;
pub const GENESIS_CRYSTAL: u64 = 203;
pub const REALM_CURRENCY: u64 = 204;

/// Player properties that hold a currency, and the item each one stands for. Part of
/// the game data, the same in every version.
pub const CURRENCIES: [(u32, u64); 4] = [
    (10015, PRIMOGEM),
    (10016, MORA),
    (10025, GENESIS_CRYSTAL),
    (10042, REALM_CURRENCY),
];

/// In the order shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Exp,
    Gems,
    Bosses,
    WeeklyBosses,
    Specialties,
    Enemies,
    Talents,
    WeaponAscension,
    Ingredients,
    Food,
    /// Ores, wood, fish, seeds...
    Materials,
    Gadgets,
    Precious,
    Quest,
}

impl Kind {
    /// To raise characters and weapons.
    pub const ASCENSION: [Self; 8] = [
        Self::Exp,
        Self::Gems,
        Self::Bosses,
        Self::WeeklyBosses,
        Self::Specialties,
        Self::Enemies,
        Self::Talents,
        Self::WeaponAscension,
    ];
    pub const OTHERS: [Self; 6] = [
        Self::Ingredients,
        Self::Food,
        Self::Materials,
        Self::Gadgets,
        Self::Precious,
        Self::Quest,
    ];
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Material {
    pub kind: Kind,
    pub stars: u64,
}

#[derive(Deserialize)]
struct Table {
    items: HashMap<u64, Material>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/materials.json")).expect("data/materials.json")
});

/// `None` for what the bag does not show, or an item of a newer game version.
pub fn material(id: u64) -> Option<Material> {
    TABLE.items.get(&id).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_materials_by_kind() {
        let kind = |id| material(id).map(|m| m.kind);
        // Hero's Wit, Brilliant Diamond Sliver, Hurricane Seed, Philosophies of Freedom.
        assert_eq!(kind(104003), Some(Kind::Exp));
        assert_eq!(kind(104101), Some(Kind::Gems));
        assert_eq!(kind(113001), Some(Kind::Bosses));
        assert_eq!(kind(104303), Some(Kind::Talents));
        // Dvalin's Plume, Wolfhook, Slime Condensate, Mushroom, Intertwined Fate.
        assert_eq!(kind(113003), Some(Kind::WeeklyBosses));
        assert_eq!(kind(100021), Some(Kind::Specialties));
        assert_eq!(kind(112002), Some(Kind::Enemies));
        assert_eq!(kind(100011), Some(Kind::Ingredients));
        assert_eq!(kind(223), Some(Kind::Precious));
        assert_eq!(kind(1), None);
    }
}
