//! Wish history: what was drawn, kept on disk per account, and pity.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// The game's own record IDs have 19 digits. Records typed in by hand or
/// exported by some trackers have none: they get a smaller one.
const FIRST_REAL_ID: u64 = 1_000_000_000_000_000_000;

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

/// Hours from UTC of the server an account plays on. No daylight saving.
pub fn timezone(uid: u64) -> i32 {
    match uid.to_string().as_bytes()[0] {
        b'6' => -5,
        b'7' => 1,
        _ => 8,
    }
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
}

/// A banner's wishes, oldest to newest.
#[derive(Debug, Default)]
pub struct Pulls<'a> {
    pub all: Vec<Pull<'a>>,
    /// Wishes since the last 5-star and the last 4-star.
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
}

impl History {
    pub fn pulls(&self, banner: Banner) -> Pulls<'_> {
        let mut pulls = Pulls::default();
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
            pulls.all.push(Pull { wish, pity });
        }
        pulls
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
            let made_up = self.of(banner).filter(|w| !w.is_real()).map(|w| w.time);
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
                .retain(|w| w.banner() != Some(banner) || w.is_real() || unrecorded(w));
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

/// Every account's wishes, by UID.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Archive {
    /// The account on display.
    pub shown: Option<u64>,
    pub accounts: BTreeMap<u64, History>,
}

impl Archive {
    pub fn current(&self) -> Option<(u64, &History)> {
        let uid = self.shown?;
        Some((uid, self.accounts.get(&uid)?))
    }

    /// Adds an account's wishes and shows it. See `History::merge`.
    pub fn merge(&mut self, uid: u64, timezone: i32, wishes: Vec<Wish>) -> usize {
        self.shown = Some(uid);
        let history = self.accounts.entry(uid).or_default();
        history.timezone = timezone;
        history.merge(wishes)
    }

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

    #[test]
    fn survives_the_disk_and_sets_a_damaged_file_aside() {
        let folder = std::env::temp_dir().join(format!("wishes-{}", std::process::id()));
        let path = folder.join("wishes.json");
        assert_eq!(Archive::load(&path), Archive::default());
        let mut archive = Archive::default();
        archive.merge(700_000_001, 1, vec![real(1, 5)]);
        archive.save(&path).unwrap();
        assert_eq!(Archive::load(&path), archive);
        fs::write(&path, "{").unwrap();
        assert_eq!(Archive::load(&path), Archive::default());
        assert!(folder.join("wishes.damaged.json").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
