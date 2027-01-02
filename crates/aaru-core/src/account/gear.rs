//! Weapons, artifacts, talents and enemies, from `data/gear.json`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::combat::Element;
use crate::combat::origins::Origin;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Stat {
    Hp,
    HpPercent,
    BaseAttack,
    Attack,
    AttackPercent,
    Defense,
    DefensePercent,
    ElementMastery,
    ChargeEfficiency,
    Critical,
    CriticalHurt,
    HealAdd,
    PhysicalAddHurt,
    FireAddHurt,
    ElecAddHurt,
    WaterAddHurt,
    GrassAddHurt,
    WindAddHurt,
    RockAddHurt,
    IceAddHurt,
    #[serde(other)]
    Other,
}

impl Stat {
    pub fn element(self) -> Option<Element> {
        Some(match self {
            Self::PhysicalAddHurt => Element::Physical,
            Self::FireAddHurt => Element::Pyro,
            Self::ElecAddHurt => Element::Electro,
            Self::WaterAddHurt => Element::Hydro,
            Self::GrassAddHurt => Element::Dendro,
            Self::WindAddHurt => Element::Anemo,
            Self::RockAddHurt => Element::Geo,
            Self::IceAddHurt => Element::Cryo,
            _ => return None,
        })
    }

    /// The others are ratios: 0.466 = 46.6%.
    pub fn is_flat(self) -> bool {
        use Stat::*;
        matches!(self, Hp | BaseAttack | Attack | Defense | ElementMastery)
    }

    /// The number shown in game: whole, or a percentage with one decimal.
    pub fn shown(self, value: f32) -> f64 {
        if self.is_flat() {
            half_up(value.into())
        } else {
            tenths(f64::from(value) * 100.0)
        }
    }
}

/// Rounded to one decimal like the game: 5.25 gives 5.3, where `{:.1}` writes 5.2.
pub fn tenths(value: f64) -> f64 {
    half_up(value * 10.0) / 10.0
}

/// The thousandths first: an `f32` holds 0.0525 as 0.052499998.
fn half_up(value: f64) -> f64 {
    ((value * 1000.0).round() / 1000.0).round()
}

#[derive(Deserialize)]
struct Table {
    avatars: HashMap<u64, Avatar>,
    casts: HashMap<u64, Cast>,
    resists: HashMap<u64, [f32; 8]>,
    bosses: HashSet<u64>,
    harmless: HashSet<u64>,
    monster_icons: HashMap<u64, String>,
    depots: HashMap<u64, Depot>,
    weapons: HashMap<u64, Weapon>,
    weapon_curves: HashMap<String, Vec<f32>>,
    artifacts: HashMap<u64, Artifact>,
    main_stats: HashMap<u64, Stat>,
    /// By number of stars, then by level.
    main_values: HashMap<u64, HashMap<Stat, Vec<f32>>>,
    sub_stats: HashMap<u64, SubStat>,
}

#[derive(Deserialize)]
struct Avatar {
    stars: u64,
    icon: String,
    /// Higher for the newest, 0 for the Traveler.
    #[serde(default)]
    release: u64,
    /// The Traveler's double, used by the game for its shooter mode only.
    #[serde(default)]
    shooter: bool,
}

#[derive(Deserialize)]
pub struct Cast {
    pub kind: Origin,
    /// Several for the two Travelers.
    pub avatars: Vec<u64>,
    /// Name of the effect, for a skill that can be used again at once.
    pub ability: Option<String>,
    /// A skill of its own, which takes the place of the first one on the button.
    #[serde(default)]
    pub follows: bool,
    /// Meant to be tapped repeatedly: the game counts each one.
    #[serde(default)]
    pub taps: bool,
    /// Uses in a row before the cooldown, without what constellations add.
    #[serde(default = "one")]
    pub charges: usize,
}

fn one() -> usize {
    1
}

pub const RESISTS: [Element; 8] = [
    Element::Physical,
    Element::Pyro,
    Element::Hydro,
    Element::Dendro,
    Element::Electro,
    Element::Cryo,
    Element::Anemo,
    Element::Geo,
];

/// A character's talent set: the Traveler has one per element.
#[derive(Deserialize)]
pub struct Depot {
    element: Option<String>,
    /// Attack, skill, burst.
    pub skills: [u32; 3],
    pub groups: [u32; 3],
    #[serde(default)]
    pub talents: Vec<u64>,
}

#[derive(Deserialize)]
pub struct Weapon {
    pub stars: u64,
    props: Vec<WeaponProp>,
    promotions: Vec<f32>,
}

#[derive(Deserialize)]
struct WeaponProp {
    stat: Stat,
    value: f32,
    curve: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Artifact {
    pub set: u64,
    /// 0 to 4: flower, plume, sands, goblet, circlet.
    pub slot: usize,
    pub stars: u64,
}

#[derive(Deserialize)]
struct SubStat {
    stat: Stat,
    value: f32,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/gear.json")).expect("data/gear.json")
});

