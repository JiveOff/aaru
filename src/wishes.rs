//! Wish history: what was drawn, kept on disk per account, and pity.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta, Timelike};
use serde::{Deserialize, Serialize};

use crate::account::Realm;
use crate::banners::{self, Luck};
use crate::protocol::{self, Command};
use crate::tree::{Message, Value};
use crate::wish_files;

/// The game's own record IDs have 19 digits. Records typed in by hand or
/// exported by some trackers have none: they get a smaller one.
const FIRST_REAL_ID: u64 = 1_000_000_000_000_000_000;

/// Furthest apart a wish seen live and its record can be: the PC's clock may be
/// off, and the game waits for its server.
const SAME_WISH: TimeDelta = TimeDelta::minutes(5);

/// The result of a wish comes before its animation, whose end nothing tells: long enough for ten
/// wishes watched one by one, in milliseconds.
const ANIMATION_MS: i64 = 60_000;

/// In the game's messages, a character comes as an item: 1074 for 10000074.
const CHARACTER_ITEMS: std::ops::Range<u64> = 1002..2000;
const CHARACTER_ITEM: u64 = 10_000_000 - 1000;

/// When Capturing Radiance came, with version 5.0, on the server's clock.
const RADIANCE_START: NaiveDateTime = NaiveDate::from_ymd_opt(2024, 8, 28)
    .unwrap()
    .and_hms_opt(0, 0, 0)
    .unwrap();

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
    item >= 10_000_000
}

