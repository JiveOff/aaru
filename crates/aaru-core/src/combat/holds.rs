//! Tells a held skill from a tapped one, from what follows the press.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::combat::origins::hash;

#[derive(Deserialize)]
struct File {
    releases: Vec<u64>,
    effects: HashMap<String, Vec<u64>>,
}

struct Holds {
    releases: Vec<u64>,
    /// Steps, by effect. Empty: any step.
    effects: HashMap<u64, Vec<u64>>,
}

static HOLDS: LazyLock<Holds> = LazyLock::new(|| {
    let file: File =
        toml::from_str(include_str!("../../../../data/holds.toml")).expect("data/holds.toml");
    let effects = file.effects.into_iter();
    Holds {
        releases: file.releases,
        effects: effects.map(|(name, steps)| (hash(&name), steps)).collect(),
    }
});

/// Whether only a held skill goes through this step of an effect.
pub fn proves(effect: u64, step: u64) -> bool {
    let steps = HOLDS.effects.get(&effect);
    steps.is_some_and(|steps| steps.is_empty() || steps.contains(&step))
}

/// The end of a held skill, which looks like another press.
pub fn is_release(skill: u64) -> bool {
    HOLDS.releases.contains(&skill)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_holds_seen_in_game() {
        let skirk = hash("Avatar_SkirkNew_ElementalArt_HoverAir");
        assert!(proves(skirk, 9));
        // Steps of a tap.
        assert!([2, 0, 12, 13].iter().all(|step| !proves(skirk, *step)));
        let yelan = hash("Avatar_Yelan_ElementalArt_Check");
        assert!(proves(yelan, 8));
        assert!([7, 10, 15, 17].iter().all(|step| !proves(yelan, *step)));
        assert!(proves(hash("Avatar_Nahida_ElementalArt_RayCast"), 3));
        assert!(!proves(hash("Avatar_Nahida_ElementalArt_Click"), 0));
        let mavuika = hash("Avatar_Mavuika_ElementalArt");
        assert!(proves(mavuika, 6) && proves(mavuika, 5));
        assert!(!proves(mavuika, 2));
        assert!(is_release(10609));
        assert!(!is_release(10607));
    }
}