/// `None` for a trial or unknown character.
pub fn avatar_stars(avatar: u64) -> Option<u64> {
    TABLE.avatars.get(&avatar).map(|a| a.stars)
}

pub fn avatar_release(avatar: u64) -> u64 {
    TABLE.avatars.get(&avatar).map_or(0, |a| a.release)
}

/// Sent with the player's characters, but with a level and gear of its own.
pub fn is_shooter(avatar: u64) -> bool {
    TABLE.avatars.get(&avatar).is_some_and(|a| a.shooter)
}

/// https link to a character's icon.
pub fn avatar_image(avatar: u64) -> Option<String> {
    let icon = &TABLE.avatars.get(&avatar)?.icon;
    Some(format!("https://gi.yatta.moe/assets/UI/{icon}.png"))
}

/// The burst paid for with energy, as opposed to a variant such as the one
/// Skirk uses in her combat stance.
pub fn is_main_burst(skill: u64) -> bool {
    let mut depots = TABLE.depots.values();
    depots.any(|d| u64::from(d.skills[2]) == skill)
}

/// The skill on the button at first, as opposed to those that take its place.
pub fn is_main_skill(skill: u64) -> bool {
    let mut depots = TABLE.depots.values();
    depots.any(|d| u64::from(d.skills[1]) == skill)
}

pub fn cast(skill: u64) -> Option<&'static Cast> {
    TABLE.casts.get(&skill)
}

/// An enemy's resistances, in `RESISTS` order.
pub fn resists(monster: u64) -> [f32; 8] {
    TABLE.resists.get(&monster).copied().unwrap_or([0.1; 8])
}

/// Bosses are never frozen.
pub fn is_boss(monster: u64) -> bool {
    TABLE.bosses.contains(&monster)
}

/// An ordinary animal, such as a bird or a boar: hitting it is not a fight.
pub fn is_harmless(monster: u64) -> bool {
    TABLE.harmless.contains(&monster)
}

/// Name of an enemy's icon. Enemies that look alike share it.
pub fn monster_icon(monster: u64) -> Option<&'static str> {
    TABLE.monster_icons.get(&monster).map(String::as_str)
}

pub fn depot(id: u64) -> Option<&'static Depot> {
    TABLE.depots.get(&id)
}

impl Depot {
    pub fn element(&self) -> Option<Element> {
        let key = self.element.as_deref()?;
        RESISTS.into_iter().find(|e| e.key() == Some(key))
    }
}

pub fn weapon(id: u64) -> Option<&'static Weapon> {
    TABLE.weapons.get(&id)
}

impl Weapon {
    pub fn stats(&self, level: u32, ascension: u32) -> Vec<(Stat, f32)> {
        let promotion = self.promotions.get(ascension as usize).copied();
        self.props
            .iter()
            .filter_map(|p| {
                let growth = TABLE.weapon_curves.get(&p.curve)?;
                let mut value = p.value * growth.get(level.checked_sub(1)? as usize)?;
                if p.stat == Stat::BaseAttack {
                    value += promotion.unwrap_or_default();
                }
                Some((p.stat, value))
            })
            .collect()
    }
}

pub fn artifact(id: u64) -> Option<Artifact> {
    TABLE.artifacts.get(&id).copied()
}