/// The usual ID of an item found in a message of the game.
pub fn item_id(id: u64) -> u64 {
    if CHARACTER_ITEMS.contains(&id) {
        id + CHARACTER_ITEM
    } else {
        id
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
        let mut wishes = message
            .messages(p.wish.entry)
            .map(|entry| {
                let id = entry.message(p.wish.item)?.int(p.wish.id)?;
                let item = item_id(id);
                Some(Wish {
                    id: 0,
                    gacha,
                    time,
                    stars: wish_files::stars(item)?,
                    item,
                    name: String::new(),
                    pity: None,
                    live: true,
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

/// One account's wishes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    pub timezone: i32,
    /// Oldest to newest.
    pub wishes: Vec<Wish>,
}

/// A wish and how many it took since the previous one as rare.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull<'a> {
    pub wish: &'a Wish,
    pub pity: u32,
    /// Only for a 5-star, when it can be told.
    pub luck: Option<Luck>,
}

/// Wishes of a banner, or of all of them, oldest to newest.
#[derive(Debug, Default)]
pub struct Pulls<'a> {
    pub all: Vec<Pull<'a>>,
    /// Wishes since the last 5-star and the last 4-star; 0 for all banners.
    pub since_five: u32,
    pub since_four: u32,
}

impl Pulls<'_> {
    pub fn count(&self, stars: u8) -> usize {
        self.all.iter().filter(|p| p.wish.stars == stars).count()
    }

    /// Wishes per 5-star.
    pub fn average(&self) -> Option<f32> {
        let count = self.count(5);
        let fives = self.all.iter().filter(|p| p.wish.stars == 5);
        let total: u32 = fives.map(|p| p.pity).sum();
        (count > 0).then_some(total as f32 / count as f32)
    }

    /// 5-stars won against the odds of the banner, and those that were at stake.
    pub fn odds(&self) -> (usize, usize) {
        let count = |luck| self.all.iter().filter(|p| p.luck == Some(luck)).count();
        let won = count(Luck::Won);
        (won, won + count(Luck::Lost))
    }
}

/// 50/50s lost in a row on the character banner. The game never tells this count: it is
/// worked out from the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radiance {
    pub losses: u32,
    /// There may be more: what came before cannot be told.
    pub at_least: bool,
}

impl Radiance {
    /// Losses in a row after which the next 50/50 is won, by the game's own rules
    /// (hoyolab.com/article/32168979).
    pub const CERTAIN: u32 = 3;

    pub fn is_certain(self) -> bool {
        self.losses == Self::CERTAIN
    }
}

impl History {
    /// `None` without a 5-star since the rule exists.
    pub fn radiance(&self) -> Option<Radiance> {
        let pulls = self.pulls(Banner::Character).all;
        let from_the_start = pulls.first()?.wish.time < RADIANCE_START;
        let mut radiance = Radiance {
            losses: 0,
            at_least: !from_the_start,
        };
        let mut fives = pulls
            .iter()
            .filter(|p| p.wish.stars == 5 && p.wish.time >= RADIANCE_START)
            .peekable();
        fives.peek()?;
        for pull in fives {
            radiance = match pull.luck {
                Some(Luck::Won) => Radiance {
                    losses: 0,
                    at_least: false,
                },
                // The count was wrong: it cannot be lost then.
                Some(Luck::Lost) if radiance.is_certain() => Radiance {
                    losses: 1,
                    at_least: true,
                },
                Some(Luck::Lost) => Radiance {
                    losses: radiance.losses + 1,
                    ..radiance
                },
                Some(Luck::Guaranteed) => radiance,
                None => Radiance {
                    losses: 0,
                    at_least: true,
                },
            };
        }
        // No more than the most there can be.
        radiance.at_least &= !radiance.is_certain();
        Some(radiance)
    }

    /// Without the wishes just made, while the game may still be playing their animation: the
    /// pity would tell what they give. Another wish, or the wish screen or a menu opened again,
    /// means that it is over. `opened`: when that was. In Unix milliseconds.
    pub fn revealed(&self, opened: i64, now: i64) -> Cow<'_, Self> {
        let clock = |at| server_time(at, self.timezone);
        let live = self.wishes.iter().filter(|w| w.live).map(|w| w.time);
        let playing = live.max().filter(|last| {
            clock(opened).is_some_and(|opened| *last >= opened)
                && clock(now - ANIMATION_MS).is_some_and(|over| *last > over)
        });
        let Some(last) = playing else {
            return Cow::Borrowed(self);
        };
        let shown = self.wishes.iter().filter(|w| !w.live || w.time != last);
        Cow::Owned(Self {
            timezone: self.timezone,
            wishes: shown.cloned().collect(),
        })
    }

    pub fn pulls(&self, banner: Banner) -> Pulls<'_> {
        let mut pulls = Pulls::default();
        // Unknown at first: older wishes may be missing.
        let mut guaranteed = None;
        for wish in self.of(banner) {
            pulls.since_five += 1;
            pulls.since_four += 1;
            let counter = match wish.stars {
                5 => Some(&mut pulls.since_five),
                4 => Some(&mut pulls.since_four),
                _ => None,
            };
            let pity = counter.map_or(1, |counter| {
                std::mem::take(counter).max(wish.pity.unwrap_or_default())
            });
            let mut luck = None;
            if wish.stars == 5 {
                let featured = match wish.item {
                    0 => None,
                    item => banners::featured(banner, item, wish.time, self.timezone),
                };
                luck = match (featured, guaranteed) {
                    (Some(false), _) => Some(Luck::Lost),
                    (Some(true), Some(true)) => Some(Luck::Guaranteed),
                    (Some(true), Some(false)) => Some(Luck::Won),
                    _ => None,
                };
                guaranteed = featured.map(|featured| !featured);
            }
            pulls.all.push(Pull { wish, pity, luck });
        }
        pulls
    }

    /// All banners together, each with its own pity.
    pub fn all_pulls(&self) -> Pulls<'_> {
        let banners = Banner::ALL.into_iter();
        let mut all: Vec<Pull> = banners.flat_map(|b| self.pulls(b).all).collect();
        all.sort_by_key(|p| (p.wish.time, p.wish.id));
        Pulls {
            all,
            ..Pulls::default()
        }
    }

    fn of(&self, banner: Banner) -> impl Iterator<Item = &Wish> + Clone {
        self.wishes
            .iter()
            .filter(move |w| w.banner() == Some(banner))
    }

    /// The game's latest record: anything older is already here.
    pub fn newest(&self, banner: Banner) -> Option<u64> {
        let real = self.of(banner).filter(|w| w.is_real());
        real.map(|w| w.id).max()
    }

    /// Adds wishes just made.
    pub fn add_live(&mut self, wishes: Vec<Wish>) {
        self.wishes.extend(wishes);
        self.wishes.sort_by_key(|w| (w.time, w.id));
        self.wishes.dedup_by_key(|w| w.id);
    }

    /// Removes the wishes seen live that these records are about, or that they
    /// should have included.
    fn replace_live(&mut self, banner: Banner, records: &[Wish]) {
        let mut left: Vec<&Wish> = records.iter().collect();
        let newest = left.iter().map(|w| w.time).max();
        self.wishes.retain(|wish| {
            if !wish.live || wish.banner() != Some(banner) {
                return true;
            }
            let same = left.iter().position(|record| {
                record.item == wish.item && (record.time - wish.time).abs() <= SAME_WISH
            });
            if let Some(same) = same {
                left.remove(same);
                return false;
            }
            newest.is_none_or(|newest| wish.time + SAME_WISH >= newest)
        });
    }

    /// Adds what is missing and returns how many wishes that makes.
    ///
    /// Without the game's ID, the same wish cannot be recognized from one
    /// source to the next. Such wishes therefore only fill the time that
    /// nothing else covers.
    pub fn merge(&mut self, new: Vec<Wish>) -> usize {
        let before = self.wishes.len();
        for banner in Banner::ALL {
            let new = || new.iter().filter(|w| w.banner() == Some(banner));
            let known: HashSet<u64> = self.of(banner).map(|w| w.id).collect();
            let made_up = self.of(banner).filter(|w| !w.is_real() && !w.live);
            let made_up = made_up.map(|w| w.time);
            let covered = made_up.clone().min().zip(made_up.max());
            let real = self.of(banner).chain(new()).filter(|w| w.is_real());
            let recorded = real.map(|w| w.time).min();
            let unrecorded = |w: &Wish| recorded.is_none_or(|first| w.time < first);

            let added: Vec<Wish> = new()
                .filter(|w| !known.contains(&w.id))
                .filter(|w| {
                    let covered = covered.is_some_and(|(a, b)| (a..=b).contains(&w.time));
                    w.is_real() || (unrecorded(w) && !covered)
                })
                .cloned()
                .collect();
            self.wishes
                .retain(|w| w.banner() != Some(banner) || w.is_real() || w.live || unrecorded(w));
            self.replace_live(banner, &added);
            self.wishes.extend(added);
        }
        self.wishes.sort_by_key(|w| (w.time, w.id));
        self.wishes.dedup_by_key(|w| w.id);
        self.wishes.len().saturating_sub(before)
    }
}

