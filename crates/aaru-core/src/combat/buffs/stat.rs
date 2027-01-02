//! What a bonus changes, and for which hits.

use serde::{Deserialize, Serialize};

use super::table::TABLE;
use crate::combat::reactions::Reaction;
use crate::combat::{Element, Hit, origins};

pub(super) const ELEMENTS: [Element; 8] = [
    Element::Physical,
    Element::Pyro,
    Element::Hydro,
    Element::Dendro,
    Element::Electro,
    Element::Cryo,
    Element::Anemo,
    Element::Geo,
];

pub(super) const PLAIN: [(&str, Stat); 17] = [
    ("atk", Stat::Atk),
    ("atk%", Stat::AtkRatio),
    ("hp", Stat::Hp),
    ("hp%", Stat::HpRatio),
    ("def", Stat::Def),
    ("def%", Stat::DefRatio),
    ("ignored_def", Stat::IgnoredDef),
    ("em", Stat::Mastery),
    ("crit_rate", Stat::CritRate),
    ("crit_damage", Stat::CritDamage),
    ("recharge", Stat::Recharge),
    ("healing", Stat::Healing),
    ("healing_received", Stat::HealingReceived),
    ("attack_speed", Stat::AttackSpeed),
    ("damage", Stat::Damage),
    ("flat_damage", Stat::FlatDamage),
    ("resist", Stat::Resist),
];

/// What an effect changes. Ratios are written as in the game: 0.2 is 20%.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Stat {
    Atk,
    AtkRatio,
    Hp,
    HpRatio,
    Def,
    DefRatio,
    IgnoredDef,
    Mastery,
    CritRate,
    CritDamage,
    Recharge,
    Healing,
    HealingReceived,
    AttackSpeed,
    Damage,
    Resist,
    ElementDamage(Element),
    ElementResist(Element),
    ReactionDamage(Reaction),
    ReactionMultiplier(Reaction),
    /// Multiplies its whole damage too, apart from the rest: 0.05 is 5% more.
    ReactionElevation(Reaction),
    /// Damage added to a hit, before what multiplies it.
    FlatDamage,
    /// Only for some hits.
    Limited(Bonus, Scope),
}

/// What a bonus for some hits only can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bonus {
    Damage,
    FlatDamage,
    CritRate,
    CritDamage,
}

impl Bonus {
    pub(super) fn new(stat: Stat) -> Option<Self> {
        Some(match stat {
            Stat::Damage => Self::Damage,
            Stat::FlatDamage => Self::FlatDamage,
            Stat::CritRate => Self::CritRate,
            Stat::CritDamage => Self::CritDamage,
            _ => return None,
        })
    }

    pub fn stat(self) -> Stat {
        match self {
            Self::Damage => Stat::Damage,
            Self::FlatDamage => Stat::FlatDamage,
            Self::CritRate => Stat::CritRate,
            Self::CritDamage => Stat::CritDamage,
        }
    }
}

/// The kinds of attacks, as the game sorts them for the bonuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Attack {
    Normal,
    Charged,
    Plunge,
    Skill,
    Burst,
    /// None of these: reactions, passives, weapons...
    Other,
}

impl Attack {
    /// All but the last.
    pub(super) const NAMED: [(&str, Self); 5] = [
        ("normal", Self::Normal),
        ("charged", Self::Charged),
        ("plunge", Self::Plunge),
        ("skill", Self::Skill),
        ("burst", Self::Burst),
    ];

    /// "normal", as in the fight format.
    pub fn key(self) -> Option<&'static str> {
        let named = Self::NAMED.into_iter().find(|(_, attack)| *attack == self);
        named.map(|(name, _)| name)
    }

    pub(super) fn bit(self) -> u8 {
        1 << self as u8
    }

    /// What a hit can be: several when we cannot tell.
    pub(super) fn bits(hit: &Hit) -> u8 {
        // For a projectile, the effect is the one that threw it.
        let thrown = hit.gadget.and_then(|gadget| TABLE.gadgets.get(&gadget));
        let known = thrown.or_else(|| TABLE.attacks.get(&hit.ability?));
        known.copied().unwrap_or_else(|| match hit.origin {
            origins::Origin::Attack => {
                Self::Normal.bit() | Self::Charged.bit() | Self::Plunge.bit()
            }
            origins::Origin::Skill => Self::Skill.bit(),
            origins::Origin::Burst => Self::Burst.bit(),
            _ => Self::Other.bit(),
        })
    }
}

