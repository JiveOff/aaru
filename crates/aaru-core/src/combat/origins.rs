//! Where a hit comes from: attack, skill, burst… The game refers to its effects
//! by a hash of their internal name, see `data/origins.toml`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::ids::by_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Attack,
    Skill,
    Burst,
    Passive,
    Other,
}

#[derive(Deserialize)]
struct File {
    guessed_abilities: Vec<String>,
    guessed_gadgets: HashSet<u64>,
    abilities: HashMap<String, Origin>,
    #[serde(deserialize_with = "by_id")]
    gadgets: HashMap<u64, Origin>,
}

struct Origins {
    guessed_abilities: HashSet<u64>,
    guessed_gadgets: HashSet<u64>,
    abilities: HashMap<u64, (String, Origin)>,
    gadgets: HashMap<u64, Origin>,
}

static ORIGINS: LazyLock<Origins> = LazyLock::new(|| {
    let file: File =
        toml::from_str(include_str!("../../../../data/origins.toml")).expect("data/origins.toml");
    Origins {
        guessed_abilities: file.guessed_abilities.iter().map(|n| hash(n)).collect(),
        guessed_gadgets: file.guessed_gadgets,
        abilities: file
            .abilities
            .into_iter()
            .map(|(name, origin)| (hash(&name), (name, origin)))
            .collect(),
        gadgets: file.gadgets,
    }
});

pub fn hash(name: &str) -> u64 {
    let hash = name.bytes().fold(0u32, |hash, byte| {
        hash.wrapping_mul(131).wrapping_add(u32::from(byte))
    });
    u64::from(hash)
}

pub fn ability(hash: u64) -> Option<Origin> {
    any_ability(hash).filter(|_| !ORIGINS.guessed_abilities.contains(&hash))
}

fn any_ability(hash: u64) -> Option<Origin> {
    ORIGINS.abilities.get(&hash).map(|(_, origin)| *origin)
}

pub fn name(hash: u64) -> Option<&'static str> {
    ORIGINS.abilities.get(&hash).map(|(name, _)| name.as_str())
}

pub fn gadget(id: u64) -> Option<Origin> {
    any_gadget(id).filter(|_| !ORIGINS.guessed_gadgets.contains(&id))
}

fn any_gadget(id: u64) -> Option<Origin> {
    ORIGINS.gadgets.get(&id).copied()
}

/// For a hit that nothing else explains: a passive touches its effect, but it could also be
/// one of the talent that the passive adds to.
pub fn guess(ability: Option<u64>, gadget: Option<u64>) -> Option<Origin> {
    let of_ability = ability.and_then(any_ability);
    of_ability.or_else(|| any_gadget(gadget?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hashes seen in a real session.
    #[test]
    fn matches_the_hashes_seen_in_packets() {
        assert_eq!(hash("Default"), 1178079449);
        assert_eq!(ability(1522849190), Some(Origin::Attack)); // Skirk
        assert_eq!(ability(1850807351), Some(Origin::Passive)); // Yae Miko
        assert_eq!(gadget(42114003), Some(Origin::Burst)); // Skirk
        let rain_sword = hash("Avatar_Xingqiu_Minazuki_Attack01");
        assert_eq!(ability(rain_sword), Some(Origin::Burst));
        // Some names are written another way.
        let faruzan = ability(hash("Avatar_Faruzan_Elemental_Art"));
        assert_eq!(faruzan, Some(Origin::Skill));
        // Others say nothing: the talent that gives their numbers does.
        let of = |name| ability(hash(name));
        assert_eq!(of("Avatar_Mona_StarChart"), Some(Origin::Burst));
        assert_eq!(of("Avatar_Mizuki_Talent_1_New"), Some(Origin::Passive));
        assert_eq!(gadget(41023011), Some(Origin::Skill)); // Xiangling's Guoba
        let partner = "Avatar_Odette_ElementalArt_Partner_MoveAsist";
        assert_eq!(name(1666233809), Some(partner));
        assert_eq!(ability(1666233809), Some(Origin::Skill));
    }
}
