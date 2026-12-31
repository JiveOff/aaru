//! What the game says of the characters and of the bag.

use std::collections::{BTreeMap, HashMap};

use auto_artifactarium::r#gen::protos;
use auto_artifactarium::r#gen::protos::AvatarInfo;
use auto_artifactarium::{
    GameCommand, matches_avatars_all_data_notify, matches_item_change_packet,
    matches_item_del_packet, matches_items_all_data_notify, matches_player_property_packet,
};
use protobuf::{Message as _, UnknownValueRef};

use super::Roster;
use super::character::{Character, talents};
use super::items::{Item, Stack};
use crate::account::materials;
use crate::protocol;
use crate::protocol::Command;
use crate::protocol::tree::{Message, Value};

/// Time given to the game to send the stats after a change.
const STATS_DELAY_MS: i64 = 3000;

/// Largest message searched for a change of the bag, to not go through everything.
const CHANGE_BYTES: usize = 16 * 1024;

/// Field of `AvatarInfo` that only lent characters and copies have.
pub(super) const TRIAL_INFO: u32 = 9;

/// In it, which lent character this is. Copies of the player's own have none.
const TRIAL_ID: u32 = 1;

impl Roster {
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
    pub(super) fn change(&mut self, id: u16, message: &[u8]) -> bool {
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

    fn lend(&mut self, avatars: &[AvatarInfo]) -> bool {
        let mut any = false;
        for info in avatars {
            let Some(character) = Character::lent(info) else {
                continue;
            };
            if is_copy(info) && self.character(character.avatar).is_some() {
                continue;
            }
            any = true;
            self.lent_items.extend(lent_items(info));
            self.lent.retain(|c| c.guid != character.guid);
            self.lent.push(character);
        }
        any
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

    pub(super) fn equip(&mut self, at: i64, message: Message) -> bool {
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

    pub(super) fn talent_set(&mut self, message: Message) -> bool {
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

    /// Only just after a change: in combat, buffs are added to it.
    pub(super) fn stats(&mut self, at: i64, message: Message) -> bool {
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

    pub(super) fn team(&mut self, message: Message) -> bool {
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

pub(super) fn wallet(command: &GameCommand) -> Option<BTreeMap<u64, u64>> {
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

/// The Miliastra Wonderland and the Stygian Onslaught play copies of the player's
/// characters, of the same type as lent ones.
fn is_copy(info: &AvatarInfo) -> bool {
    trial_info(info).is_some_and(|trial| trial.int(TRIAL_ID).unwrap_or(0) == 0)
}

/// A field that the library leaves aside.
fn trial_info(info: &AvatarInfo) -> Option<Message<'_>> {
    let mut unread = info.special_fields.unknown_fields().iter();
    unread.find_map(|(field, value)| match value {
        UnknownValueRef::LengthDelimited(bytes) if field == TRIAL_INFO => Message::new(bytes),
        _ => None,
    })
}

/// What a lent character wears: it is not in the bag, but in `trial_avatar_info`.
pub(super) fn lent_items(info: &AvatarInfo) -> Vec<(u64, Item)> {
    let entries = trial_info(info).into_iter().flat_map(Message::fields);
    let items = entries.filter_map(|(_, value)| match value {
        Value::Bytes(bytes) => protos::Item::parse_from_bytes(bytes).ok(),
        _ => None,
    });
    items
        .filter(|item| info.equip_guid_list.contains(&item.guid))
        .filter_map(|item| Some((item.guid, Item::new(item.item_id, item.detail?)?)))
        .collect()
}
