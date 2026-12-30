//! Owned characters and their gear, received at login.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use auto_artifactarium::r#gen::protos::{self, AvatarInfo, equip, item};
use auto_artifactarium::{
    GameCommand, matches_avatars_all_data_notify, matches_item_change_packet,
    matches_item_del_packet, matches_items_all_data_notify, matches_player_property_packet,
};
use protobuf::{Message as _, UnknownValueRef};
use serde::{Deserialize, Serialize};

use crate::account::gear::{self, Stat};
use crate::account::materials;
use crate::combat::Element;
use crate::protocol::tree::{Message, Value};
use crate::protocol::{self, Command};

/// Time given to the game to send the stats after a change.
const STATS_DELAY_MS: i64 = 3000;

/// Largest message searched for a change of the bag, to not go through everything.
const CHANGE_BYTES: usize = 16 * 1024;

const EXPERIENCE: u32 = 1001;
const ASCENSION: u32 = 1002;
const LEVEL: u32 = 4001;
/// To not take any number for one of these.
const HIGHEST_LEVEL: u64 = 100;
const HIGHEST_ASCENSION: u64 = 8;
/// Without constellations.
const HIGHEST_TALENT: u64 = 10;

/// The character's final stats, in `Character::stats`.
pub const BASE_HP: u32 = 1;
pub const BASE_ATTACK: u32 = 4;
pub const BASE_DEFENSE: u32 = 7;
pub const MAX_HP: u32 = 2000;
pub const ATTACK: u32 = 2001;
pub const DEFENSE: u32 = 2002;
pub const CRIT_RATE: u32 = 20;
pub const CRIT_DAMAGE: u32 = 22;
pub const ENERGY_RECHARGE: u32 = 23;
pub const HEALING: u32 = 26;
pub const ELEMENTAL_MASTERY: u32 = 28;
/// Damage bonus per element.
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
const OWNED: u32 = 1;

/// Field of `AvatarInfo` that only lent characters have.
const TRIAL_INFO: u32 = 9;

const FIRST_AVATAR: u64 = 10000000;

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

/// What a list of characters is sorted by.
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
    equipped: Vec<u64>,
    /// Lent by the game, not the player's. Only kept with a fight.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lent: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Weapon(Weapon),
    Artifact(Artifact),
}

/// So many of the same material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Stack {
    id: u64,
    count: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub id: u64,
    pub level: u32,
    /// Since that level.
    #[serde(default)]
    pub experience: u32,
    pub ascension: u32,
    /// 1 to 5.
    pub refinement: u32,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub id: u64,
    /// 1 for a fresh artifact, 21 for a "+20".
    pub level: u32,
    pub main: u32,
    pub subs: Vec<u32>,
    /// Shown greyed out by the game until the artifact is leveled up: counts for nothing.
    #[serde(default)]
    pub inactive_subs: Vec<u32>,
    #[serde(default)]
    pub locked: bool,
}