/// The hits a bonus is for: any of these attacks, with any of these elements, or the damage
/// of any of these reactions. Bits, in `Attack::ALL`, `ELEMENTS` and `Reaction::NAMED` order; 0
/// does not limit anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Scope {
    pub(super) attacks: u8,
    pub(super) elements: u8,
    pub(super) reactions: u32,
}

impl Scope {
    /// "normal+charged:hydro+cryo", either part empty if it limits nothing, or "::melt".
    pub(super) fn key(self) -> String {
        let attacks: Vec<_> = self.attacks().filter_map(Attack::key).collect();
        let elements: Vec<_> = self.elements().map(element_key).collect();
        let hits = format!("{}:{}", attacks.join("+"), elements.join("+"));
        let reactions: Vec<_> = self.reactions().filter_map(Reaction::key).collect();
        if reactions.is_empty() {
            hits
        } else {
            format!("{hits}:{}", reactions.join("+"))
        }
    }

    pub(super) fn from_key(key: &str) -> Option<Self> {
        let (attacks, rest) = key.split_once(':')?;
        let (elements, reactions) = rest.split_once(':').unwrap_or((rest, ""));
        let mut scope = Self::default();
        for name in attacks.split('+').filter(|name| !name.is_empty()) {
            let (_, attack) = Attack::NAMED.iter().find(|(known, _)| *known == name)?;
            scope.attacks |= attack.bit();
        }
        for name in elements.split('+').filter(|name| !name.is_empty()) {
            scope.elements |= element_bit(name)?;
        }
        for name in reactions.split('+').filter(|name| !name.is_empty()) {
            scope.reactions |= reaction_bit(name)?;
        }
        Some(scope)
    }

    /// Empty when it is for all of them.
    pub fn attacks(self) -> impl Iterator<Item = Attack> {
        let named = Attack::NAMED.into_iter().map(|(_, attack)| attack);
        named.filter(move |attack| self.attacks & attack.bit() != 0)
    }

    /// Empty when it is for all of them.
    pub fn elements(self) -> impl Iterator<Item = Element> {
        let all = ELEMENTS.into_iter().enumerate();
        all.filter(move |(i, _)| self.elements & (1 << i) != 0)
            .map(|(_, element)| element)
    }

    /// Empty when it is not for reactions.
    pub fn reactions(self) -> impl Iterator<Item = Reaction> {
        let all = Reaction::NAMED.into_iter().enumerate();
        all.filter(move |(i, _)| self.reactions & (1 << i) != 0)
            .map(|(_, reaction)| reaction)
    }

    /// Only when we are sure, except for reactions: the packets do not tell their damage
    /// from the rest.
    fn includes(self, hit: &Hit) -> bool {
        if self.reactions != 0 {
            return self.reactions().any(|reaction| may_be(hit, reaction));
        }
        let attack = self.attacks == 0 || Attack::bits(hit) & !self.attacks == 0;
        attack && (self.elements == 0 || self.elements().any(|e| e == hit.element))
    }
}

pub(super) fn element_bit(key: &str) -> Option<u8> {
    let place = ELEMENTS.iter().position(|e| element_key(*e) == key)?;
    Some(1 << place)
}

pub(super) fn reaction_bit(key: &str) -> Option<u32> {
    let place = Reaction::NAMED.iter().position(|r| r.key() == Some(key))?;
    Some(1 << place)
}

/// Whether a hit has an element that the damage of this reaction can have.
fn may_be(hit: &Hit, reaction: Reaction) -> bool {
    let plain = hit.step.is_some() && hit.ability.is_none() && hit.gadget.is_none();
    let elements: &[Element] = match reaction {
        Reaction::StellarConduct => &[Element::Cryo, Element::Electro],
        Reaction::StellarSwirl => &[Element::Cryo, Element::Anemo],
        Reaction::LunarCharged => &[Element::Electro],
        // No character deals it with a plain attack of their weapon.
        Reaction::LunarCrystallize if plain => &[],
        Reaction::LunarCrystallize => &[Element::Geo],
        Reaction::LunarBloom | Reaction::Bloom | Reaction::Burgeon | Reaction::Hyperbloom => {
            &[Element::Dendro]
        }
        _ => return true,
    };
    elements.contains(&hit.element)
}