/// Gives an ID to the wishes that have none from the game. The same list always
/// gets the same IDs.
pub fn number(wishes: &mut [Wish]) {
    wishes.sort_by_key(|w| (w.time, w.id));
    let mut counts = BTreeMap::new();
    for wish in wishes.iter_mut().filter(|w| !w.is_real()) {
        let rank = Banner::ALL.iter().position(|b| Some(*b) == wish.banner());
        let count = counts.entry((wish.time, rank)).or_insert(0);
        let second = u64::try_from(wish.time.and_utc().timestamp()).unwrap_or_default();
        wish.id = second * 100_000 + rank.unwrap_or_default() as u64 * 10_000 + *count;
        *count += 1;
    }
}

impl History {
    /// Empty if there is no file yet. The game forgets old wishes, so a damaged
    /// file is set aside rather than overwritten.
    pub fn load(path: &Path) -> Self {
        let Ok(json) = fs::read(path) else {
            return Self::default();
        };
        serde_json::from_slice(&json).unwrap_or_else(|_| {
            let _ = fs::rename(path, path.with_extension("damaged.json"));
            Self::default()
        })
    }

    /// Never leaves a half-written file behind.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let part = path.with_extension("part");
        fs::write(&part, serde_json::to_vec(self)?)
            .and_then(|()| fs::rename(&part, path))
            .with_context(|| path.display().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minute: i64) -> NaiveDateTime {
        chrono::DateTime::from_timestamp(1_700_000_000 + minute * 60, 0)
            .unwrap()
            .naive_utc()
    }

    fn wish(id: u64, minute: i64, stars: u8) -> Wish {
        Wish {
            id,
            gacha: 301,
            time: at(minute),
            stars,
            item: 11301,
            name: String::new(),
            pity: None,
            live: false,
        }
    }

    fn real(minute: i64, stars: u8) -> Wish {
        wish(FIRST_REAL_ID + minute as u64, minute, stars)
    }

    #[test]
    fn counts_pity_per_rarity_and_across_character_banners() {
        let mut history = History::default();
        let mut wishes: Vec<Wish> = [3, 4, 3, 5, 3, 4, 3]
            .into_iter()
            .enumerate()
            .map(|(i, stars)| real(i as i64, stars))
            .collect();
        wishes[3].gacha = 400;
        wishes.push(Wish {
            gacha: 302,
            ..real(9, 3)
        });
        assert_eq!(history.merge(wishes), 8);
        let pulls = history.pulls(Banner::Character);
        let pity: Vec<u32> = pulls.all.iter().map(|p| p.pity).collect();
        // A 5-star does not reset the 4-star count.
        assert_eq!(pity, [1, 2, 1, 4, 1, 4, 1]);
        assert_eq!((pulls.since_five, pulls.since_four), (3, 1));
        assert_eq!(pulls.average(), Some(4.0));
        assert_eq!(history.pulls(Banner::Weapon).since_five, 1);
    }

