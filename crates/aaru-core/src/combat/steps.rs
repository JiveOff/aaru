//! Which hit of a string just came out: N1, N2… charged or plunging.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::combat::Move;
use crate::combat::origins::hash;

/// Number of a hit that nothing tells apart from the others of its string: it
/// is the one after the last.
pub const NEXT: u8 = 0;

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
        serde_json::from_str(include_str!("../../../../data/steps.json")).expect("data/steps.json");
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
        "N" => Move::Normal(NEXT),
        _ => {
            let number = name.strip_prefix('N').and_then(|n| n.parse().ok());
            Move::Normal(number.expect("hit in data/steps.json"))
        }
    }
}

/// Hit dealt by the weapon itself, named after its animation.
pub fn event(hash: u64) -> Option<Move> {
    STEPS.events.get(&hash).copied()
}

/// Hit dealt by one of the character's effects; `place` tells which step of it.
pub fn ability(hash: u64, place: u64) -> Option<Move> {
    // First 3 bits: 3 = a step, whose number follows on 6 bits.
    let modifier = (place & 7 == 3).then_some((place >> 3) & 63);
    modifier
        .and_then(|m| STEPS.modifiers.get(&(hash, m)))
        .or_else(|| STEPS.abilities.get(&hash))
        .copied()
}

/// Projectile fired: by its type, otherwise by the effect that created it.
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
        // Yae: projectile of her second hit.
        assert_eq!(gadget(Some(41058002), None), Some(Move::Normal(2)));
        let charged = hash("Avatar_SkirkNew_ExtraAttack");
        assert_eq!(gadget(None, Some(charged)), Some(Move::Charged));
        assert_eq!(gadget(None, Some(hash("Avatar_Yae_ElementalArt"))), None);
        // Xingqiu's rain swords fall while another character attacks.
        assert_eq!(ability(hash("Avatar_Xingqiu_Minazuki_Attack01"), 3), None);
    }

    #[test]
    fn recognizes_attacks_of_a_stance() {
        let normal = |n| Some(Move::Normal(n));
        // Xilonen on her skates: third to tenth step of the effect.
        let xilonen = hash("Avatar_Xilonen_NyxState_Attack");
        let string = [3, 5, 7, 10].map(|rank| ability(xilonen, 3 | rank << 3));
        assert_eq!(string, [1, 2, 3, 4].map(normal));
        let shot = |ability: &str| gadget(None, Some(hash(ability)));
        assert_eq!(
            shot("Avatar_Wanderer_ElementalArt_HoverAir_Shoot_2"),
            normal(2)
        );
        assert_eq!(shot("Avatar_Clorinde_ElementalArt_GunShot"), normal(NEXT));
        assert_eq!(shot("Avatar_Ganyu_ShootArrow_Aiming"), Some(Move::Charged));
        // Same bullets for Chasca's skill and burst.
        let chasca = Some(41104012);
        let skill = hash("Avatar_Chasca_MultiAimAttack_Shoot");
        assert_eq!(gadget(chasca, Some(skill)), Some(Move::Charged));
        let burst = hash("Bullet_Chasca_ElementalBurst_ChildBullet_Fire");
        assert_eq!(gadget(chasca, Some(burst)), None);
    }
}
