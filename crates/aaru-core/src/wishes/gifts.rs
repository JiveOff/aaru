//! Characters that no wish gave: what the history does not explain, and what the player says
//! about it.

use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

use serde::{Deserialize, Serialize};

use super::History;
use crate::account::gear;
use crate::account::roster::{Character, Roster};
use crate::export::good;

/// Given by the game to everyone, for its mode made by players.
const MANEKINS: [u64; 2] = [10000117, 10000118];

/// Where the items that unlock a constellation start: the usual ones up to the character 99,
/// those of the next characters, and a second kind that exists for all.
const CONSTELLATIONS: [u64; 3] = [1100, 5000, 6000];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Event,
    /// Paimon's Bargains.
    Shop,
    /// A quest, or given to every player.
    Quest,
    /// A wish that the game forgot before it could be read.
    OldWish,
    /// Also what a later version of Aaru may write.
    #[serde(other)]
    Other,
}

impl Source {
    pub const ALL: [Self; 5] = [
        Self::Event,
        Self::Shop,
        Self::Quest,
        Self::OldWish,
        Self::Other,
    ];
}

/// Copies of a character whose source the player gave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gift {
    pub avatar: u64,
    pub copies: u32,
    pub source: Source,
    /// In the player's words, such as the name of the event.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// The character itself counts for one copy, and each constellation for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copies {
    pub avatar: u64,
    pub owned: u32,
    pub wished: u32,
    pub told: u32,
}