    #[test]
    fn keeps_an_imported_pity_higher_than_what_is_known() {
        let mut history = History::default();
        history.merge(vec![Wish {
            pity: Some(76),
            ..real(1, 5)
        }]);
        assert_eq!(history.pulls(Banner::Character).all[0].pity, 76);
    }

    #[test]
    fn follows_the_fifty_fifties() {
        const VENTI: u64 = 10000022;
        const DILUC: u64 = 10000016;
        let first: NaiveDateTime = "2020-10-01T12:00:00".parse().unwrap();
        let five = |(minute, item)| Wish {
            item,
            time: first + chrono::TimeDelta::minutes(minute),
            ..real(minute, 5)
        };
        let items = [VENTI, VENTI, DILUC, VENTI, VENTI, 0, VENTI, DILUC];
        let mut history = History::default();
        history.merge((0..).zip(items).map(five).collect());
        let pulls = history.pulls(Banner::Character);
        let luck: Vec<_> = pulls.all.iter().map(|p| p.luck).collect();
        let expected = [
            // Nothing tells whether the first one was guaranteed.
            None,
            Some(Luck::Won),
            Some(Luck::Lost),
            Some(Luck::Guaranteed),
            Some(Luck::Won),
            // Unknown item: the next one cannot be told either.
            None,
            None,
            Some(Luck::Lost),
        ];
        assert_eq!(luck, expected);
        assert_eq!(pulls.odds(), (2, 4));
    }

    #[test]
    fn counts_the_losses_in_a_row_for_radiance() {
        const DILUC: u64 = 10000016;
        // Featured from the start of 5.0, on 2024-08-28.
        const MUALANI: u64 = 10000102;
        let count = |first: &str, items: &[u64]| {
            let first: NaiveDateTime = first.parse().unwrap();
            let five = |(minute, item): (i64, &u64)| Wish {
                item: *item,
                time: first + TimeDelta::minutes(minute),
                ..real(minute, 5)
            };
            let mut history = History::default();
            history.merge((0..).zip(items).map(five).collect());
            let radiance = history.radiance();
            radiance.map(|r| (r.losses, r.at_least))
        };
        let since = |items: &[u64]| count("2024-09-01T12:00:00", items);
        assert_eq!(since(&[]), None);
        // Nothing tells what came before.
        assert_eq!(since(&[DILUC]), Some((1, true)));
        assert_eq!(since(&[MUALANI, MUALANI]), Some((0, false)));
        assert_eq!(since(&[MUALANI, MUALANI, DILUC]), Some((1, false)));
        // The guaranteed one changes nothing.
        let lost = [DILUC, MUALANI];
        assert_eq!(since(&lost.repeat(2)), Some((2, true)));
        assert_eq!(since(&lost.repeat(3)), Some((3, false)));
        let won = [&lost.repeat(3)[..], &[MUALANI]].concat();
        assert_eq!(since(&won), Some((0, false)));
        // Impossible, so one was missing.
        assert_eq!(since(&lost.repeat(4)), Some((1, true)));
        assert_eq!(since(&[DILUC, 0]), Some((0, true)));
        // Losses from before the rule do not count.
        assert_eq!(count("2020-10-01T12:00:00", &lost), None);
    }

    #[test]
    fn shows_all_banners_by_date_with_their_own_pity() {
        let mut history = History::default();
        let weapon = |minute| Wish {
            gacha: 302,
            ..real(minute, 3)
        };
        history.merge(vec![
            real(1, 3),
            weapon(2),
            real(3, 5),
            weapon(4),
            real(5, 4),
        ]);
        let pulls = history.all_pulls();
        let times: Vec<_> = pulls.all.iter().map(|p| p.wish.time).collect();
        assert_eq!(times, [1, 2, 3, 4, 5].map(at));
        assert_eq!(pulls.all[2].pity, 2);
    }

    #[test]
    fn merging_twice_adds_nothing() {
        let mut history = History::default();
        let wishes = vec![real(1, 3), real(2, 4), real(3, 3)];
        assert_eq!(history.merge(wishes[1..].to_vec()), 2);
        assert_eq!(history.merge(wishes.clone()), 1);
        assert_eq!(history.merge(wishes.clone()), 0);
        assert_eq!(history.wishes, wishes);
        assert_eq!(history.newest(Banner::Character), Some(wishes[2].id));
    }

