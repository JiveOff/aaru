//! Quel coup d'un enchaînement vient de partir : N1, N2… chargé ou plongeant.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::combat::Move;
use crate::origins::hash;

#[derive(Deserialize)]
struct File {
    events: HashMap<String, String>,
    abilities: HashMap<String, String>,
    modifiers: HashMap<String, HashMap<u64, String>>,
    gadgets: HashMap<u64, String>,
}

struct Steps {
    events: HashMap<u64, Move>,
    abilities: HashMap<u64, Move>,
    modifiers: HashMap<(u64, u64), Move>,
    gadgets: HashMap<u64, Move>,
}

static STEPS: LazyLock<Steps> = LazyLock::new(|| {
    let file: File =
        serde_json::from_str(include_str!("../data/steps.json")).expect("data/steps.json");
    let by_name = |names: HashMap<String, String>| {
        let entries = names.iter();
        entries.map(|(name, s)| (hash(name), step(s))).collect()
    };
    let modifiers = file.modifiers.iter().flat_map(|(ability, steps)| {
        let ability = hash(ability);
        steps.iter().map(move |(i, s)| ((ability, *i), step(s)))
    });
    Steps {
        modifiers: modifiers.collect(),
        gadgets: file.gadgets.iter().map(|(id, s)| (*id, step(s))).collect(),
        events: by_name(file.events),
        abilities: by_name(file.abilities),
    }
});

fn step(name: &str) -> Move {
    match name {
        "C" => Move::Charged,
        "P" => Move::Plunge,
        _ => {
            let number = name.strip_prefix('N').and_then(|n| n.parse().ok());
            Move::Normal(number.expect("coup dans data/steps.json"))
        }
    }
}

/// Coup porté par l'arme elle-même, nommé d'après son animation.
pub fn event(hash: u64) -> Option<Move> {
    STEPS.events.get(&hash).copied()
}

/// Coup porté par un effet du personnage ; `place` dit quelle étape de l'effet.
pub fn ability(hash: u64, place: u64) -> Option<Move> {
    // 3 premiers bits : 3 = une étape, dont le numéro suit sur 6 bits.
    let modifier = (place & 7 == 3).then_some((place >> 3) & 63);
    modifier
        .and_then(|m| STEPS.modifiers.get(&(hash, m)))
        .or_else(|| STEPS.abilities.get(&hash))
        .copied()
}

/// Projectile tiré : par son type, sinon par l'effet qui l'a créé.
pub fn gadget(kind: Option<u64>, ability: Option<u64>) -> Option<Move> {
    let by_kind = kind.and_then(|kind| STEPS.gadgets.get(&kind));
    by_kind.or_else(|| STEPS.abilities.get(&ability?)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_attacks_seen_in_game() {
        assert_eq!(event(2152758737), Some(Move::Normal(1)));
        assert_eq!(event(2152758739), Some(Move::Normal(3)));
        let skirk = hash("Avatar_SkirkNew_NormalAttack");
        let string = [65603, 65619, 65627, 32867, 65643, 32883, 65683];
        let steps = string.map(|place| ability(skirk, place));
        assert_eq!(steps, [1, 2, 3, 3, 4, 4, 5].map(|n| Some(Move::Normal(n))));
        // Yae : projectile de son deuxième coup.
        assert_eq!(gadget(Some(41058002), None), Some(Move::Normal(2)));
        let charged = hash("Avatar_SkirkNew_ExtraAttack");
        assert_eq!(gadget(None, Some(charged)), Some(Move::Charged));
        assert_eq!(gadget(None, Some(hash("Avatar_Yae_ElementalArt"))), None);
    }
}