/// An artifact from the inventory and the character wearing it.
#[derive(Clone, Copy, Debug)]
pub struct Owned<'a> {
    pub guid: u64,
    pub artifact: &'a Artifact,
    pub owner: Option<u64>,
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

    /// True if the characters or their gear changed.
    pub fn command(&mut self, at: i64, id: u16, message: &[u8]) -> bool {
        match protocol::current().identify(id) {
            Some(Command::Avatars) => {
                let Some(avatars) = matches_avatars_all_data_notify(message) else {
                    return false;
                };
                self.characters = avatars.iter().filter_map(Character::new).collect();
                self.lend(&avatars);
                true
            }
            Some(Command::Items) => {
                let Some(items) = matches_items_all_data_notify(message) else {
                    return false;
                };
                let stacks = items.iter().filter_map(|i| Some((i.guid, Stack::new(i)?)));
                let stacks = stacks.filter(|(guid, _)| *guid != 0).collect();
                let items: HashMap<u64, Item> = items
                    .into_iter()
                    .filter_map(|i| Some((i.guid, Item::new(i.item_id, i.detail?)?)))
                    .collect();
                if items.is_empty() {
                    return false;
                }
                self.items = items;
                self.stacks = stacks;
                true
            }
            Some(Command::Team) => Message::new(message).is_some_and(|m| self.team(m)),
            Some(Command::Equip) => Message::new(message).is_some_and(|m| self.equip(at, m)),
            Some(Command::TalentSet) => Message::new(message).is_some_and(|m| self.talent_set(m)),
            Some(Command::Constellation) => {
                Message::new(message).is_some_and(|m| self.constellation(m))
            }
            Some(Command::Stats) => Message::new(message).is_some_and(|m| self.stats(at, m)),
            Some(_) => false,
            None => self.change(id, message),
        }
    }

    /// Something won, spent or raised since login. The library tells these messages
    /// from their shape, so that their numbers are not needed.
    fn change(&mut self, id: u16, message: &[u8]) -> bool {
        let Some(command) = unnamed(id, message) else {
            return false;
        };
        if let Some(wallet) = wallet(&command) {
            let before = self.wallet.clone();
            self.wallet.extend(wallet);
            return self.wallet != before;
        }
        // Several messages look alike: only this player's items count.
        let Some(uid) = self.characters.first().map(|c| c.guid >> 32) else {
            return false;
        };
        if let Some(avatars) = matches_avatars_all_data_notify(message) {
            return self.join(uid, &avatars);
        }
        // The library sets apart the lists of ten items or more.
        let items =
            matches_item_change_packet(&command).or_else(|| matches_items_all_data_notify(message));
        if let Some(items) = items {
            let mut changed = false;
            for item in items.into_iter().filter(|i| i.guid >> 32 == uid) {
                if let Some(stack) = Stack::new(&item) {
                    changed |= match stack.count {
                        0 => self.stacks.remove(&item.guid).is_some(),
                        _ => self.stacks.insert(item.guid, stack) != Some(stack),
                    };
                } else if let Some(new) = item.detail.and_then(|d| Item::new(item.item_id, d)) {
                    changed |= self.items.get(&item.guid) != Some(&new);
                    self.items.insert(item.guid, new);
                }
            }
            return changed;
        }
        if Message::new(message).is_some_and(|message| self.raise(message)) {
            return true;
        }
        let mut changed = false;
        for guid in matches_item_del_packet(&command).unwrap_or_default() {
            changed |= self.stacks.remove(&guid).is_some() | self.items.remove(&guid).is_some();
        }
        changed
    }

    /// Characters obtained since login, sent the way they are at login. Those already
    /// known are left alone: their stats may include the buffs of a fight.
    fn join(&mut self, uid: u64, avatars: &[AvatarInfo]) -> bool {
        let before = self.characters.len();
        for info in avatars.iter().filter(|info| info.guid >> 32 == uid) {
            if self.character(info.avatar_id.into()).is_none() {
                self.characters.extend(Character::new(info));
            }
        }
        self.lend(avatars) | (self.characters.len() != before)
    }

    /// Keeps those that are lent, apart from the player's. True if there are any.
    fn lend(&mut self, avatars: &[AvatarInfo]) -> bool {
        let mut any = false;
        for info in avatars {
            let Some(character) = Character::lent(info) else {
                continue;
            };
            any = true;
            self.lent_items.extend(lent_items(info));
            self.lent.retain(|c| c.guid != character.guid);
            self.lent.push(character);
        }
        any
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

    /// A character or one of their talents raised: the only messages with both their
    /// GUID and these numbers.
    fn raise(&mut self, message: Message) -> bool {
        let numbers: Vec<u64> = message
            .fields()
            .filter_map(|(_, value)| match value {
                Value::Varint(value) => Some(value),
                _ => None,
            })
            .collect();
        let raised = |c: &&mut Character| c.guid != 0 && numbers.contains(&c.guid);
        let Some(character) = self.characters.iter_mut().find(raised) else {
            return false;
        };
        let before = character.clone();
        character.set_properties(message);
        character.raise_talent(&numbers);
        *character != before
    }

    fn equip(&mut self, at: i64, message: Message) -> bool {
        let p = protocol::current();
        let (Some(guid), Some(slot)) =
            (message.int(p.equip.avatar_guid), message.int(p.equip.slot))
        else {
            return false;
        };
        let item = message.int(p.equip.item_guid).filter(|item| *item != 0);
        let Some(index) = self.characters.iter().position(|c| c.guid == guid) else {
            return false;
        };
        // The game repeats everyone's weapon when entering a domain.
        if item.is_some_and(|i| {
            self.characters[index].equipped.contains(&i) || !self.items.contains_key(&i)
        }) {
            return false;
        }
        if let Some(item) = item {
            // Taken from another character.
            for character in &mut self.characters {
                character.equipped.retain(|i| *i != item);
            }
        }
        let equipped = &mut self.characters[index].equipped;
        equipped.retain(|i| self.items.get(i).and_then(Item::slot) != Some(slot));
        equipped.extend(item);
        equipped.sort_unstable();
        self.changed.insert(guid, at);
        true
    }

    /// The Traveler resonated with another element.
    fn talent_set(&mut self, message: Message) -> bool {
        let p = &protocol::current().talent_set;
        let guid = message.int(p.avatar_guid).filter(|guid| *guid != 0);
        let (Some(guid), Some(depot)) = (guid, message.int(p.id)) else {
            return false;
        };
        let Some(character) = self.characters.iter_mut().find(|c| c.guid == guid) else {
            return false;
        };
        let before = character.clone();
        let find = |map, key: u32| {
            let mut entries = message.messages(map);
            let entry = entries.find(|e| e.int(p.key) == Some(key.into()))?;
            u32::try_from(entry.int(p.value)?).ok()
        };
        character.depot = depot;
        (character.base_talents, character.talents) = talents(
            depot,
            |skill| find(p.level, skill),
            |group| find(p.extra_level, group),
        );
        character.constellations = message.ints(p.constellation).len();
        *character != before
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

    /// Only just after a change: in combat, buffs are added to it.
    fn stats(&mut self, at: i64, message: Message) -> bool {
        let p = protocol::current();
        let guid = message.int(p.stats.avatar_guid).unwrap_or_default();
        let recent = self
            .changed
            .get(&guid)
            .is_some_and(|changed| at - changed <= STATS_DELAY_MS);
        let Some(character) = self
            .characters
            .iter_mut()
            .find(|c| recent && c.guid == guid)
        else {
            return false;
        };
        for entry in message.messages(p.stats.entry) {
            if let Some(id) = entry.int(p.stats.id).and_then(|id| u32::try_from(id).ok()) {
                // A zero value may be omitted.
                let value = entry.float(p.stats.value).unwrap_or_default();
                character.stats.insert(id, value);
            }
        }
        true
    }

    /// The team is sent again with its current gear.
    fn team(&mut self, message: Message) -> bool {
        let p = protocol::current();
        let members = message.messages(p.team.member);
        let team: Vec<u64> = members
            .filter_map(|member| member.int(p.team.avatar_guid))
            .collect();
        // Only shows with lent characters, before or after.
        let lent = self.lent().count();
        self.team = team;
        let mut changed = lent != self.lent().count();
        for member in message.messages(p.team.member) {
            let Some(entity) = member.message(p.team.entity) else {
                continue;
            };
            let Some(avatar) = entity.message(p.entity.avatar) else {
                continue;
            };
            let id = avatar.int(p.entity.avatar_id);
            let Some(character) = self.characters.iter_mut().find(|c| Some(c.avatar) == id) else {
                continue;
            };
            // The same one, lent to the player or played by someone else.
            let guid = member.int(p.team.avatar_guid);
            if character.guid != 0 && guid.is_some_and(|guid| guid != character.guid) {
                continue;
            }
            let weapon = avatar
                .message(p.entity.weapon)
                .and_then(|w| w.int(p.entity.weapon_guid));
            let artifacts = avatar
                .messages(p.entity.artifact)
                .filter_map(|a| a.int(p.entity.artifact_guid));
            let mut equipped: Vec<u64> = weapon.into_iter().chain(artifacts).collect();
            equipped.sort_unstable();
            // An item obtained since login is not in the known inventory:
            // better to keep the old gear than a gap.
            if weapon.is_none()
                || (equipped == character.equipped && !self.changed.contains_key(&character.guid))
                || !equipped.iter().all(|guid| self.items.contains_key(guid))
            {
                continue;
            }
            character.equipped = equipped;
            self.changed.remove(&character.guid);
            for prop in entity.messages(p.entity.prop) {
                if let (Some(id), Some(value)) = (prop.int(p.prop.id), prop.float(p.prop.value))
                    && let Ok(id) = u32::try_from(id)
                {
                    character.stats.insert(id, value);
                }
            }
            changed = true;
        }
        changed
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

/// A message Aaru has no number for, the way the library wants it.
fn unnamed(id: u16, message: &[u8]) -> Option<GameCommand> {
    if message.len() > CHANGE_BYTES || protocol::current().identify(id).is_some() {
        return None;
    }
    Some(GameCommand {
        command_id: id,
        header_len: 0,
        data_len: u32::try_from(message.len()).ok()?,
        proto_header: Vec::new(),
        proto_data: message.to_vec(),
    })
}

fn wallet(command: &GameCommand) -> Option<BTreeMap<u64, u64>> {
    let properties = matches_player_property_packet(command)?;
    let known = materials::CURRENCIES.into_iter();
    let wallet: BTreeMap<u64, u64> = known
        .filter_map(|(property, item)| Some((item, *properties.get(&property)?)))
        .collect();
    (!wallet.is_empty()).then_some(wallet)
}

/// Whether this message holds the player's currencies. At login, they may come before
/// the characters.
pub fn has_wallet(id: u16, message: &[u8]) -> bool {
    unnamed(id, message).is_some_and(|command| wallet(&command).is_some())
}

/// Levels of the three talents of a set, without the bonus of the constellations, then
/// with it.
fn talents(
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

impl Stack {
    /// `None` for a weapon or an artifact.
    fn new(item: &protos::Item) -> Option<Self> {
        let Some(item::Detail::Material(material)) = &item.detail else {
            return None;
        };
        Some(Self {
            id: u64::from(item.item_id),
            count: u64::from(material.count),
        })
    }
}

/// What a lent character wears: it is not in the bag, but in `trial_avatar_info`, a field
/// that the library leaves aside.
fn lent_items(info: &AvatarInfo) -> Vec<(u64, Item)> {
    let unread = info.special_fields.unknown_fields().iter();
    let trial = unread.filter_map(|(field, value)| match value {
        UnknownValueRef::LengthDelimited(bytes) if field == TRIAL_INFO => Message::new(bytes),
        _ => None,
    });
    let entries = trial.flat_map(Message::fields);
    let items = entries.filter_map(|(_, value)| match value {
        Value::Bytes(bytes) => protos::Item::parse_from_bytes(bytes).ok(),
        _ => None,
    });
    items
        .filter(|item| info.equip_guid_list.contains(&item.guid))
        .filter_map(|item| Some((item.guid, Item::new(item.item_id, item.detail?)?)))
        .collect()
}

/// Talent set of every character but the Traveler, who has one per element.
pub fn first_depot(avatar: u64) -> u64 {
    avatar.saturating_sub(FIRST_AVATAR) * 100 + 1
}

impl Character {
    fn new(info: &AvatarInfo) -> Option<Self> {
        // Lent by a quest, a domain or a trial event: with a GUID of this player too, but
        // another type, and no friendship level. No type: its field may have moved.
        if !matches!(info.avatar_type, 0 | OWNED) {
            return None;
        }
        Self::read(info).filter(|c| c.friendship > 0)
    }

    /// Only one that is not the player's.
    fn lent(info: &AvatarInfo) -> Option<Self> {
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
            lent: false,
        })
    }

    /// Properties sent again, as a map.
    fn set_properties(&mut self, message: Message) {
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
    fn raise_talent(&mut self, numbers: &[u64]) {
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
            lent: false,
        }
    }

    /// `None` for an element nobody knows, such as a Traveler's who has none yet.
    pub fn element(&self) -> Option<Element> {
        gear::depot(self.depot).and_then(gear::Depot::element)
    }

    /// Sort key: the highest first, then the best and the newest.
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

impl Artifact {
    /// Inactive substats, each with the level shown in game that unlocks it: the next
    /// multiple of 4.
    pub fn inactive(&self) -> impl Iterator<Item = (gear::Sub, u32)> + use<> {
        let next = self.level.saturating_sub(1) / 4 + 1;
        let subs = gear::sub_stats(&self.inactive_subs).into_iter();
        subs.zip(next..).map(|(sub, step)| (sub, step * 4))
    }

    pub fn main_stat(&self) -> Option<Stat> {
        Some(self.main_value()?.0)
    }

    fn main_value(&self) -> Option<(Stat, f32)> {
        gear::main_stat(self.main, gear::artifact(self.id)?.stars, self.level)
    }

    /// How much of `stat` it has, and where: the order to sort by.
    pub fn standing(&self, stat: Stat) -> (Standing, f32) {
        if let Some((_, value)) = self.main_value().filter(|(main, _)| *main == stat) {
            return (Standing::Main, value);
        }
        let find = |ids: &[u32]| {
            let subs = gear::sub_stats(ids).into_iter();
            subs.filter(|sub| sub.stat == stat)
                .map(|sub| sub.value)
                .next()
        };
        if let Some(value) = find(&self.subs) {
            return (Standing::Active, value);
        }
        find(&self.inactive_subs).map_or((Standing::Absent, 0.), |v| (Standing::Inactive, v))
    }
}

/// Where an artifact has a stat, from the least to the most useful.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    Absent,
    /// A substat not unlocked yet.
    Inactive,
    Active,
    Main,
}

impl Item {
    /// Slot, numbered as in `equip.slot`.
    fn slot(&self) -> Option<u64> {
        match self {
            Self::Weapon(_) => Some(6),
            Self::Artifact(a) => Some(gear::artifact(a.id)?.slot as u64 + 1),
        }
    }

    fn new(id: u32, detail: item::Detail) -> Option<Self> {
        let item::Detail::Equip(equip) = detail else {
            return None;
        };
        let id = u64::from(id);
        let locked = equip.is_locked;
        Some(match equip.detail? {
            equip::Detail::Weapon(w) => Self::Weapon(Weapon {
                id,
                level: w.level,
                experience: w.exp,
                ascension: w.promote_level,
                refinement: w.affix_map.values().max().map_or(1, |r| r + 1),
                locked,
            }),
            equip::Detail::Reliquary(r) => Self::Artifact(Artifact {
                id,
                level: r.level,
                main: r.main_prop_id,
                subs: r.append_prop_id_list,
                inactive_subs: r.unactivated_prop_id_list,
                locked,
            }),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use auto_artifactarium::r#gen::protos::{AvatarFetterInfo, Equip, Reliquary};

    use super::*;

    const NEUVILLETTE: u32 = 10000087;

    /// Sands of the same set, all +0, as Antoine saw them: the Mastery ones were lost
    /// among those without any.
    #[test]
    fn a_main_stat_comes_before_the_same_substat() {
        let sands = |main, subs: &[u32], inactive: &[u32]| Artifact {
            id: 49553,
            level: 1,
            main,
            subs: subs.to_vec(),
            inactive_subs: inactive.to_vec(),
            locked: false,
        };
        let (mastery, recharge) = (10008, 10007);
        let standing = |a: Artifact| a.standing(Stat::ElementMastery);
        let main = standing(sands(mastery, &[], &[]));
        assert_eq!((main.0, main.1.round()), (Standing::Main, 28.));
        let active = standing(sands(recharge, &[501244], &[]));
        assert_eq!((active.0, active.1.round()), (Standing::Active, 23.));
        let inactive = standing(sands(recharge, &[], &[501244]));
        assert_eq!(inactive.0, Standing::Inactive);
        let absent = standing(sands(recharge, &[], &[]));
        assert_eq!(absent, (Standing::Absent, 0.));
        assert!(main > active && active > inactive && inactive > absent);
    }

    fn info(friendship: u32) -> AvatarInfo {
        let depot = gear::depot(8701).unwrap();
        let mut info = AvatarInfo {
            avatar_id: NEUVILLETTE,
            guid: 500,
            skill_depot_id: 8701,
            talent_id_list: vec![871, 872, 873],
            equip_guid_list: (1..=6).collect(),
            ..Default::default()
        };
        info.skill_level_map.insert(depot.skills[0], 10);
        info.skill_level_map.insert(depot.skills[1], 9);
        info.proud_skill_extra_level_map.insert(depot.groups[0], 3);
        info.fight_prop_map.insert(MAX_HP, 47533.0);
        info.fetter_info = Some(AvatarFetterInfo {
            exp_level: friendship,
            ..Default::default()
        })
        .into();
        info
    }

    #[test]
    fn reads_a_character_with_constellation_bonuses() {
        let c = Character::new(&info(10)).unwrap();
        assert_eq!((c.constellations, c.friendship), (3, 10));
        assert_eq!(c.talents, [13, 9, 1]);
        assert_eq!(c.base_talents, [10, 9, 1]);
        assert_eq!(c.stat(MAX_HP), 47533.0);
        assert_eq!(c.stat(ATTACK), 0.0);
    }

    #[test]
    fn sorts_characters() {
        // Yelan is newer than Ayato, whose ID is higher.
        let (amber, hu_tao, yelan, ayato) = (10000021, 10000046, 10000060, 10000066);
        let traveler = 10000005;
        let one = |avatar, level, friendship| Character {
            level,
            friendship,
            ..Character::newcomer(avatar)
        };
        let mut list = [
            one(traveler, 90, 1),
            one(ayato, 80, 10),
            one(amber, 90, 10),
            one(yelan, 80, 3),
            one(hu_tao, 90, 8),
        ];
        for (sort, expected) in [
            (Sort::Release, [yelan, ayato, hu_tao, amber, traveler]),
            (Sort::Level, [hu_tao, traveler, amber, yelan, ayato]),
            (Sort::Rarity, [hu_tao, traveler, yelan, ayato, amber]),
            (Sort::Friendship, [amber, ayato, hu_tao, yelan, traveler]),
        ] {
            list.sort_by_key(|c| c.sort_key(sort));
            assert_eq!(list.each_ref().map(|c| c.avatar), expected, "{sort:?}");
        }
    }

    #[test]
    fn adds_a_character_obtained_since_login() {
        use auto_artifactarium::r#gen::protos::PropValue;
        use protobuf::Message as _;

        const UNNAMED: u16 = 1;
        const AMBER: u32 = 10000021;
        let of = |uid: u64, friendship| {
            let mut info = AvatarInfo {
                avatar_id: AMBER,
                guid: uid << 32 | 9,
                equip_guid_list: vec![uid << 32 | 8],
                ..info(friendship)
            };
            let level = PropValue {
                type_: LEVEL,
                val: 1,
                ..Default::default()
            };
            info.prop_map.insert(LEVEL, level);
            info
        };
        let sent = |info: &AvatarInfo| {
            let info = info.write_to_bytes().unwrap();
            let length = [info.len() as u8 | 0x80, (info.len() >> 7) as u8];
            [int(5, 1), vec![11 << 3 | 2], length.to_vec(), info].concat()
        };
        let first = AvatarInfo {
            guid: 7 << 32 | 1,
            ..info(10)
        };
        let mut roster = Roster {
            characters: vec![Character::new(&first).unwrap()],
            ..Roster::default()
        };
        // Another player's, then one lent by a quest.
        assert!(!roster.command(0, UNNAMED, &sent(&of(8, 1))));
        assert!(!roster.command(0, UNNAMED, &sent(&of(7, 0))));
        assert_eq!(roster.characters.len(), 1);

        // As seen when Amber joined: her bow goes in the bag, then she comes.
        let bytes = |field: u8, content: Vec<u8>| {
            [vec![field << 3 | 2, content.len() as u8], content].concat()
        };
        let bow = bytes(6, bytes(2, int(1, 1)));
        let bow = [int(1, 15101), int(2, 7 << 32 | 8), bow].concat();
        let bow = [int(13, 1), bytes(14, bow)].concat();
        assert!(roster.command(0, UNNAMED, &bow));
        assert!(roster.command(0, UNNAMED, &sent(&of(7, 1))));
        assert!(!roster.command(0, UNNAMED, &sent(&of(7, 1))));
        assert_eq!(roster.characters.len(), 2);
        let amber = roster.character(AMBER.into()).unwrap();
        assert_eq!(amber.level, 1);
        assert_eq!(roster.weapon(amber).map(|w| w.id), Some(15101));
    }

    #[test]
    fn a_trial_character_is_not_owned() {
        assert!(Character::new(&info(0)).is_none());
        let of_type = |avatar_type| AvatarInfo {
            avatar_type,
            ..info(10)
        };
        assert!(Character::new(&of_type(OWNED)).is_some());
        assert!(Character::new(&of_type(3)).is_none());
    }

    /// A lent character has the ID of the player's own one, not its GUID.
    #[test]
    fn a_lent_character_does_not_dress_the_real_one() {
        let p = protocol::current();
        let weapon = Weapon {
            id: 15101,
            level: 90,
            experience: 0,
            ascension: 6,
            refinement: 1,
            locked: false,
        };
        let mut owner = Character::new(&info(10)).unwrap();
        owner.equipped = vec![1];
        let mut roster = Roster {
            characters: vec![owner],
            items: HashMap::from([(1, Item::Weapon(weapon.clone())), (2, Item::Weapon(weapon))]),
            ..Roster::default()
        };
        let team = |guid| {
            let nested = |field: u32, content: Vec<u8>| {
                let length = u8::try_from(content.len()).unwrap();
                [vec![(field << 3 | 2) as u8, length], content].concat()
            };
            let bow = nested(p.entity.weapon, int(p.entity.weapon_guid, 2));
            let avatar = [int(p.entity.avatar_id, NEUVILLETTE.into()), bow].concat();
            let entity = nested(p.team.entity, nested(p.entity.avatar, avatar));
            let member = [entity, int(p.team.avatar_guid, guid)].concat();
            nested(p.team.member, member)
        };
        assert!(!roster.command(0, p.team.command, &team(900)));
        assert_eq!(roster.characters[0].equipped, [1]);
        assert!(roster.command(0, p.team.command, &team(500)));
        assert_eq!(roster.characters[0].equipped, [2]);
    }

    /// As in a trial of Sandrone, on 2026-12-29: she comes, then the team has her.
    #[test]
    fn shows_a_lent_character_while_they_play() {
        const UNNAMED: u16 = 1;
        let p = protocol::current();
        let nested = |field: u32, content: Vec<u8>| {
            let length = [content.len() as u8 | 0x80, (content.len() >> 7) as u8];
            [vec![(field << 3 | 2) as u8], length.to_vec(), content].concat()
        };
        let mut trial = info(0);
        (trial.avatar_type, trial.guid) = (3, 7 << 32 | 90);
        trial.equip_guid_list = vec![7 << 32 | 91];
        let level = protos::PropValue {
            type_: LEVEL,
            val: 90,
            ..Default::default()
        };
        trial.prop_map.insert(LEVEL, level);
        let bow = nested(6, nested(2, [int(1, 90), int(3, 6)].concat()));
        let bow = [int(1, 15101), int(2, 7 << 32 | 91), bow].concat();
        let trial = [
            trial.write_to_bytes().unwrap(),
            nested(TRIAL_INFO, [int(1, 1133), nested(2, bow)].concat()),
        ];
        let arrival = [int(5, 1), nested(11, trial.concat())].concat();
        let team = |guid| {
            let avatar = nested(p.entity.avatar, int(p.entity.avatar_id, NEUVILLETTE.into()));
            let member = [nested(p.team.entity, avatar), int(p.team.avatar_guid, guid)];
            nested(p.team.member, member.concat())
        };
        let own = AvatarInfo {
            guid: 7 << 32 | 1,
            ..info(10)
        };
        let mut roster = Roster {
            characters: vec![Character::new(&own).unwrap()],
            ..Roster::default()
        };
        let before = serde_json::to_value(&roster).unwrap();
        let played = |roster: &Roster| roster.played(NEUVILLETTE.into()).unwrap().guid;

        assert!(roster.command(0, UNNAMED, &arrival));
        assert_eq!(roster.lent().count(), 0);
        assert!(roster.command(0, p.team.command, &team(7 << 32 | 90)));
        let lent = roster.lent().next().unwrap();
        assert_eq!((lent.level, lent.guid), (90, 7 << 32 | 90));
        assert_eq!(
            roster.weapon(lent).map(|w| (w.id, w.level)),
            Some((15101, 90))
        );
        assert_eq!(played(&roster), 7 << 32 | 90);
        // A fight keeps what was played, and reads it again.
        let fight = roster.only(&[NEUVILLETTE.into()]);
        let fight: Roster = serde_json::from_value(serde_json::to_value(&fight).unwrap()).unwrap();
        assert_eq!(fight.lent_avatars().next(), Some(u64::from(NEUVILLETTE)));
        assert!(fight.weapon(&fight.characters[0]).is_some());
        // Neither counted nor saved.
        assert_eq!(roster.characters.len(), 1);
        assert_eq!(roster.all_weapons().count(), 0);
        assert_eq!(serde_json::to_value(&roster).unwrap(), before);

        assert!(roster.command(0, p.team.command, &team(7 << 32 | 1)));
        assert_eq!((roster.lent().count(), played(&roster)), (0, 7 << 32 | 1));
    }

    #[test]
    fn the_shooter_mode_traveler_is_left_out() {
        let traveler = |avatar_id| AvatarInfo {
            avatar_id,
            ..info(10)
        };
        assert!(Character::new(&traveler(10000005)).is_some());
        assert!(Character::new(&traveler(10000134)).is_none());
        assert!(Character::new(&traveler(10000135)).is_none());
    }

    #[test]
    fn joins_equipment_and_counts_sets() {
        let p = protocol::current();
        let piece = |set, slot| {
            let id = (1..100_000)
                .find(|id| gear::artifact(*id).is_some_and(|a| (a.set, a.slot) == (set, slot)));
            Item::Artifact(Artifact {
                id: id.unwrap(),
                level: 21,
                main: 0,
                subs: Vec::new(),
                inactive_subs: Vec::new(),
                locked: false,
            })
        };
        let weapon = Weapon {
            id: 14514,
            level: 90,
            experience: 0,
            ascension: 6,
            refinement: 1,
            locked: false,
        };
        let mut roster = Roster {
            characters: vec![Character::new(&info(10)).unwrap()],
            items: HashMap::from([
                (1, Item::Weapon(weapon.clone())),
                (2, piece(15031, 4)),
                (3, piece(15031, 0)),
                (4, piece(15005, 2)),
                (5, piece(15031, 3)),
            ]),
            ..Roster::default()
        };
        let c = roster.character(NEUVILLETTE.into()).unwrap();
        assert_eq!(roster.weapon(c), Some(&weapon));
        let filled = roster.artifacts(c).map(|a| a.is_some());
        assert_eq!(filled, [true, false, true, true, true]);
        assert_eq!(roster.sets(c), [(15031, 3)]);
        assert_eq!(
            (roster.artifact_count(), roster.all_weapons().count()),
            (4, 1)
        );
        assert!(
            roster
                .all_artifacts()
                .all(|a| a.owner == Some(NEUVILLETTE.into()))
        );
        // An unreadable message does not empty the list.
        assert!(!roster.command(0, p.avatars.command, &[0xff]));
        assert_eq!(roster.characters.len(), 1);
    }

    /// Integer field of a message, with one- or two-byte values.
    fn int(field: u32, value: u64) -> Vec<u8> {
        let varint = |mut v: u64| {
            let mut out = Vec::new();
            while v > 0x7f {
                out.push((v as u8) | 0x80);
                v >>= 7;
            }
            out.push(v as u8);
            out
        };
        [varint(u64::from(field << 3)), varint(value)].concat()
    }

    #[test]
    fn keeps_inactive_substats_apart() {
        // 5-star flower, "+0".
        let reliquary = equip::Detail::Reliquary(Reliquary {
            level: 1,
            append_prop_id_list: vec![501_221, 501_201],
            unactivated_prop_id_list: vec![501_231],
            ..Default::default()
        });
        let equip = Equip {
            is_locked: false,
            detail: Some(reliquary),
            ..Default::default()
        };
        let item = Item::new(23_684, item::Detail::Equip(equip));
        let Some(Item::Artifact(mut artifact)) = item else {
            panic!("not an artifact");
        };
        assert_eq!(artifact.subs, [501_221, 501_201]);
        let inactive = |a: &Artifact| a.inactive().map(|(s, at)| (s.stat, at)).collect::<Vec<_>>();
        let expected = gear::sub_stats(&[501_231])[0].stat;
        assert_eq!(inactive(&artifact), [(expected, 4)]);
        artifact.level = 4;
        assert_eq!(inactive(&artifact), [(expected, 4)]);
        // Data saved by an earlier version.
        let mut saved = serde_json::to_value(&artifact).unwrap();
        saved.as_object_mut().unwrap().remove("inactive_subs");
        let saved: Artifact = serde_json::from_value(saved).unwrap();
        assert!(saved.inactive_subs.is_empty());
    }

    #[test]
    fn follows_a_changed_piece_right_away() {
        let p = protocol::current();
        let plume = |id| {
            Item::Artifact(Artifact {
                id,
                level: 21,
                main: 0,
                subs: Vec::new(),
                inactive_subs: Vec::new(),
                locked: false,
            })
        };
        let mut plumes = (1..100_000).filter(|id| gear::artifact(*id).is_some_and(|a| a.slot == 1));
        let (old, new) = (plumes.next().unwrap(), plumes.next().unwrap());
        let mut owner = Character::new(&info(10)).unwrap();
        owner.equipped = vec![1];
        let mut other = owner.clone();
        (other.avatar, other.guid, other.equipped) = (1, 501, vec![2]);
        let mut roster = Roster {
            characters: vec![owner, other],
            items: HashMap::from([(1, plume(old)), (2, plume(new))]),
            ..Roster::default()
        };
        let shown = |r: &Roster, i: usize| r.artifacts(&r.characters[i])[1].map(|a| a.id);
        let equip = |item: &[u8]| {
            [
                int(p.equip.avatar_guid, 500),
                int(p.equip.slot, 2),
                item.to_vec(),
            ]
            .concat()
        };
        let mut entry = int(p.stats.id, MAX_HP.into());
        entry.push((p.stats.value << 3 | 5) as u8);
        entry.extend(40_000f32.to_le_bytes());
        let mut stats = int(p.stats.avatar_guid, 500);
        stats.push((p.stats.entry << 3 | 2) as u8);
        stats.push(entry.len() as u8);
        stats.extend(entry);

        // Without a recent change, these are combat buffs.
        assert!(!roster.command(0, p.stats.command, &stats));
        assert!(roster.command(1000, p.equip.command, &equip(&int(p.equip.item_guid, 2))));
        assert_eq!((shown(&roster, 0), shown(&roster, 1)), (Some(new), None));
        assert!(roster.command(1500, p.stats.command, &stats));
        assert_eq!(roster.characters[0].stat(MAX_HP), 40_000.0);
        assert!(!roster.command(60_000, p.stats.command, &stats));
        // Already worn, then removed.
        assert!(!roster.command(60_000, p.equip.command, &equip(&int(p.equip.item_guid, 2))));
        assert!(roster.command(60_000, p.equip.command, &equip(&[])));
        assert_eq!(shown(&roster, 0), None);
    }

    #[test]
    fn follows_the_bag() {
        use auto_artifactarium::r#gen::protos::{Equip, Item, Material, Weapon};
        use protobuf::Message as _;

        const UID: u64 = 700_000_000;
        // Wolfhook, and a sword.
        const HOOK: u32 = 100021;
        const SWORD: u32 = 11509;
        /// An ID that no known message has.
        const UNNAMED: u16 = 1;
        let guid = |n: u64| (UID << 32) + n;
        let stack = |n, item_id, count| Item {
            item_id,
            guid: guid(n),
            detail: Some(item::Detail::Material(Material {
                count,
                ..Default::default()
            })),
            ..Default::default()
        };
        let sword = |n, level| Item {
            item_id: SWORD,
            guid: guid(n),
            detail: Some(item::Detail::Equip(Equip {
                detail: Some(equip::Detail::Weapon(Weapon {
                    level,
                    ..Default::default()
                })),
                ..Default::default()
            })),
            ..Default::default()
        };
        // Items in field 6, and the kind of storage in field 1.
        let message = |items: &[Item]| {
            let mut out = int(1, 1);
            for item in items {
                let bytes = item.write_to_bytes().unwrap();
                out.push(6 << 3 | 2);
                out.push(bytes.len() as u8);
                out.extend(bytes);
            }
            out
        };
        let items = protocol::current().items.command;
        let mut owner = Character::new(&info(10)).unwrap();
        owner.guid = guid(1);
        let mut roster = Roster {
            characters: vec![owner],
            ..Default::default()
        };

        let mut all: Vec<Item> = (10..20).map(|n| stack(n, 112000 + n as u32, 5)).collect();
        all.extend([stack(20, HOOK, 7), sword(21, 1)]);
        assert!(roster.command(0, items, &message(&all)));
        let hooks = |r: &Roster| r.materials().get(&u64::from(HOOK)).copied();
        let levels = |r: &Roster| -> Vec<u32> { r.all_weapons().map(|(w, _)| w.level).collect() };
        assert_eq!((hooks(&roster), roster.materials().len()), (Some(7), 11));
        assert_eq!(roster.count_of(HOOK.into()), 7);

        // Picked up, then a weapon raised, then everything of a kind spent.
        assert!(roster.command(1, UNNAMED, &message(&[stack(20, HOOK, 8)])));
        assert!(!roster.command(1, UNNAMED, &message(&[stack(20, HOOK, 8)])));
        assert!(roster.command(2, UNNAMED, &message(&[sword(21, 20)])));
        assert_eq!((hooks(&roster), levels(&roster)), (Some(8), vec![20]));
        let varint = |v: u64| int(1, v)[1..].to_vec();
        let gone = |n: u64| {
            let list = varint(guid(n));
            [int(1, 1), vec![5 << 3 | 2, list.len() as u8], list].concat()
        };
        assert!(roster.command(3, UNNAMED, &gone(20)));
        assert!(!roster.command(3, UNNAMED, &gone(20)));
        assert_eq!(hooks(&roster), None);

        // Many things at once.
        let many: Vec<Item> = (10..20).map(|n| stack(n, 112000 + n as u32, 6)).collect();
        assert!(roster.command(4, UNNAMED, &message(&many)));
        assert_eq!(roster.materials().values().sum::<u64>(), 60);
        assert_eq!(levels(&roster), [20]);

        // Another player's item.
        let mut other = stack(20, HOOK, 9);
        other.guid += 1 << 32;
        assert!(!roster.command(4, UNNAMED, &message(&[other])));

        // An empty bag must survive an older file, and the other way round.
        let saved = serde_json::to_value(&roster).unwrap();
        assert_eq!(
            serde_json::from_value::<Roster>(saved.clone()).unwrap(),
            roster
        );
        let mut older = saved;
        older.as_object_mut().unwrap().remove("stacks");
        older.as_object_mut().unwrap().remove("wallet");
        assert!(
            serde_json::from_value::<Roster>(older)
                .unwrap()
                .materials()
                .is_empty()
        );
    }

    #[test]
    fn follows_levels_and_talents() {
        const UNNAMED: u16 = 1;
        let mut roster = Roster {
            characters: vec![Character::new(&info(10)).unwrap()],
            ..Roster::default()
        };
        let skills = gear::depot(8701).unwrap().skills;
        let entry = |key: u32, value: &[u8]| {
            let entry = [int(1, key.into()), value.to_vec()].concat();
            [vec![3 << 3 | 2, entry.len() as u8], entry].concat()
        };
        let level = |guid, level| {
            let map = [entry(LEVEL, &int(2, level)), entry(EXPERIENCE, &[])].concat();
            [int(7, guid), map, entry(ASCENSION, &int(2, 6))].concat()
        };
        roster.characters[0].experience = 40;
        assert!(roster.command(0, UNNAMED, &level(500, 81)));
        let c = &roster.characters[0];
        assert_eq!((c.level, c.ascension, c.experience), (81, 6, 0));
        // Nothing new, someone else's, nonsense.
        assert!(!roster.command(0, UNNAMED, &level(500, 81)));
        assert!(!roster.command(0, UNNAMED, &level(501, 85)));
        assert!(!roster.command(0, UNNAMED, &level(500, 4000)));

        // The skill from 9 to 10: request, answer, then the answer again.
        let request = [int(1, 500), int(2, skills[1].into()), int(3, 9)].concat();
        let answer = [request.clone(), int(4, 10)].concat();
        assert!(!roster.command(0, UNNAMED, &request));
        assert!(roster.command(0, UNNAMED, &answer));
        assert!(!roster.command(0, UNNAMED, &answer));
        let c = &roster.characters[0];
        assert_eq!((c.base_talents, c.talents), ([10, 10, 1], [13, 10, 1]));
    }

    #[test]
    fn follows_constellations() {
        let id = protocol::current().constellation.command;
        let mut roster = Roster {
            characters: vec![Character::new(&info(10)).unwrap()],
            ..Roster::default()
        };
        roster.characters[0].constellations = 1;
        let talents = &gear::depot(8701).unwrap().talents;
        assert_eq!(talents.len(), 6);
        let unlock = |guid, rank: usize| [int(7, guid), int(13, talents[rank])].concat();
        // Someone else's, one already known, then the next one, twice.
        assert!(!roster.command(0, id, &unlock(501, 1)));
        assert!(!roster.command(0, id, &unlock(500, 0)));
        assert!(roster.command(0, id, &unlock(500, 1)));
        assert!(!roster.command(0, id, &unlock(500, 1)));
        assert_eq!(roster.characters[0].constellations, 2);
    }

    #[test]
    fn follows_the_element_of_the_traveler() {
        let id = protocol::current().talent_set.command;
        let bytes = |field: u8, content: Vec<u8>| {
            [vec![field << 3 | 2, content.len() as u8], content].concat()
        };
        let entry = |field, key, value| bytes(field, [int(1, key), int(2, value)].concat());
        let change = |guid, rest: Vec<u8>| {
            let levels = [(10068, 1), (100_553, 6), (10067, 8)];
            let levels = levels.map(|(skill, level)| entry(1, skill, level)).concat();
            [levels, int(3, 9), int(6, 704), rest, int(13, guid)].concat()
        };
        let lumine = AvatarInfo {
            avatar_id: 10000007,
            skill_depot_id: 701,
            talent_id_list: Vec::new(),
            ..info(1)
        };
        let mut roster = Roster {
            characters: vec![Character::new(&lumine).unwrap()],
            ..Roster::default()
        };
        assert!(gear::depot(roster.characters[0].depot).is_none());

        // Someone else's, then the player's, then the same again.
        assert!(!roster.command(0, id, &change(501, Vec::new())));
        assert!(roster.command(0, id, &change(500, Vec::new())));
        assert!(!roster.command(0, id, &change(500, Vec::new())));
        let c = &roster.characters[0];
        let element = gear::depot(c.depot).and_then(gear::Depot::element);
        assert_eq!(element, Some(Element::Anemo));
        assert_eq!((c.base_talents, c.talents), ([6, 8, 1], [6, 8, 1]));
        assert_eq!(c.constellations, 0);

        // With constellations, one of which raises the burst.
        let raised = [entry(4, 739, 3), bytes(11, vec![71, 72, 73])].concat();
        assert!(roster.command(0, id, &change(500, raised)));
        let c = &roster.characters[0];
        assert_eq!((c.base_talents, c.talents), ([6, 8, 1], [6, 8, 4]));
        assert_eq!(c.constellations, 3);
    }

    #[test]
    fn follows_mora() {
        use auto_artifactarium::r#gen::protos::{PropValue, prop_value};
        use protobuf::Message as _;

        // A map entry, as the game sends one after each change.
        let property = |id: u32, value: i64| {
            let value = PropValue {
                type_: id,
                val: value,
                value: Some(prop_value::Value::Ival(value)),
                ..Default::default()
            };
            let value = value.write_to_bytes().unwrap();
            let entry = [
                int(1, id.into()),
                vec![2 << 3 | 2, value.len() as u8],
                value,
            ]
            .concat();
            [vec![8 << 3 | 2, entry.len() as u8], entry].concat()
        };
        let mut roster = Roster::default();
        assert!(has_wallet(1, &property(10016, 1_234_567)));
        assert!(roster.command(0, 1, &property(10016, 1_234_567)));
        assert_eq!(roster.currency(materials::MORA), Some(1_234_567));
        assert_eq!(roster.currency(materials::PRIMOGEM), None);
        // Stamina, for example.
        assert!(!roster.command(0, 1, &property(10011, 24_000)));
        // Everything spent.
        assert!(roster.command(0, 1, &property(10016, 0)));
        assert_eq!(roster.currency(materials::MORA), Some(0));
    }
}