    #[test]
    fn wishes_without_an_id_only_fill_the_gaps() {
        let mut history = History::default();
        history.merge(vec![real(10, 3), real(11, 3)]);
        // The last one is the game's first record under another ID.
        let mut old = vec![wish(0, 1, 3), wish(0, 1, 4), wish(0, 10, 3)];
        number(&mut old);
        assert_eq!(history.merge(old.clone()), 2);
        assert_eq!(history.merge(old), 0);
        // Another tracker, going further back.
        let mut older = vec![wish(0, 0, 3), wish(7, 1, 3)];
        number(&mut older);
        assert_eq!(history.merge(older), 1);
        assert_eq!(history.wishes.len(), 5);
        // The game's records replace made-up ones.
        assert_eq!(history.merge(vec![real(1, 3)]), 0);
        let times: Vec<_> = history.wishes.iter().map(|w| w.time).collect();
        assert_eq!(times, [at(0), at(1), at(10), at(11)]);
    }

    /// A result as the game sends it, reduced to what is read.
    fn result(items: &[u64]) -> Vec<u8> {
        let varint = |mut n: u64| {
            let mut out = Vec::new();
            while n > 0x7f {
                out.push(n as u8 | 0x80);
                n >>= 7;
            }
            out.push(n as u8);
            out
        };
        let bytes = |field: u64, content: Vec<u8>| {
            [
                varint(field << 3 | 2),
                varint(content.len() as u64),
                content,
            ]
            .concat()
        };
        let mut message = [varint(15 << 3), varint(301)].concat();
        for item in items {
            let item = [varint(1 << 3), varint(*item)].concat();
            message.extend(bytes(13, bytes(15, item)));
        }
        message
    }

    const RESULT: u16 = 24736;
    const LAYLA: u64 = 10000074;

    #[test]
    fn reads_the_wishes_being_made() {
        let at = 1_700_000_000_900;
        let made_by = |uid| made(at, RESULT, &result(&[1074, 11301]), uid);
        let wishes = made_by(700_000_001);
        let items: Vec<_> = wishes.iter().map(|w| (w.item, w.stars, w.gacha)).collect();
        assert_eq!(items, [(LAYLA, 4, 301), (11301, 3, 301)]);
        // On the server's clock, to the second.
        assert_eq!(wishes[0].time, self::at(60));
        assert_eq!(made_by(800_000_001)[0].time, self::at(8 * 60));
        assert!(made(at, RESULT, &result(&[1074, 99]), 1).is_empty());
        assert!(made(at, RESULT + 1, &result(&[1074]), 1).is_empty());
    }

    #[test]
    fn records_take_the_place_of_live_wishes() {
        let live = |minute: i64, items: &[u64]| {
            let at = (1_700_000_000 - 3600 + minute * 60) * 1000;
            made(at, RESULT, &result(items), 700_000_001)
        };
        let mut history = History::default();
        history.merge(vec![real(6, 3)]);
        history.add_live(live(10, &[11301, 11301, 1074]));
        history.add_live(live(11, &[11301]));
        assert_eq!(history.wishes.len(), 5);
        assert_eq!(history.newest(Banner::Character), Some(real(6, 3).id));
        // An older file changes nothing.
        history.merge(vec![real(1, 3)]);
        assert_eq!(history.wishes.len(), 6);
        // The game's history is late: it does not have the last wish yet.
        let mut records: Vec<Wish> = (0..3).map(|i| real(10, 3 + i / 2)).collect();
        for (record, i) in records.iter_mut().zip(100..) {
            record.id += i;
        }
        records[2].item = LAYLA;
        assert_eq!(history.merge(records), 0);
        let live_ones = |history: &History| history.wishes.iter().filter(|w| w.live).count();
        assert_eq!((history.wishes.len(), live_ones(&history)), (6, 1));
        // Reading again changes nothing, then the last record arrives.
        history.merge(vec![real(6, 3)]);
        assert_eq!(live_ones(&history), 1);
        history.merge(vec![real(11, 3)]);
        assert_eq!((history.wishes.len(), live_ones(&history)), (6, 0));
    }

