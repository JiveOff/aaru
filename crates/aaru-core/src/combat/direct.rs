//! Which attacks of a character count as a Lunar or Stellar reaction.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::combat::origins::hash;
use crate::combat::reactions::Reaction;

#[derive(Deserialize)]
struct File {
    abilities: HashMap<String, HashMap<u64, String>>,
    gadgets: HashMap<u64, HashMap<u64, String>>,
}

type Places = HashMap<(u64, u64), Reaction>;

/// By ability and by gadget.
static DIRECT: LazyLock<[Places; 2]> = LazyLock::new(|| {
    let file: File = serde_json::from_str(include_str!("../../../../data/direct.json"))
        .expect("data/direct.json");
    let named = |places: HashMap<u64, String>| {
        places.into_iter().map(|(place, key)| {
            let reaction = Reaction::from_key(&key);
            (place, reaction.expect("reaction in data/direct.json"))
        })
    };
    let abilities = file.abilities.into_iter().flat_map(|(name, places)| {
        let ability = hash(&name);
        named(places).map(move |(place, reaction)| ((ability, place), reaction))
    });
    let gadgets = file.gadgets.into_iter().flat_map(|(gadget, places)| {
        named(places).map(move |(place, reaction)| ((gadget, place), reaction))
    });
    [abilities.collect(), gadgets.collect()]
});

/// `place` is the action of the ability that dealt the hit, or of the object's own ability
/// when the game does not name it.
pub fn reaction(ability: Option<u64>, gadget: Option<u64>, place: u64) -> Option<Reaction> {
    let [abilities, gadgets] = &*DIRECT;
    match ability {
        Some(ability) => abilities.get(&(ability, place)),
        None => gadgets.get(&(gadget?, place)),
    }
    .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places seen in real fights, with the amounts that go with them.
    #[test]
    fn tells_apart_the_hits_of_one_ability() {
        let named = |name: &str, place| reaction(Some(hash(name)), None, place);
        let lauma = "Avatar_Lauma_ElementalArt_Hold";
        assert_eq!(named(lauma, 66075), None);
        assert_eq!(named(lauma, 131611), Some(Reaction::LunarBloom));
        assert_eq!(named(lauma, 262683), Some(Reaction::LunarBloom));
        let ineffa = "Avatar_Ineffa_ElementalArt_Relay_MoveController";
        assert_eq!(named(ineffa, 68147), None);
        assert_eq!(named(ineffa, 98819), Some(Reaction::LunarCharged));
        let flins = "Avatar_Flins_ElementalBurst_Attack";
        assert_eq!(named(flins, 163867), Some(Reaction::LunarCharged));
        let odette = "Avatar_Odette_ElementalArt";
        assert_eq!(named(odette, 65739), None);
        assert_eq!(named(odette, 229515), Some(Reaction::StellarConduct));
        // Two of its steps are missing from the public data.
        let held = "Avatar_Anastasya_ElementalArt_Hold";
        assert_eq!(named(held, 32923), None);
        assert_eq!(named(held, 131259), Some(Reaction::StellarConduct));
        let blast = "Avatar_Odette_Constellation_1";
        assert_eq!(named(blast, 131083), Some(Reaction::StellarConduct));
        // Objects without a name: Nefer's shadows, Columbina's moon and its shots.
        let object = |gadget, place| reaction(None, Some(gadget), place);
        assert_eq!(object(41122004, 32795), Some(Reaction::LunarBloom));
        assert_eq!(object(41125002, 68107), Some(Reaction::LunarCharged));
        assert_eq!(object(41125003, 1041), Some(Reaction::LunarBloom));
        assert_eq!(object(41125003, 529), None);
    }
}