pub(crate) fn element_key(element: Element) -> &'static str {
    element.key().unwrap_or("physical")
}

impl Stat {
    /// "pyro_damage", as in `data/buffs.json`, the saved fights and the fight format.
    pub fn key(self) -> String {
        match self {
            Self::ElementDamage(element) => format!("{}_damage", element_key(element)),
            Self::ElementResist(element) => format!("{}_resist", element_key(element)),
            Self::ReactionDamage(reaction) => {
                format!("{}_reaction", reaction.key().unwrap_or("unknown"))
            }
            Self::ReactionMultiplier(reaction) => {
                format!("{}_multiplier", reaction.key().unwrap_or("unknown"))
            }
            Self::ReactionElevation(reaction) => {
                format!("{}_elevation", reaction.key().unwrap_or("unknown"))
            }
            Self::Limited(bonus, scope) => format!("{}:{}", bonus.stat().key(), scope.key()),
            plain => {
                let known = PLAIN.iter().find(|(_, stat)| *stat == plain);
                known.map_or("", |(key, _)| key).to_owned()
            }
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        if let Some((_, stat)) = PLAIN.iter().find(|(known, _)| *known == key) {
            return Some(*stat);
        }
        if let Some((bonus, scope)) = key.split_once(':') {
            let bonus = Bonus::new(Self::from_key(bonus)?)?;
            return Some(Self::Limited(bonus, Scope::from_key(scope)?));
        }
        let (name, kind) = key.rsplit_once('_')?;
        let element = || ELEMENTS.into_iter().find(|e| element_key(*e) == name);
        match kind {
            "damage" => element().map(Self::ElementDamage),
            "resist" => element().map(Self::ElementResist),
            "reaction" => Reaction::from_key(name).map(Self::ReactionDamage),
            "multiplier" => Reaction::from_key(name).map(Self::ReactionMultiplier),
            "elevation" => Reaction::from_key(name).map(Self::ReactionElevation),
            _ => None,
        }
    }

    pub fn parts(self) -> (Self, Scope) {
        match self {
            Self::Limited(bonus, scope) => (bonus.stat(), scope),
            stat => (stat, Scope::default()),
        }
    }

    pub fn element(self) -> Option<Element> {
        match self {
            Self::ElementDamage(element) | Self::ElementResist(element) => Some(element),
            _ => None,
        }
    }

    pub fn same_kind(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// A number of points, not a percentage.
    pub fn is_flat(self) -> bool {
        matches!(
            self,
            Self::Atk
                | Self::Hp
                | Self::Def
                | Self::Mastery
                | Self::FlatDamage
                | Self::Limited(Bonus::FlatDamage, _)
        )
    }

    /// Whether it may matter to a hit: another element's bonus does not. Energy Recharge does,
    /// it is among the stats shown above the buffs, and some damage follows it.
    pub(super) fn concerns(self, hit: &Hit) -> bool {
        match self {
            Self::ElementDamage(own) | Self::ElementResist(own) => own == hit.element,
            Self::ReactionMultiplier(reaction) | Self::ReactionElevation(reaction) => {
                may_be(hit, reaction)
            }
            Self::Limited(_, scope) => scope.includes(hit),
            Self::Healing | Self::HealingReceived | Self::AttackSpeed => false,
            _ => true,
        }
    }

    /// Whether it may matter to a hit on whoever has it, rather than to their own hits.
    pub(super) fn protects(self) -> bool {
        self.is_resist() || matches!(self, Self::Def | Self::DefRatio)
    }

    pub(super) fn is_resist(self) -> bool {
        matches!(self, Self::Resist | Self::ElementResist(_))
    }
}

impl TryFrom<String> for Stat {
    type Error = String;

    fn try_from(key: String) -> Result<Self, String> {
        Self::from_key(&key).ok_or(key)
    }
}
