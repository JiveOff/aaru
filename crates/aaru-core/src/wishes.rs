//! Wish history: what was drawn, kept on disk per account, and pity.

pub mod banners;
pub mod gifts;
mod history;
pub mod ledger;
pub mod ledger_files;
#[cfg(test)]
mod tests;
pub mod web_key;
pub mod wish_files;
pub mod wish_log;

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDateTime, TimeDelta, Timelike};
use serde::{Deserialize, Serialize};

pub use self::history::{History, Pull, Pulls, Radiance, number};
use crate::account::Realm;
use crate::protocol;
use crate::protocol::Command;
use crate::protocol::tree::{Message, Value};

/// The game's own record IDs have 19 digits. Records typed in by hand or
/// exported by some trackers have none: they get a smaller one.
const FIRST_REAL_ID: u64 = 1_000_000_000_000_000_000;

const FIRST_CHARACTER: u64 = 10_000_000;

/// Banners that share the same pity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Banner {
    Character,
    Weapon,
    Chronicled,
    Standard,
    Beginner,
}

impl Banner {
    pub const ALL: [Self; 5] = [
        Self::Character,
        Self::Weapon,
        Self::Chronicled,
        Self::Standard,
        Self::Beginner,
    ];

    /// `gacha_type` in the game's API and in the UIGF format.
    pub fn code(self) -> u16 {
        match self {
            Self::Character => 301,
            Self::Weapon => 302,
            Self::Chronicled => 500,
            Self::Standard => 200,
            Self::Beginner => 100,
        }
    }

    pub fn of(code: u16) -> Option<Self> {
        // The second character banner has its own code.
        let code = if code == 400 { 301 } else { code };
        Self::ALL.into_iter().find(|b| b.code() == code)
    }

    /// Wishes after which a 5-star is certain. `None` for the beginners'
    /// banner, which ends before.
    pub fn hard_pity(self) -> Option<u32> {
        match self {
            Self::Weapon => Some(80),
            Self::Beginner => None,
            _ => Some(90),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wish {
    pub id: u64,
    /// As given by the game, see `Banner::of`.
    pub gacha: u16,
    /// Server time, as the game shows it.
    pub time: NaiveDateTime,
    pub stars: u8,
    /// Character or weapon; 0 when Aaru does not know it.
    pub item: u64,
    /// Only for an unknown item.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Imported pity, when wishes made before are missing from the history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pity: Option<u32>,
    /// Seen when it was made. Its ID is made up until the game's own record
    /// takes its place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// For a 5-star seen when it was made: whether the game said that Capturing Radiance played.
    /// Kept to check what this field means, not shown yet. It is about all ten wishes of a
    /// ten-pull.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radiance: Option<bool>,
}

impl Wish {
    pub fn banner(&self) -> Option<Banner> {
        Banner::of(self.gacha)
    }

    /// Recorded by the game, not made up at import.
    pub fn is_real(&self) -> bool {
        self.id >= FIRST_REAL_ID
    }
}

/// Characters and weapons share one numbering, without overlap.
pub fn is_character(item: u64) -> bool {
    item >= FIRST_CHARACTER
}

/// The usual ID of an item found in a message of the game, where a character comes as an item:
/// 1074 for 10000074, and 4149 for 10000149, as 1100 to 1199 are constellations.
pub fn item_id(id: u64) -> u64 {
    match id {
        1002..1100 => id - 1000 + FIRST_CHARACTER,
        4100..5000 => id - 4000 + FIRST_CHARACTER,
        _ => id,
    }
}

/// Hours from UTC of the server an account plays on. No daylight saving.
pub fn timezone(uid: u64) -> i32 {
    match Realm::of(uid) {
        Some(Realm::America) => -5,
        Some(Realm::Europe) => 1,
        _ => 8,
    }
}

/// On the server's clock, from Unix milliseconds. To the second, as the game shows it.
pub(crate) fn server_time(at: i64, timezone: i32) -> Option<NaiveDateTime> {
    let time = DateTime::from_timestamp_millis(at)?.naive_utc();
    (time + TimeDelta::hours(timezone.into())).with_nanosecond(0)
}

/// Wishes just made by this account, if the message is their result. `at`: Unix
/// milliseconds. Nothing if one of the items is unknown to Aaru: the pity would
/// be wrong until the next reading.
pub fn made(at: i64, id: u16, message: &[u8], uid: u64) -> Vec<Wish> {
    let p = protocol::current();
    if p.identify(id) != Some(Command::Wish) {
        return Vec::new();
    }
    let read = || {
        let message = Message::new(message)?;
        let gacha = u16::try_from(message.int(p.wish.banner)?).ok()?;
        Banner::of(gacha)?;
        let time = server_time(at, timezone(uid))?;
        let radiance = message.int(p.wish.radiance) == Some(1);
        let mut wishes = message
            .messages(p.wish.entry)
            .map(|entry| {
                let id = entry.message(p.wish.item)?.int(p.wish.id)?;
                let item = item_id(id);
                let stars = wish_files::stars(item)?;
                Some(Wish {
                    id: 0,
                    gacha,
                    time,
                    stars,
                    item,
                    name: String::new(),
                    pity: None,
                    live: true,
                    radiance: (stars == 5).then_some(radiance),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        number(&mut wishes);
        Some(wishes)
    };
    read().unwrap_or_default()
}

/// The banners on offer, from the game's own list. No field number is needed: only the kind of
/// banner can be that of the characters for one entry and the standard one for another. Nothing
/// else is read, as the history's key is in there.
pub fn offered(list: Message) -> Option<Vec<Banner>> {
    let mut entries: BTreeMap<u32, Vec<Message>> = BTreeMap::new();
    for (field, value) in list.fields() {
        if let Value::Bytes(bytes) = value
            && let Some(entry) = Message::new(bytes)
        {
            entries.entry(field).or_default().push(entry);
        }
    }
    entries.values().find_map(|entries| {
        let fields = entries.first()?.fields().map(|(field, _)| field);
        fields.into_iter().find_map(|field| {
            let codes = entries.iter().filter_map(|entry| entry.int(field));
            let banners = codes.filter_map(|code| Banner::of(u16::try_from(code).ok()?));
            let banners: Vec<_> = banners.collect();
            let usual = [Banner::Character, Banner::Standard];
            usual.iter().all(|b| banners.contains(b)).then_some(banners)
        })
    })
}
