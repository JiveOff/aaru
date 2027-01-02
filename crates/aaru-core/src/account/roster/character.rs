//! A character: level, talents and final stats.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use auto_artifactarium::r#gen::protos::AvatarInfo;
use serde::{Deserialize, Serialize};

use crate::account::gear;
use crate::combat::Element;
use crate::protocol::tree::{Message, Value};

pub(super) const EXPERIENCE: u32 = 1001;

pub(super) const ASCENSION: u32 = 1002;

pub(super) const LEVEL: u32 = 4001;

/// To not take any number for one of these.
const HIGHEST_LEVEL: u64 = 100;

const HIGHEST_ASCENSION: u64 = 8;

/// Without constellations.
const HIGHEST_TALENT: u64 = 10;

/// The character's final stats, in `Character::stats`.
pub const BASE_HP: u32 = 1;

pub const BASE_ATTACK: u32 = 4;

/// Already in `ATTACK`.
pub const ATTACK_RATIO: u32 = 6;

pub const BASE_DEFENSE: u32 = 7;

pub const MAX_HP: u32 = 2000;

pub const ATTACK: u32 = 2001;

pub const DEFENSE: u32 = 2002;

pub const CRIT_RATE: u32 = 20;

pub const CRIT_DAMAGE: u32 = 22;

pub const ENERGY_RECHARGE: u32 = 23;

pub const HEALING: u32 = 26;

pub const ELEMENTAL_MASTERY: u32 = 28;

pub const DAMAGE_BONUSES: [(Element, u32); 8] = [
    (Element::Physical, 30),
    (Element::Pyro, 40),
    (Element::Electro, 41),
    (Element::Hydro, 42),
    (Element::Dendro, 43),
    (Element::Anemo, 44),
    (Element::Geo, 45),
    (Element::Cryo, 46),
];

/// `AvatarInfo.avatar_type` of the player's own characters. Lent ones have 3.
pub(super) const OWNED: u32 = 1;

const FIRST_AVATAR: u64 = 10000000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    /// The newest first, as in the game.
    #[default]
    Release,
    Level,
    Rarity,
    Friendship,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Release, Self::Level, Self::Rarity, Self::Friendship];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub avatar: u64,
    #[serde(default)]
    pub guid: u64,
    pub level: u32,
    /// Since that level.
    #[serde(default)]
    pub experience: u32,
    pub ascension: u32,
    pub constellations: usize,
    pub friendship: u32,
    /// Talent set, see `gear::depot`.
    pub depot: u64,
    /// Attack, skill, burst, constellation bonus included.
    pub talents: [u32; 3],
    /// The same, without that bonus.
    #[serde(default)]
    pub base_talents: [u32; 3],
    pub stats: BTreeMap<u32, f32>,
    pub(super) equipped: Vec<u64>,
    /// When the player obtained them, in Unix seconds. `None` in the files written before 0.1.7,
    /// until the next login.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub born: Option<i64>,
    /// Lent by the game, not the player's. Only kept with a fight.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lent: bool,
}

/// Levels of the three talents of a set, without the bonus of the constellations, then
/// with it.
pub(super) fn talents(
    depot: u64,
    level: impl Fn(u32) -> Option<u32>,
    extra: impl Fn(u32) -> Option<u32>,
) -> ([u32; 3], [u32; 3]) {
    let Some(depot) = gear::depot(depot) else {
        return ([0; 3], [0; 3]);
    };
    let base = depot.skills.map(|skill| level(skill).unwrap_or(1));
    let all = std::array::from_fn(|i| base[i] + extra(depot.groups[i]).unwrap_or(0));
    (base, all)
}

/// Talent set of every character but the Traveler, who has one per element.
pub fn first_depot(avatar: u64) -> u64 {
    avatar.saturating_sub(FIRST_AVATAR) * 100 + 1
}

impl Character {
    /// At least 1, as other tools expect: the talents of a Traveler without an element
    /// are not known.
    pub fn exported_talents(&self) -> [u32; 3] {
        self.base_talents.map(|level| level.max(1))
    }

    pub(super) fn new(info: &AvatarInfo) -> Option<Self> {
        // Lent by a quest, a domain or a trial event: with a GUID of this player too, but
        // another type, and no friendship level. No type: its field may have moved.
        if !matches!(info.avatar_type, 0 | OWNED) {
            return None;
        }
        Self::read(info).filter(|c| c.friendship > 0)
    }

    /// Only one that is not the player's.
    pub(super) fn lent(info: &AvatarInfo) -> Option<Self> {
        if matches!(info.avatar_type, 0 | OWNED) {
            return None;
        }
        let character = Self::read(info)?;
        Some(Self {
            lent: true,
            ..character
        })
    }