impl Copies {
    /// Those that neither a wish nor the player explains.
    pub fn left(&self) -> u32 {
        self.owned.saturating_sub(self.wished + self.told)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gifts(Vec<Gift>);

impl Gifts {
    pub fn of(&self, avatar: u64) -> impl Iterator<Item = &Gift> {
        self.0.iter().filter(move |gift| gift.avatar == avatar)
    }

    pub fn add(&mut self, new: Gift) {
        let same = |gift: &&mut Gift| {
            (gift.avatar, gift.source, &gift.note) == (new.avatar, new.source, &new.note)
        };
        match self.0.iter_mut().find(same) {
            Some(gift) => gift.copies += new.copies,
            None => self.0.push(new),
        }
    }

    pub fn remove(&mut self, old: &Gift) {
        self.0.retain(|gift| gift != old);
    }

    /// The characters with at least a copy that no wish gave, in the order of the roster.
    pub fn copies(&self, roster: &Roster, history: &History) -> Vec<Copies> {
        let mut wished: HashMap<u64, u32> = HashMap::new();
        for wish in &history.wishes {
            *wished.entry(wish.item).or_default() += 1;
        }
        let owned = roster.characters.iter().filter(|c| can_be_wished(c.avatar));
        let copies = owned.map(|c| Copies {
            avatar: c.avatar,
            owned: owned_copies(c, roster),
            wished: wished.get(&c.avatar).copied().unwrap_or_default(),
            told: self.of(c.avatar).map(|gift| gift.copies).sum(),
        });
        copies.filter(|c| c.told > 0 || c.left() > 0).collect()
    }

    /// Empty if there is no file yet. Only the player knows what it holds, so a damaged one is
    /// set aside. After an error, nothing must be saved there.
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

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let part = path.with_extension("part");
        fs::write(&part, serde_json::to_vec(self)?)?;
        fs::rename(&part, path)
    }
}

fn can_be_wished(avatar: u64) -> bool {
    !good::is_traveler(avatar) && !gear::is_shooter(avatar) && !MANEKINS.contains(&avatar)
}

/// Past the last constellation, the game turns a copy into something else: it is not counted.
fn owned_copies(character: &Character, roster: &Roster) -> u32 {
    let number = character.avatar % 1000;
    let unused = CONSTELLATIONS.map(|first| match (first, number) {
        (1100, 100..) => 0,
        _ => roster.count_of(first + number),
    });
    let unused = u32::try_from(unused.iter().sum::<u64>()).unwrap_or_default();
    1 + character.constellations as u32 + unused
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const AMBER: u64 = 10000021;
    const PRUNE: u64 = 10000132;
    const TRAVELER: u64 = 10000007;

    fn roster(characters: &[(u64, usize)], bag: &[(u64, u64)]) -> Roster {
        let characters = characters.iter().map(|(avatar, constellations)| {
            json!({
                "avatar": avatar, "level": 1, "ascension": 0, "constellations": constellations,
                "friendship": 1, "depot": 0, "talents": [1, 1, 1], "stats": {}, "equipped": [],
            })
        });
        let stacks = bag.iter().enumerate();
        let stacks =
            stacks.map(|(i, (id, count))| (i.to_string(), json!({ "id": id, "count": count })));
        let stacks: serde_json::Map<_, _> = stacks.collect();
        let characters: Vec<_> = characters.collect();
        serde_json::from_value(json!({ "characters": characters, "items": {}, "stacks": stacks }))
            .unwrap()
    }

    fn history(items: &[u64]) -> History {
        let wishes = items.iter().enumerate().map(|(id, item)| {
            json!({
                "id": id, "gacha": 301, "time": "2026-12-27T17:00:00", "stars": 4, "item": item,
            })
        });
        let wishes: Vec<_> = wishes.collect();
        serde_json::from_value(json!({ "timezone": 1, "wishes": wishes })).unwrap()
    }

    fn event(copies: u32, note: &str) -> Gift {
        Gift {
            avatar: AMBER,
            copies,
            source: Source::Event,
            note: note.into(),
        }
    }

    #[test]
    fn only_what_no_wish_gave_is_left_to_tell() {
        let roster = roster(&[(AMBER, 3), (PRUNE, 0), (TRAVELER, 6)], &[]);
        let history = history(&[AMBER, PRUNE, AMBER]);
        let mut gifts = Gifts::default();
        let copies = gifts.copies(&roster, &history);
        assert_eq!(copies.len(), 1);
        assert_eq!(
            (copies[0].owned, copies[0].wished, copies[0].left()),
            (4, 2, 2)
        );

        gifts.add(event(1, ""));
        gifts.add(event(1, ""));
        assert_eq!(gifts.of(AMBER).count(), 1);
        let copies = gifts.copies(&roster, &history);
        assert_eq!((copies[0].told, copies[0].left()), (2, 0));

        gifts.remove(&event(2, ""));
        assert_eq!(gifts, Gifts::default());
    }

    /// An older file of wishes may explain what the player had told.
    #[test]
    fn more_wishes_than_copies_leave_nothing() {
        let (roster, history) = (roster(&[(AMBER, 0)], &[]), history(&[AMBER; 9]));
        let mut gifts = Gifts::default();
        assert!(gifts.copies(&roster, &history).is_empty());
        gifts.add(event(1, ""));
        assert_eq!(gifts.copies(&roster, &history)[0].left(), 0);
    }

    #[test]
    fn a_constellation_not_used_yet_counts() {
        let bag = [(1121, 1), (6021, 1), (5132, 2), (1232, 9)];
        let roster = roster(&[(AMBER, 0), (PRUNE, 0)], &bag);
        let copies = Gifts::default().copies(&roster, &History::default());
        let owned: Vec<_> = copies.iter().map(|c| c.owned).collect();
        assert_eq!(owned, [3, 3]);
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let folder = std::env::temp_dir().join(format!("aaru-gifts-{}", std::process::id()));
        let path = folder.join("gifts.json");
        let mut gifts = Gifts::default();
        gifts.add(event(1, "Lantern Rite"));
        gifts.save(&path).unwrap();
        assert_eq!(Gifts::load(&path).unwrap(), gifts);

        fs::write(&path, "{").unwrap();
        assert_eq!(Gifts::load(&path).unwrap(), Gifts::default());
        assert!(folder.join("gifts.damaged.json").exists() && !path.exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_source_from_a_later_version_is_kept_as_other() {
        let json = json!([{ "avatar": AMBER, "copies": 1, "source": "mail" }]);
        let gifts: Gifts = serde_json::from_value(json).unwrap();
        assert_eq!(gifts.of(AMBER).next().unwrap().source, Source::Other);
    }
}
