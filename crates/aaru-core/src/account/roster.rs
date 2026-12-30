//! Owned characters and their gear, received at login.

mod character;
mod items;
mod packets;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

pub use self::character::{
    ATTACK, BASE_ATTACK, BASE_DEFENSE, BASE_HP, CRIT_DAMAGE, CRIT_RATE, Character, DAMAGE_BONUSES,
    DEFENSE, ELEMENTAL_MASTERY, ENERGY_RECHARGE, HEALING, MAX_HP, Sort, first_depot,
};
use self::items::Stack;
pub use self::items::{Artifact, Item, Owned, Standing, Weapon};
pub use self::packets::has_wallet;
use crate::account::gear;
use crate::combat::Element;
use crate::protocol;
use crate::protocol::tree::Message;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Roster {
    pub characters: Vec<Character>,
    /// Weapons and artifacts, equipped or not, by GUID.
    items: HashMap<u64, Item>,
    /// Everything else in the bag, by GUID too.
    #[serde(default)]
    stacks: HashMap<u64, Stack>,
    /// Mora and the like, by item.
    #[serde(default)]
    wallet: BTreeMap<u64, u64>,
    /// Characters whose gear changed, and when.
    #[serde(skip)]
    changed: HashMap<u64, i64>,
    /// Characters lent by a quest, a domain or a trial event, and what they wear. Never
    /// saved, nor counted with the player's.
    #[serde(skip)]
    lent: Vec<Character>,
    #[serde(skip)]
    lent_items: HashMap<u64, Item>,
    /// GUIDs of the team's characters.
    #[serde(skip)]
    team: Vec<u64>,
}

impl Roster {
    /// Takes from an earlier copy what the game has not sent again yet.
    pub fn complete(&mut self, saved: Self) {
        if self.characters.is_empty() {
            self.characters = saved.characters;
        }
        if self.items.is_empty() {
            self.items = saved.items;
            self.stacks = saved.stacks;
        }
        for (item, count) in saved.wallet {
            self.wallet.entry(item).or_insert(count);
        }
    }

    /// Whether these are this player's characters. The game seems to put the
    /// player's ID in the upper half of a GUID; if not, always false.
    pub fn is_of(&self, uid: u64) -> bool {
        self.characters.iter().any(|c| c.guid >> 32 == uid)
    }

    /// Whether both have a character in common, the very same one.
    pub fn overlaps(&self, other: &Self) -> bool {
        let known = |guid| guid != 0 && other.characters.iter().any(|c| c.guid == guid);
        self.characters.iter().any(|c| known(c.guid))
    }

    /// The lent characters of the current team.
    pub fn lent(&self) -> impl Iterator<Item = &Character> {
        self.lent.iter().filter(|c| self.team.contains(&c.guid))
    }

