//! Armes, artefacts et aptitudes, depuis `data/gear.json`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::combat::Element;
use crate::origins::Origin;

/// Nommées comme dans les données du jeu.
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
    /// Élément d'un bonus de dégâts.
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

    /// Les autres sont des proportions : 0,466 = 46,6 %.
    pub fn is_flat(self) -> bool {
        use Stat::*;
        matches!(self, Hp | BaseAttack | Attack | Defense | ElementMastery)
    }
}

#[derive(Deserialize)]
struct Table {
    avatars: HashMap<u64, Avatar>,
    casts: HashMap<u64, Cast>,
    resists: HashMap<u64, [f32; 8]>,
    depots: HashMap<u64, Depot>,
    weapons: HashMap<u64, Weapon>,
    weapon_curves: HashMap<String, Vec<f32>>,
    artifacts: HashMap<u64, Artifact>,
    main_stats: HashMap<u64, Stat>,
    /// Par nombre d'étoiles, puis par niveau.
    main_values: HashMap<u64, HashMap<Stat, Vec<f32>>>,
    sub_stats: HashMap<u64, SubStat>,
}

#[derive(Deserialize)]
struct Avatar {
    stars: u64,
    icon: String,
}

/// Une aptitude lancée par un bouton.
#[derive(Deserialize)]
pub struct Cast {
    pub kind: Origin,
    /// Plusieurs pour les deux Voyageurs.
    pub avatars: Vec<u64>,
}

/// Ordre des résistances d'un ennemi.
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

/// Jeu d'aptitudes d'un personnage : le Voyageur en a un par élément.
#[derive(Deserialize)]
pub struct Depot {
    element: Option<String>,
    /// Attaque, compétence, déchaînement.
    pub skills: [u32; 3],
    pub groups: [u32; 3],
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
    /// 0 à 4 : fleur, plume, sablier, coupe, couronne.
    pub slot: usize,
    pub stars: u64,
}

#[derive(Deserialize)]
struct SubStat {
    stat: Stat,
    value: f32,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/gear.json")).expect("data/gear.json")
});

/// `None` pour un personnage d'essai ou inconnu.
pub fn avatar_stars(avatar: u64) -> Option<u64> {
    TABLE.avatars.get(&avatar).map(|a| a.stars)
}

/// Lien https de l'icône d'un personnage.
pub fn avatar_image(avatar: u64) -> Option<String> {
    let icon = &TABLE.avatars.get(&avatar)?.icon;
    Some(format!("https://gi.yatta.moe/assets/UI/{icon}.png"))
}

pub fn cast(skill: u64) -> Option<&'static Cast> {
    TABLE.casts.get(&skill)
}

/// Résistances d'un ennemi, dans l'ordre de `RESISTS`.
pub fn resists(monster: u64) -> [f32; 8] {
    TABLE.resists.get(&monster).copied().unwrap_or([0.1; 8])
}

pub fn depot(id: u64) -> Option<&'static Depot> {
    TABLE.depots.get(&id)
}

impl Depot {
    pub fn element(&self) -> Option<Element> {
        Some(match self.element.as_deref()? {
            "pyro" => Element::Pyro,
            "hydro" => Element::Hydro,
            "dendro" => Element::Dendro,
            "electro" => Element::Electro,
            "cryo" => Element::Cryo,
            "anemo" => Element::Anemo,
            "geo" => Element::Geo,
            _ => return None,
        })
    }
}

pub fn weapon(id: u64) -> Option<&'static Weapon> {
    TABLE.weapons.get(&id)
}

impl Weapon {
    /// Attaque de base, puis statistique secondaire s'il y en a une.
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

/// `level` : 1 pour un artefact neuf, 21 pour un « +20 ».
pub fn main_stat(id: u32, stars: u64, level: u32) -> Option<(Stat, f32)> {
    let stat = *TABLE.main_stats.get(&u64::from(id))?;
    let values = TABLE.main_values.get(&stars)?.get(&stat)?;
    Some((stat, *values.get(level.checked_sub(1)? as usize)?))
}

/// Statistique secondaire d'un artefact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sub {
    pub stat: Stat,
    pub value: f32,
    /// Nombre de tirages additionnés, le premier compris.
    pub rolls: usize,
}

/// Additionne les améliorations d'une même statistique, dans l'ordre du jeu.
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
                rolls: 1,
            }),
        }
    }
    stats
}

/// Mesure habituelle d'un artefact : deux fois le taux critique plus les dégâts
/// critiques des statistiques secondaires, en points de pourcentage.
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

    /// Valeurs affichées en jeu.
    #[test]
    fn computes_the_values_shown_in_game() {
        // Lame de brouillard, niveau 90 : 674 d'attaque, 44,1 % de dégâts crit.
        let stats = weapon(11509).unwrap().stats(90, 6);
        assert_eq!(stats[0].0, Stat::BaseAttack);
        assert!(close(stats[0].1, 674.33), "{stats:?}");
        assert_eq!(stats[1].0, Stat::CriticalHurt);
        assert!(close(stats[1].1, 0.441), "{stats:?}");
        // Fleur 5 étoiles +20 : 4780 PV.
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

    #[test]
    fn unknown_ids_are_harmless() {
        assert!(weapon(1).is_none() && artifact(1).is_none());
        assert!(main_stat(1, 5, 0).is_none());
        assert!(sub_stats(&[1, 2]).is_empty());
        assert!(weapon(11509).unwrap().stats(0, 99).is_empty());
    }
}
