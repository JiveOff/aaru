//! Elemental reactions, as the game reports them each time one is triggered.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::combat::{Element, origins};

/// Numbers above this one are newer than the public lists.
const LAST_LISTED: u64 = 37;

/// Written in saved fights: no variant may be renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Reaction {
    Overloaded,
    Vaporize,
    Burning,
    Bloom,
    Melt,
    Frozen,
    ElectroCharged,
    Superconduct,
    Swirl,
    Crystallize,
    Shatter,
    Quicken,
    Aggravate,
    Spread,
    Burgeon,
    Hyperbloom,
    LunarCharged,
    LunarBloom,
    LunarCrystallize,
    StellarConduct,
    StellarSwirl,
    Unknown(u64),
}

impl Reaction {
    pub(crate) const NAMED: [Self; 21] = [
        Self::Overloaded,
        Self::Vaporize,
        Self::Burning,
        Self::Bloom,
        Self::Melt,
        Self::Frozen,
        Self::ElectroCharged,
        Self::Superconduct,
        Self::Swirl,
        Self::Crystallize,
        Self::Shatter,
        Self::Quicken,
        Self::Aggravate,
        Self::Spread,
        Self::Burgeon,
        Self::Hyperbloom,
        Self::LunarCharged,
        Self::LunarBloom,
        Self::LunarCrystallize,
        Self::StellarConduct,
        Self::StellarSwirl,
    ];

    pub fn from_key(key: &str) -> Option<Self> {
        Self::NAMED.into_iter().find(|r| r.key() == Some(key))
    }

    /// `None` when an element is only applied, which the game reports the same way.
    ///
    /// Up to 37, the numbers are the game's own, from public lists. 40, 41 and 43 were
    /// checked against the game's counter. The other new ones have never been seen: they
    /// are told by their two elements, numbered as in `Element`.
    pub fn new(id: u64, elements: (u64, u64)) -> Option<Self> {
        Some(match id {
            1 => Self::Overloaded,
            2 => Self::Vaporize,
            3 => Self::Burning,
            6 => Self::Bloom,
            7 => Self::Melt,
            8 => Self::Frozen,
            12 => Self::ElectroCharged,
            16 => Self::Superconduct,
            // 21 to 24 come just before, for the same one: not counted.
            17..=20 => Self::Swirl,
            27..=30 => Self::Crystallize,
            31 => Self::Shatter,
            33 => Self::Quicken,
            34 => Self::Aggravate,
            35 => Self::Spread,
            36 => Self::Burgeon,
            37 => Self::Hyperbloom,
            40 => Self::LunarCharged,
            41 => Self::LunarBloom,
            43 => Self::StellarConduct,
            0..=LAST_LISTED => return None,
            _ => match (elements.0.min(elements.1), elements.0.max(elements.1)) {
                (0, _) => return None,
                (2, 4) => Self::LunarCharged,
                (2, 3) => Self::LunarBloom,
                (2, 8) => Self::LunarCrystallize,
                (_, 7) | (7, _) => Self::StellarSwirl,
                _ => Self::Unknown(id),
            },
        })
    }

    /// The reactions that raise the damage of the hit that triggers them.
    pub fn boosting(id: u64) -> Option<Self> {
        Self::new(id, (0, 0)).filter(|reaction| reaction.raises())
    }

    pub(crate) fn raises(self) -> bool {
        matches!(
            self,
            Self::Vaporize | Self::Melt | Self::Aggravate | Self::Spread
        )
    }

    /// Whether this number only says that an element was applied.
    pub fn is_application(id: u64) -> bool {
        matches!(id, 4 | 5 | 11 | 13 | 14 | 15 | 26)
    }

    /// The reaction that keeps hurting an enemy with this element, one tick after
    /// another.
    pub fn ticking(element: Element) -> Option<Self> {
        match element {
            Element::Electro => Some(Self::ElectroCharged),
            Element::Pyro => Some(Self::Burning),
            _ => None,
        }
    }

    /// The reaction that this effect of the world is the damage of.
    pub(crate) fn of_effect(hash: u64) -> Option<Self> {
        static EFFECTS: LazyLock<HashMap<u64, Reaction>> = LazyLock::new(|| {
            let named = [
                ("StarSwirl_Ice", Reaction::StellarSwirl),
                ("OverGrow_Mushroom_Seed", Reaction::Bloom),
                // Nilou's cores, and those of Lunar-Bloom.
                ("OverGrow_Alter_Mushroom_Seed", Reaction::Bloom),
                ("OverGrow_Mushroom_Fire", Reaction::Burgeon),
                ("OverGrow_Mushroom_Electric", Reaction::Hyperbloom),
                ("Electric_Trigger", Reaction::LunarCharged),
                ("MoonCrystallize_Water_Totem", Reaction::LunarCrystallize),
                ("MoonCrystallize_Water_Bullet", Reaction::LunarCrystallize),
                (
                    "MoonCrystallize_Water_Bullet_MoonMode",
                    Reaction::LunarCrystallize,
                ),
            ];
            let hashed = |name| origins::hash(&format!("ElementAbility_{name}"));
            named
                .map(|(name, reaction)| (hashed(name), reaction))
                .into()
        });
        EFFECTS.get(&hash).copied()
    }