    fn read(info: &AvatarInfo) -> Option<Self> {
        let avatar = u64::from(info.avatar_id);
        gear::avatar_stars(avatar)?;
        if gear::is_shooter(avatar) {
            return None;
        }
        let friendship = info.fetter_info.as_ref().map_or(0, |f| f.exp_level);
        let prop = |id| {
            let value = info.prop_map.get(&id).map(|p| p.val);
            value.and_then(|v| u32::try_from(v).ok()).unwrap_or(0)
        };
        let depot = u64::from(info.skill_depot_id);
        let (base_talents, talents) = talents(
            depot,
            |skill| info.skill_level_map.get(&skill).copied(),
            |group| info.proud_skill_extra_level_map.get(&group).copied(),
        );
        let mut equipped = info.equip_guid_list.clone();
        equipped.sort_unstable();
        Some(Self {
            avatar,
            guid: info.guid,
            level: prop(LEVEL).max(1),
            experience: prop(EXPERIENCE),
            ascension: prop(ASCENSION),
            constellations: info.talent_id_list.len(),
            friendship,
            depot,
            talents,
            base_talents,
            stats: info.fight_prop_map.iter().map(|(k, v)| (*k, *v)).collect(),
            equipped,
            born: (info.born_time > 0).then(|| info.born_time.into()),
            lent: false,
        })
    }

    pub(super) fn set_properties(&mut self, message: Message) {
        for (_, value) in message.fields() {
            let Value::Bytes(entry) = value else {
                continue;
            };
            let Some(entry) = Message::new(entry) else {
                continue;
            };
            // The number itself, left out if zero, or, as at login, a message that
            // repeats the key.
            let value = match entry.fields().find(|(field, _)| *field == 2) {
                Some((_, Value::Varint(value))) => Some(value),
                Some((_, Value::Bytes(_))) => entry
                    .message(2)
                    .filter(|value| value.int(1) == entry.int(1))
                    .map(|value| value.int(4).unwrap_or(0)),
                Some(_) => None,
                None => Some(0),
            };
            let (Some(key), Some(value)) = (entry.int(1), value) else {
                continue;
            };
            let Ok(number) = u32::try_from(value) else {
                continue;
            };
            match u32::try_from(key) {
                Ok(LEVEL) if (1..=HIGHEST_LEVEL).contains(&value) => self.level = number,
                Ok(ASCENSION) if value <= HIGHEST_ASCENSION => self.ascension = number,
                Ok(EXPERIENCE) => self.experience = number,
                _ => {}
            }
        }
    }

    /// The answer has the talent, its former level and the new one. The request only
    /// has the former.
    pub(super) fn raise_talent(&mut self, numbers: &[u64]) {
        let Some(depot) = gear::depot(self.depot) else {
            return;
        };
        let talent = |skill: &u32| numbers.contains(&u64::from(*skill));
        let Some(i) = depot.skills.iter().position(talent) else {
            return;
        };
        let former = self.base_talents[i];
        let higher = u64::from(former) + 1..=HIGHEST_TALENT;
        let new = numbers.iter().filter(|n| higher.contains(n)).max();
        if let Some(new) = new.filter(|_| numbers.contains(&u64::from(former))) {
            let gained = *new as u32 - former;
            self.base_talents[i] += gained;
            self.talents[i] += gained;
        }
    }

    /// A character as they are when obtained, for one that nobody has yet.
    pub fn newcomer(avatar: u64) -> Self {
        Self {
            avatar,
            guid: 0,
            level: 1,
            experience: 0,
            ascension: 0,
            constellations: 0,
            friendship: 1,
            depot: first_depot(avatar),
            talents: [1; 3],
            base_talents: [1; 3],
            stats: BTreeMap::new(),
            equipped: Vec::new(),
            born: None,
            lent: false,
        }
    }

    /// `None` for an element nobody knows, such as a Traveler's who has none yet.
    pub fn element(&self) -> Option<Element> {
        gear::depot(self.depot).and_then(gear::Depot::element)
    }

    pub fn sort_key(&self, sort: Sort) -> impl Ord + use<> {
        let level = u64::from(self.level);
        let stars = gear::avatar_stars(self.avatar).unwrap_or_default();
        let release = gear::avatar_release(self.avatar);
        let first = match sort {
            Sort::Release => release,
            Sort::Level => level,
            Sort::Rarity => stars,
            Sort::Friendship => u64::from(self.friendship),
        };
        (Reverse((first, level, stars, release)), self.avatar)
    }

    pub fn stat(&self, id: u32) -> f32 {
        self.stats.get(&id).copied().unwrap_or_default()
    }
}