/// `level`: 1 for a fresh artifact, 21 for a "+20".
pub fn main_stat(id: u32, stars: u64, level: u32) -> Option<(Stat, f32)> {
    let stat = *TABLE.main_stats.get(&u64::from(id))?;
    let values = TABLE.main_values.get(&stars)?.get(&stat)?;
    Some((stat, *values.get(level.checked_sub(1)? as usize)?))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sub {
    pub stat: Stat,
    pub value: f32,
    /// Its first roll alone.
    pub initial: f32,
    /// Number of rolls added together, including the first.
    pub rolls: usize,
}

pub fn sub_stats(ids: &[u32]) -> Vec<Sub> {
    let mut stats: Vec<Sub> = Vec::new();
    for sub in ids
        .iter()
        .filter_map(|id| TABLE.sub_stats.get(&u64::from(*id)))
    {
        match stats.iter_mut().find(|s| s.stat == sub.stat) {
            Some(known) => {
                known.value += sub.value;
                known.rolls += 1;
            }
            None => stats.push(Sub {
                stat: sub.stat,
                value: sub.value,
                initial: sub.value,
                rolls: 1,
            }),
        }
    }
    stats
}

/// The usual measure of an artifact: twice the CRIT Rate plus the CRIT DMG
/// from substats, in percentage points.
pub fn crit_value(ids: &[u32]) -> f32 {
    sub_stats(ids)
        .iter()
        .map(|sub| match sub.stat {
            Stat::Critical => sub.value * 200.0,
            Stat::CriticalHurt => sub.value * 100.0,
            _ => 0.0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001 * b
    }

    #[test]
    fn computes_the_values_shown_in_game() {
        // Mistsplitter Reforged, level 90: 674 ATK, 44.1% CRIT DMG.
        let stats = weapon(11509).unwrap().stats(90, 6);
        assert_eq!(stats[0].0, Stat::BaseAttack);
        assert!(close(stats[0].1, 674.33), "{stats:?}");
        assert_eq!(stats[1].0, Stat::CriticalHurt);
        assert!(close(stats[1].1, 0.441), "{stats:?}");
        // 5-star flower +20: 4780 HP.
        let flower = TABLE.main_stats.iter().find(|(_, s)| **s == Stat::Hp);
        let (stat, value) = main_stat(*flower.unwrap().0 as u32, 5, 21).unwrap();
        assert!(stat == Stat::Hp && close(value, 4780.0), "{value}");
    }

    #[test]
    fn counts_rolls_and_crit_value() {
        let id = |stat| {
            let mut found = TABLE.sub_stats.iter().filter(|(_, s)| s.stat == stat);
            *found.next().unwrap().0 as u32
        };
        let (rate, damage) = (id(Stat::Critical), id(Stat::CriticalHurt));
        let subs = sub_stats(&[rate, damage, rate]);
        assert_eq!((subs[0].rolls, subs[1].rolls), (2, 1));
        let expected = subs[0].value * 200.0 + subs[1].value * 100.0;
        assert!(close(crit_value(&[rate, damage, rate]), expected));
    }

    /// Every artifact of the game: up to 6 rolls of a stat, among 4 values.
    #[test]
    fn rounds_halves_up_whatever_the_rolls() {
        assert_eq!(Stat::AttackPercent.shown(0.0525), 5.3);
        for tier in (501_021..=501_241).step_by(10) {
            let known = |id: u32| TABLE.sub_stats.contains_key(&u64::from(id));
            if !known(tier) {
                continue;
            }
            for rolls in 1..=6 {
                for mix in 0..4u32.pow(rolls) {
                    let ids: Vec<u32> = (0..rolls).map(|i| tier + mix / 4u32.pow(i) % 4).collect();
                    let sub = sub_stats(&ids)[0];
                    // The table's values, exact: in hundredths, or in hundredths of a percent.
                    let scale = if sub.stat.is_flat() { 100.0 } else { 10_000.0 };
                    let exact = |id: &u32| (TABLE.sub_stats[&u64::from(*id)].value * scale).round();
                    let exact: u32 = ids.iter().map(|id| exact(id) as u32).sum();
                    let expected = if sub.stat.is_flat() {
                        f64::from((exact + 50) / 100)
                    } else {
                        f64::from((exact + 5) / 10) / 10.0
                    };
                    assert_eq!(sub.stat.shown(sub.value), expected, "{ids:?}");
                }
            }
        }
    }

    #[test]
    fn every_button_casts_its_own_talent() {
        let kinds = [Origin::Attack, Origin::Skill, Origin::Burst];
        for (id, depot) in &TABLE.depots {
            for (skill, kind) in depot.skills.into_iter().zip(kinds) {
                // Missing for the characters of tests.
                if let Some(cast) = cast(skill.into()) {
                    assert_eq!(cast.kind, kind, "{skill} of {id}");
                }
            }
        }
    }

    #[test]
    fn enemies_have_an_icon() {
        assert_eq!(
            monster_icon(20011001),
            Some("UI_MonsterIcon_Slime_Water_02")
        );
    }

    #[test]
    fn ordinary_animals_are_harmless() {
        // White Pigeon, Squirrel, Ocean Crab, Crimson Fox, Shiba, then those that bite:
        // Forest Boar, Snowboar, Pale-Furred Wolf, Rishboland Tiger, Rock Crab.
        for id in [
            28030301, 28020201, 28010103, 28020102, 28020403, 28020301, 28020303, 28023002,
            28060201, 28010601,
        ] {
            assert!(is_harmless(id), "{id}");
        }
        // Great Snowboar King, Ancient Ironquill, the Tent Tortoise of a challenge, then a
        // slime.
        for id in [28020304, 28021801, 28021301, 20011001] {
            assert!(!is_harmless(id), "{id}");
        }
    }

    #[test]
    fn unknown_ids_are_harmless() {
        assert!(monster_icon(1).is_none());
        assert!(weapon(1).is_none() && artifact(1).is_none());
        assert!(main_stat(1, 5, 0).is_none());
        assert!(sub_stats(&[1, 2]).is_empty());
        assert!(weapon(11509).unwrap().stats(0, 99).is_empty());
    }
}