    /// In the gear kept with a fight: who was lent.
    pub fn lent_avatars(&self) -> impl Iterator<Item = u64> + use<'_> {
        self.characters.iter().filter(|c| c.lent).map(|c| c.avatar)
    }

    /// The one being played: lent if the team has it so, otherwise the player's.
    pub fn played(&self, avatar: u64) -> Option<&Character> {
        let lent = self.lent().find(|c| c.avatar == avatar);
        lent.or_else(|| self.character(avatar))
    }

    /// The element of any character, also of one that is not in the account.
    pub fn element(&self, avatar: u64) -> Option<Element> {
        match self.played(avatar) {
            Some(character) => character.element(),
            None => gear::depot(first_depot(avatar)).and_then(gear::Depot::element),
        }
    }

    /// The player unlocked a constellation. The levels it may add to a talent are only told
    /// at the next login.
    fn constellation(&mut self, message: Message) -> bool {
        let p = &protocol::current().constellation;
        let guid = message.int(p.avatar_guid).filter(|guid| *guid != 0);
        let (Some(guid), Some(talent)) = (guid, message.int(p.talent)) else {
            return false;
        };
        let Some(character) = self.characters.iter_mut().find(|c| c.guid == guid) else {
            return false;
        };
        let depot = gear::depot(character.depot);
        let rank = depot.and_then(|d| d.talents.iter().position(|t| *t == talent));
        let Some(rank) = rank.filter(|rank| *rank >= character.constellations) else {
            return false;
        };
        character.constellations = rank + 1;
        true
    }

    /// These characters and what they wear, nothing else.
    pub fn only(&self, avatars: &[u64]) -> Self {
        let played = avatars.iter().filter_map(|avatar| self.played(*avatar));
        let characters: Vec<Character> = played.cloned().collect();
        let worn = characters.iter().flat_map(|c| &c.equipped);
        let items = worn
            .filter_map(|guid| Some((*guid, self.item(*guid)?.clone())))
            .collect();
        Self {
            characters,
            items,
            ..Self::default()
        }
    }

    pub fn character(&self, avatar: u64) -> Option<&Character> {
        self.characters.iter().find(|c| c.avatar == avatar)
    }

    pub fn weapon<'a>(&'a self, character: &'a Character) -> Option<&'a Weapon> {
        self.equipped(character).find_map(|item| match item {
            Item::Weapon(weapon) => Some(weapon),
            Item::Artifact(_) => None,
        })
    }

    /// From flower to circlet.
    pub fn artifacts<'a>(&'a self, character: &'a Character) -> [Option<&'a Artifact>; 5] {
        let mut slots = [None; 5];
        for item in self.equipped(character) {
            if let Item::Artifact(artifact) = item
                && let Some(kind) = gear::artifact(artifact.id)
            {
                slots[kind.slot] = Some(artifact);
            }
        }
        slots
    }

    /// Sets worn with two pieces or more, and how many.
    pub fn sets(&self, character: &Character) -> Vec<(u64, usize)> {
        let mut sets: Vec<(u64, usize)> = Vec::new();
        for artifact in self.artifacts(character).into_iter().flatten() {
            let Some(kind) = gear::artifact(artifact.id) else {
                continue;
            };
            match sets.iter_mut().find(|(set, _)| *set == kind.set) {
                Some((_, count)) => *count += 1,
                None => sets.push((kind.set, 1)),
            }
        }
        sets.retain(|(_, count)| *count >= 2);
        sets.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        sets
    }

    /// The whole inventory, equipped or not, in any order.
    pub fn all_artifacts(&self) -> impl Iterator<Item = Owned<'_>> {
        let owners = self.owners();
        self.items
            .iter()
            .filter_map(move |(guid, item)| match item {
                Item::Artifact(artifact) => Some(Owned {
                    guid: *guid,
                    artifact,
                    owner: owners.get(guid).copied(),
                }),
                Item::Weapon(_) => None,
            })
    }

    /// The weapon in hand, by GUID.
    pub fn weapon_guid(&self, character: &Character) -> Option<u64> {
        let mut worn = character.equipped.iter().copied();
        worn.find(|guid| self.weapon_by_guid(*guid).is_some())
    }

    pub fn weapon_by_guid(&self, guid: u64) -> Option<&Weapon> {
        match self.items.get(&guid)? {
            Item::Weapon(weapon) => Some(weapon),
            Item::Artifact(_) => None,
        }
    }

    pub fn artifact_by_guid(&self, guid: u64) -> Option<&Artifact> {
        match self.items.get(&guid)? {
            Item::Artifact(artifact) => Some(artifact),
            Item::Weapon(_) => None,
        }
    }

    pub fn artifact_count(&self) -> usize {
        let artifact = |item: &&Item| matches!(item, Item::Artifact(_));
        self.items.values().filter(artifact).count()
    }

    pub fn all_weapons(&self) -> impl Iterator<Item = (&Weapon, Option<u64>)> {
        self.owned_weapons()
            .map(|(_, weapon, owner)| (weapon, owner))
    }

    /// The same, each with its GUID.
    pub fn owned_weapons(&self) -> impl Iterator<Item = (u64, &Weapon, Option<u64>)> {
        let owners = self.owners();
        self.items
            .iter()
            .filter_map(move |(guid, item)| match item {
                Item::Weapon(weapon) => Some((*guid, weapon, owners.get(guid).copied())),
                Item::Artifact(_) => None,
            })
    }

    /// How many of each material, currencies left out.
    pub fn materials(&self) -> BTreeMap<u64, u64> {
        let mut materials = BTreeMap::new();
        for stack in self.stacks.values() {
            *materials.entry(stack.id).or_default() += stack.count;
        }
        materials
    }

    /// How many of this material.
    pub fn count_of(&self, material: u64) -> u64 {
        let stacks = self.stacks.values().filter(|stack| stack.id == material);
        stacks.map(|stack| stack.count).sum()
    }

    /// How much of a currency, such as `materials::MORA`. `None` until it is known.
    pub fn currency(&self, item: u64) -> Option<u64> {
        self.wallet.get(&item).copied()
    }

    /// Who wears what.
    fn owners(&self) -> HashMap<u64, u64> {
        self.characters
            .iter()
            .flat_map(|c| c.equipped.iter().map(|guid| (*guid, c.avatar)))
            .collect()
    }

    fn equipped<'a>(&'a self, character: &'a Character) -> impl Iterator<Item = &'a Item> {
        character
            .equipped
            .iter()
            .filter_map(|guid| self.item(*guid))
    }

    fn item(&self, guid: u64) -> Option<&Item> {
        self.items.get(&guid).or_else(|| self.lent_items.get(&guid))
    }
}