    #[test]
    fn nothing_is_counted_twice_hours_later() {
        let mut history = History::default();
        let ten = [
            14302, 15304, 14304, 11301, 15304, 13303, 11302, 14304, 1074, 11301,
        ];
        let start = 1_700_000_000 - 3600;
        // A single wish, then a ten-pull: the character comes back in both.
        for (second, items) in [(0, &[1074][..]), (42, &ten[..])] {
            let at = (start + second) * 1000;
            history.add_live(made(at, RESULT, &result(items), 700_000_001));
        }
        assert_eq!(history.wishes.len(), 11);
        let items = |history: &History| {
            let mut items: Vec<u64> = history.wishes.iter().map(|w| w.item).collect();
            items.sort_unstable();
            items
        };
        let seen = items(&history);
        // The same from the game, a few seconds apart, in another order.
        let record = |id: u64, second: i64, item: u64| Wish {
            time: at(0) + TimeDelta::seconds(second),
            item: item_id(item),
            ..real(id as i64, wish_files::stars(item_id(item)).unwrap())
        };
        let mut records = vec![record(1, 3, 1074)];
        records.extend(
            (2..)
                .zip(ten.iter().rev())
                .map(|(id, item)| record(id, 45, *item)),
        );

        // From a file without the game's IDs, the live ones also give way.
        let mut file = records.clone();
        file.iter_mut().for_each(|w| w.id = 0);
        number(&mut file);
        let mut imported = history.clone();
        imported.merge(file);
        assert_eq!(items(&imported), seen);

        for _ in 0..2 {
            assert_eq!(history.merge(records.clone()), 0);
            assert_eq!(items(&history), seen);
            assert!(history.wishes.iter().all(|w| w.is_real() && !w.live));
        }
        imported.merge(records);
        assert_eq!(items(&imported), seen);
    }

    #[test]
    fn reads_the_banners_on_offer() {
        // Always on two bytes.
        let int = |field: u8, value: u16| [field << 3, value as u8 | 0x80, (value >> 7) as u8];
        let list = |codes: &[u16]| {
            let entries = codes.iter().zip(1..).flat_map(|(code, order)| {
                let entry = [&int(4, order)[..], &int(11, *code), b"\x4a\x04http"].concat();
                [vec![6 << 3 | 2, entry.len() as u8], entry].concat()
            });
            int(2, 301).into_iter().chain(entries).collect::<Vec<_>>()
        };
        let read = |list: &[u8]| offered(Message::new(list).unwrap());
        assert_eq!(read(&[]), None);
        assert_eq!(read(&list(&[301, 302])), None, "not understood");
        let usual = read(&list(&[301, 400, 302, 200])).unwrap();
        assert!(!usual.contains(&Banner::Chronicled));
        // With one that Aaru does not know.
        let more = read(&list(&[301, 500, 302, 999, 200])).unwrap();
        assert!(more.contains(&Banner::Chronicled) && more.len() == 4);
    }

    #[test]
    fn keeps_a_wish_secret_during_its_animation() {
        let mut history = History {
            timezone: 1,
            ..History::default()
        };
        let opened = 1_700_000_000_000;
        let wish = |history: &mut History, at, item| {
            history.add_live(made(at, RESULT, &result(&[item]), 700_000_001));
        };
        let seen = |history: &History, opened, now| {
            let shown = history.revealed(opened, now);
            (
                shown.wishes.len(),
                shown.pulls(Banner::Character).since_five,
            )
        };
        wish(&mut history, opened - 10_000, 11301);
        assert_eq!(seen(&history, opened, opened), (1, 1));
        // A 5-star.
        let made = opened + 20_000;
        wish(&mut history, made, 1002);
        assert_eq!(seen(&history, opened, made + 1_000), (1, 1));
        assert_eq!(seen(&history, opened, made + ANIMATION_MS), (2, 0));
        // The screen was opened again.
        assert_eq!(seen(&history, made + 5_000, made + 6_000), (2, 0));
        // Another wish: the first one is known.
        wish(&mut history, made + 10_000, 11301);
        assert_eq!(seen(&history, opened, made + 11_000), (2, 0));
        assert_eq!(seen(&history, opened, made + 10_000 + ANIMATION_MS), (3, 1));
    }

    #[test]
    fn survives_the_disk_and_sets_a_damaged_file_aside() {
        let folder = std::env::temp_dir().join(format!("wishes-{}", std::process::id()));
        let path = folder.join("wishes.json");
        assert_eq!(History::load(&path), History::default());
        let mut history = History::default();
        history.merge(vec![real(1, 5)]);
        history.save(&path).unwrap();
        assert_eq!(History::load(&path), history);
        fs::write(&path, "{").unwrap();
        assert_eq!(History::load(&path), History::default());
        assert!(folder.join("wishes.damaged.json").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
