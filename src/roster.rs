//! Owned characters and their gear, received at login.

use std::collections::{BTreeMap, HashMap};

use auto_artifactarium::r#gen::protos::{AvatarInfo, equip, item};
use auto_artifactarium::{matches_avatars_all_data_notify, matches_items_all_data_notify};
use serde::{Deserialize, Serialize};

use crate::combat::Element;
use crate::gear;
use crate::protocol::{self, Command};
use crate::tree::Message;

/// Time given to the game to send the stats after a change.
const STATS_DELAY_MS: i64 = 3000;

const LEVEL: u32 = 4001;
const ASCENSION: u32 = 1002;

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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Roster {
    pub characters: Vec<Character>,
    /// Weapons and artifacts, equipped or not, by GUID.
    items: HashMap<u64, Item>,
    /// Characters whose gear changed, and when.
    #[serde(skip)]
    changed: HashMap<u64, i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub avatar: u64,
    #[serde(default)]
    guid: u64,
    pub level: u32,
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
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Weapon(Weapon),
    Artifact(Artifact),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub id: u64,
    pub level: u32,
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
                true
            }
            Some(Command::Items) => {
                let Some(items) = matches_items_all_data_notify(message) else {
                    return false;
                };
                let items: HashMap<u64, Item> = items
                    .into_iter()
                    .filter_map(|i| Some((i.guid, Item::new(i.item_id, i.detail?)?)))
                    .collect();
                if items.is_empty() {
                    return false;
                }
                self.items = items;
                true
            }
            Some(Command::Team) => Message::new(message).is_some_and(|m| self.team(m)),
            Some(Command::Equip) => Message::new(message).is_some_and(|m| self.equip(at, m)),
            Some(Command::Stats) => Message::new(message).is_some_and(|m| self.stats(at, m)),
            _ => false,
        }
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
        let mut changed = false;
        for entity in message
            .messages(p.team.member)
            .filter_map(|m| m.message(p.team.entity))
        {
            let Some(avatar) = entity.message(p.entity.avatar) else {
                continue;
            };
            let id = avatar.int(p.entity.avatar_id);
            let Some(character) = self.characters.iter_mut().find(|c| Some(c.avatar) == id) else {
                continue;
            };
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
        let kept = self.characters.iter();
        let characters: Vec<Character> = kept
            .filter(|c| avatars.contains(&c.avatar))
            .cloned()
            .collect();
        let worn = characters.iter().flat_map(|c| &c.equipped);
        let items = worn
            .filter_map(|guid| Some((*guid, self.items.get(guid)?.clone())))
            .collect();
        Self {
            characters,
            items,
            changed: HashMap::new(),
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
        let owners = self.owners();
        self.items
            .iter()
            .filter_map(move |(guid, item)| match item {
                Item::Weapon(weapon) => Some((weapon, owners.get(guid).copied())),
                Item::Artifact(_) => None,
            })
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
            .filter_map(|guid| self.items.get(guid))
    }
}

impl Character {
    fn new(info: &AvatarInfo) -> Option<Self> {
        let avatar = u64::from(info.avatar_id);
        gear::avatar_stars(avatar)?;
        if gear::is_shooter(avatar) {
            return None;
        }
        // A trial character has no friendship level.
        let friendship = info.fetter_info.as_ref().map_or(0, |f| f.exp_level);
        if friendship == 0 {
            return None;
        }
        let prop = |id| {
            let value = info.prop_map.get(&id).map(|p| p.val);
            value.and_then(|v| u32::try_from(v).ok()).unwrap_or(0)
        };
        let depot = u64::from(info.skill_depot_id);
        let base_talents = gear::depot(depot).map_or([0; 3], |depot| {
            depot
                .skills
                .map(|skill| info.skill_level_map.get(&skill).copied().unwrap_or(1))
        });
        let talents = gear::depot(depot).map_or([0; 3], |depot| {
            std::array::from_fn(|i| {
                let extra = info.proud_skill_extra_level_map.get(&depot.groups[i]);
                base_talents[i] + extra.copied().unwrap_or(0)
            })
        });
        let mut equipped = info.equip_guid_list.clone();
        equipped.sort_unstable();
        Some(Self {
            avatar,
            guid: info.guid,
            level: prop(LEVEL).max(1),
            ascension: prop(ASCENSION),
            constellations: info.talent_id_list.len(),
            friendship,
            depot,
            talents,
            base_talents,
            stats: info.fight_prop_map.iter().map(|(k, v)| (*k, *v)).collect(),
            equipped,
        })
    }

    pub fn stat(&self, id: u32) -> f32 {
        self.stats.get(&id).copied().unwrap_or_default()
    }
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
                ascension: w.promote_level,
                refinement: w.affix_map.values().max().map_or(1, |r| r + 1),
                locked,
            }),
            equip::Detail::Reliquary(r) => Self::Artifact(Artifact {
                id,
                level: r.level,
                main: r.main_prop_id,
                subs: r.append_prop_id_list,
                locked,
            }),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use auto_artifactarium::r#gen::protos::AvatarFetterInfo;

    use super::*;

    const NEUVILLETTE: u32 = 10000087;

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
    fn a_trial_character_is_not_owned() {
        assert!(Character::new(&info(0)).is_none());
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
                locked: false,
            })
        };
        let weapon = Weapon {
            id: 14514,
            level: 90,
            ascension: 6,
            refinement: 1,
            locked: false,
        };
        let mut roster = Roster {
            characters: vec![Character::new(&info(10)).unwrap()],
            changed: HashMap::new(),
            items: HashMap::from([
                (1, Item::Weapon(weapon.clone())),
                (2, piece(15031, 4)),
                (3, piece(15031, 0)),
                (4, piece(15005, 2)),
                (5, piece(15031, 3)),
            ]),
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
    fn follows_a_changed_piece_right_away() {
        let p = protocol::current();
        let plume = |id| {
            Item::Artifact(Artifact {
                id,
                level: 21,
                main: 0,
                subs: Vec::new(),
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
            changed: HashMap::new(),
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
}