    /// "electro_charged", as in the fight format. `None` if it has no known name.
    pub fn key(self) -> Option<&'static str> {
        Some(match self {
            Self::Overloaded => "overloaded",
            Self::Vaporize => "vaporize",
            Self::Burning => "burning",
            Self::Bloom => "bloom",
            Self::Melt => "melt",
            Self::Frozen => "frozen",
            Self::ElectroCharged => "electro_charged",
            Self::Superconduct => "superconduct",
            Self::Swirl => "swirl",
            Self::Crystallize => "crystallize",
            Self::Shatter => "shatter",
            Self::Quicken => "quicken",
            Self::Aggravate => "aggravate",
            Self::Spread => "spread",
            Self::Burgeon => "burgeon",
            Self::Hyperbloom => "hyperbloom",
            Self::LunarCharged => "lunar_charged",
            Self::LunarBloom => "lunar_bloom",
            Self::LunarCrystallize => "lunar_crystallize",
            Self::StellarConduct => "stellar_conduct",
            Self::StellarSwirl => "stellar_swirl",
            Self::Unknown(_) => return None,
        })
    }

    /// Whether its damage is of this element, and comes once, as soon as it is triggered.
    pub(crate) fn deals_at_once(self, element: Element) -> bool {
        match self {
            Self::Overloaded => element == Element::Pyro,
            Self::Superconduct => element == Element::Cryo,
            Self::StellarSwirl => element == Element::Anemo,
            Self::Shatter => element == Element::Physical,
            Self::Burgeon => element == Element::Dendro,
            Self::Swirl => matches!(
                element,
                Element::Pyro | Element::Hydro | Element::Electro | Element::Cryo
            ),
            _ => false,
        }
    }

    /// The reaction that an attack of a character counts as. Only those that always do: many
    /// abilities give the same name to hits that do and to hits that do not.
    pub(crate) fn of_attack(ability: u64, gadget: Option<u64>, element: Element) -> Option<Self> {
        /// Nefer's shadows, under the name of her own charged attack.
        const SHADOWS: u64 = 41_122_004;
        /// Columbina's moon, and the shots it fires.
        const MOON: [u64; 2] = [41_125_002, 41_125_003];
        static NAMES: LazyLock<[u64; 9]> = LazyLock::new(|| {
            [
                "Avatar_Nefer_ExtraAttack",
                "Avatar_Columbina_ElementalArt",
                "Columbina_ElementalArt_AvatarGadget",
                "Avatar_Nefer_ExtraAttack_MoonLight_Gadget",
                "Avatar_Nefer_Constellation_6_Gadget",
                "Columbina_MoonExtraAttack",
                "Avatar_Flins_ElementalArt_Q",
                "Avatar_Flins_Talent_MoonShockAttack",
                "Avatar_Zibai_ElementalArt",
            ]
            .map(origins::hash)
        });
        match NAMES.iter().position(|name| *name == ability)? {
            0 => (gadget == Some(SHADOWS)).then_some(Self::LunarBloom),
            1 | 2 if gadget.is_some_and(|g| MOON.contains(&g)) => match element {
                Element::Electro => Some(Self::LunarCharged),
                Element::Geo => Some(Self::LunarCrystallize),
                Element::Dendro => Some(Self::LunarBloom),
                _ => None,
            },
            3..=5 => Some(Self::LunarBloom),
            6 | 7 => Some(Self::LunarCharged),
            8 => Some(Self::LunarCrystallize),
            _ => None,
        }
    }

    /// Triggered on a Dendro core, not on an enemy.
    pub fn on_core(self) -> bool {
        matches!(self, Self::Burgeon | Self::Hyperbloom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers and elements seen in real sessions.
    #[test]
    fn tells_reactions_from_applied_elements() {
        let conduct = Some(Reaction::StellarConduct);
        assert_eq!(Reaction::new(43, (4, 5)), conduct);
        assert_eq!(Reaction::new(43, (5, 4)), conduct);
        assert_eq!(Reaction::new(40, (4, 2)), Some(Reaction::LunarCharged));
        assert_eq!(Reaction::new(41, (3, 2)), Some(Reaction::LunarBloom));
        assert_eq!(Reaction::new(8, (2, 5)), Some(Reaction::Frozen));
        assert_eq!(Reaction::new(31, (0, 4)), Some(Reaction::Shatter));
        for applied in [4, 5, 11, 13, 14, 15, 26] {
            assert_eq!(Reaction::new(applied, (0, 4)), None);
            assert!(Reaction::is_application(applied));
        }
    }

    #[test]
    fn counts_a_swirl_once() {
        let numbers = (17..=24).filter(|id| Reaction::new(*id, (2, 7)).is_some());
        assert_eq!(numbers.collect::<Vec<_>>(), [17, 18, 19, 20]);
        assert!((21..=24).all(|id| !Reaction::is_application(id)));
    }

    #[test]
    fn a_new_number_is_told_by_its_elements() {
        assert_eq!(Reaction::new(90, (4, 2)), Some(Reaction::LunarCharged));
        assert_eq!(Reaction::new(90, (1, 7)), Some(Reaction::StellarSwirl));
        assert_eq!(Reaction::new(90, (1, 5)), Some(Reaction::Unknown(90)));
        assert_eq!(Reaction::new(90, (0, 5)), None);
    }
}
