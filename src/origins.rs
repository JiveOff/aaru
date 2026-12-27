//! D'où vient un coup : attaque, compétence, déchaînement… Le jeu désigne ses
//! effets par une empreinte de leur nom interne, voir `data/origins.toml`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Normale, chargée ou plongeante.
    Attack,
    Skill,
    Burst,
    /// Talent passif ou constellation.
    Passive,
    /// Effet absent de la table.
    Other,
}

#[derive(Deserialize)]
struct File {
    abilities: HashMap<String, Origin>,
    gadgets: HashMap<String, Origin>,
}

struct Origins {
    abilities: HashMap<u64, Origin>,
    gadgets: HashMap<u64, Origin>,
}

static ORIGINS: LazyLock<Origins> = LazyLock::new(|| {
    let file: File =
        toml::from_str(include_str!("../data/origins.toml")).expect("data/origins.toml");
    Origins {
        abilities: file
            .abilities
            .into_iter()
            .map(|(name, origin)| (hash(&name), origin))
            .collect(),
        gadgets: file
            .gadgets
            .into_iter()
            .map(|(id, origin)| (id.parse().expect("ID dans data/origins.toml"), origin))
            .collect(),
    }
});

/// Empreinte d'un nom d'effet, telle qu'elle circule dans les paquets.
pub fn hash(name: &str) -> u64 {
    let hash = name.bytes().fold(0u32, |hash, byte| {
        hash.wrapping_mul(131).wrapping_add(u32::from(byte))
    });
    u64::from(hash)
}

pub fn ability(hash: u64) -> Option<Origin> {
    ORIGINS.abilities.get(&hash).copied()
}

pub fn gadget(id: u64) -> Option<Origin> {
    ORIGINS.gadgets.get(&id).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empreintes relevées sur une vraie session.
    #[test]
    fn matches_the_hashes_seen_in_packets() {
        assert_eq!(hash("Default"), 1178079449);
        assert_eq!(ability(1522849190), Some(Origin::Attack)); // Skirk
        assert_eq!(ability(1850807351), Some(Origin::Passive)); // Yae Miko
        assert_eq!(gadget(42114003), Some(Origin::Burst)); // Skirk
    }
}
