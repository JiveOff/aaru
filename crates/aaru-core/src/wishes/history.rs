//! The history of an account: merging, pity and Radiance.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::{fs, io};

use anyhow::{Context, Result};
use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use serde::{Deserialize, Serialize};

use super::{Banner, Wish, banners};
use crate::wishes::banners::Luck;

/// Furthest apart a wish seen live and its record can be: the PC's clock may be
/// off, and the game waits for its server.
const SAME_WISH: TimeDelta = TimeDelta::minutes(5);

/// When Capturing Radiance came, with version 5.0, on the server's clock.
const RADIANCE_START: NaiveDateTime = NaiveDate::from_ymd_opt(2024, 8, 28)
    .unwrap()
    .and_hms_opt(0, 0, 0)
    .unwrap();

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    pub timezone: i32,
    pub wishes: Vec<Wish>,
    /// Unix milliseconds of the last time the game's own history was read.
    #[serde(default)]
    pub read_at: Option<i64>,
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
    /// Only for the character banner. `None` without a 5-star since the rule exists.
    pub radiance: Option<Radiance>,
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
        let won = count(Luck::Won) + count(Luck::Radiance);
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

    fn after(self, luck: Option<Luck>) -> Self {
        match luck {
            Some(Luck::Won | Luck::Radiance) => Self {
                losses: 0,
                at_least: false,
            },
            // The count was wrong: it cannot be lost then.
            Some(Luck::Lost) if self.is_certain() => Self {
                losses: 1,
                at_least: true,
            },
            Some(Luck::Lost) => Self {
                losses: self.losses + 1,
                ..self
            },
            Some(Luck::Guaranteed) => self,
            None => Self {
                losses: 0,
                at_least: true,
            },
        }
    }
}

impl History {
    pub fn radiance(&self) -> Option<Radiance> {
        let mut radiance = self.pulls(Banner::Character).radiance?;
        // No more than the most there can be.
        radiance.at_least &= !radiance.is_certain();
        Some(radiance)
    }

    pub fn pulls(&self, banner: Banner) -> Pulls<'_> {
        let mut pulls = Pulls::default();
        // Unknown at first: older wishes may be missing.
        let mut guaranteed = None;
        let first = self.of(banner).next();
        let unknown = Radiance {
            losses: 0,
            at_least: first.is_none_or(|first| first.time >= RADIANCE_START),
        };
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
                if banner == Banner::Character && wish.time >= RADIANCE_START {
                    let radiance = pulls.radiance.unwrap_or(unknown);
                    if luck == Some(Luck::Won) && radiance.is_certain() {
                        luck = Some(Luck::Radiance);
                    }
                    pulls.radiance = Some(radiance.after(luck));
                }
            }
            pulls.all.push(Pull { wish, pity, luck });
        }
        pulls
    }

    pub fn all_pulls(&self) -> Pulls<'_> {
        let banners = Banner::ALL.into_iter();
        let mut all: Vec<Pull> = banners.flat_map(|b| self.pulls(b).all).collect();
        all.sort_by_key(|p| (p.wish.time, p.wish.id));
        Pulls {
            all,
            ..Pulls::default()
        }
    }

    pub(super) fn of(&self, banner: Banner) -> impl Iterator<Item = &Wish> + Clone {
        self.wishes
            .iter()
            .filter(move |w| w.banner() == Some(banner))
    }

    /// The game's latest record: anything older is already here.
    pub fn newest(&self, banner: Banner) -> Option<u64> {
        let real = self.of(banner).filter(|w| w.is_real());
        real.map(|w| w.id).max()
    }

    /// When the game's history was last read, or the least it can be: files of before 0.1.5 do
    /// not tell. Wishes seen live do not count.
    pub fn last_read(&self) -> Option<i64> {
        let newest = self.wishes.iter().rev().find(|wish| wish.is_real());
        let zone = TimeDelta::hours(self.timezone.into());
        let newest = newest.map(|wish| (wish.time - zone).and_utc().timestamp_millis());
        self.read_at.max(newest)
    }

    pub fn add_live(&mut self, wishes: Vec<Wish>) {
        self.wishes.extend(wishes);
        self.wishes.sort_by_key(|w| (w.time, w.id));
        self.wishes.dedup_by_key(|w| w.id);
    }

    /// Removes the wishes seen live that these records are about, or that they
    /// should have included. What only the live ones knew goes to the records.
    fn replace_live(&mut self, banner: Banner, records: &mut [Wish]) {
        let mut left: Vec<&mut Wish> = records.iter_mut().collect();
        let newest = left.iter().map(|w| w.time).max();
        self.wishes.retain(|wish| {
            if !wish.live || wish.banner() != Some(banner) {
                return true;
            }
            let same = left.iter().position(|record| {
                record.item == wish.item && (record.time - wish.time).abs() <= SAME_WISH
            });
            if let Some(same) = same {
                left.remove(same).radiance = wish.radiance;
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

            let mut added: Vec<Wish> = new()
                .filter(|w| !known.contains(&w.id))
                .filter(|w| {
                    let covered = covered.is_some_and(|(a, b)| (a..=b).contains(&w.time));
                    w.is_real() || (unrecorded(w) && !covered)
                })
                .cloned()
                .collect();
            self.wishes
                .retain(|w| w.banner() != Some(banner) || w.is_real() || w.live || unrecorded(w));
            self.replace_live(banner, &mut added);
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
    /// file is set aside rather than overwritten. After an error, nothing must be saved there.
    pub fn load(path: &Path) -> io::Result<Self> {
        let json = match fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            json => json?,
        };
        if let Ok(saved) = serde_json::from_slice(&json) {
            return Ok(saved);
        }
        fs::rename(path, path.with_extension("damaged.json"))?;
        Ok(Self::default())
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
