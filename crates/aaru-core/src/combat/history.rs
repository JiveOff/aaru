//! Summary of past fights, kept on disk: one JSON line per fight.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::account::gear;
use crate::account::roster::Roster;
use crate::combat::endgame::Endgame;
use crate::combat::origins::Origin;
use crate::combat::{Count, Fight, Kind, Share, Source};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// First hit, in Unix milliseconds. Identifies the fight.
    pub at: i64,
    pub seconds: f64,
    pub total: f64,
    pub enemies: Vec<(u64, usize)>,
    pub characters: Vec<Part>,
    /// Those of the team that were lent by the game: not the player's, even when the
    /// player has the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lent: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endgame: Option<Endgame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<u64>,
    /// The same figures with what the enemies' shields took, if they took any. Not in
    /// the fights saved before Aaru read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shields: Option<Totals>,
    /// The same again on the game's timer, without then with the shields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed: Option<Totals>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_shields: Option<Totals>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub seconds: f64,
    pub total: f64,
    pub characters: Vec<Part>,
}

/// The figures to show, see `Summary::tally`.
#[derive(Clone, Copy, Debug)]
pub struct Tally<'a> {
    pub seconds: f64,
    pub total: f64,
    pub characters: &'a [Part],
    /// On the game's timer.
    pub timed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub avatar: u64,
    pub damage: f64,
    pub hits: usize,
    pub crits: usize,
    pub best: f32,
    pub origins: Vec<(Origin, f64)>,
}

impl Summary {
    /// `None` if the team dealt no hit.
    pub fn new(fight: &Fight) -> Option<Self> {
        let count = |shields, timer| Totals::new(fight, Count { shields, timer });
        let shields = !fight.absorbed.is_empty();
        let timed = fight.timer.is_some();
        let Totals {
            seconds,
            total,
            characters,
        } = count(false, false);
        Some(Self {
            at: fight.started()?,
            seconds,
            total,
            enemies: enemies(fight),
            characters,
            lent: fight.gear.iter().flat_map(Roster::lent_avatars).collect(),
            endgame: fight.endgame,
            stage: fight.stage,
            shields: shields.then(|| count(true, false)),
            timed: timed.then(|| count(false, true)),
            timed_shields: (timed && shields).then(|| count(true, true)),
        })
    }

    pub fn tally(&self, count: Count) -> Tally<'_> {
        let timed = count.timer && self.timed.is_some();
        let (without, with) = if timed {
            (&self.timed, &self.timed_shields)
        } else {
            (&None, &self.shields)
        };
        let with = with.as_ref().filter(|_| count.shields);
        match with.or(without.as_ref()) {
            Some(totals) => Tally {
                seconds: totals.seconds,
                total: totals.total,
                characters: &totals.characters,
                timed,
            },
            None => Tally {
                seconds: self.seconds,
                total: self.total,
                characters: &self.characters,
                timed,
            },
        }
    }

    /// Against nothing but birds and the like. Such fights are no longer recorded, but the
    /// history has some from before.
    pub fn only_animals(&self) -> bool {
        !self.enemies.is_empty() && self.enemies.iter().all(|(id, _)| gear::is_harmless(*id))
    }

    pub fn part(&self, avatar: u64) -> Option<&Part> {
        self.tally(Count::default()).part(avatar)
    }
}

impl Totals {
    fn new(fight: &Fight, count: Count) -> Self {
        let tally = fight.tally(count);
        let characters = tally.shares().into_iter().filter_map(|s| match s.source {
            Source::Avatar {
                avatar, team: true, ..
            } => Some(Part {
                avatar,
                damage: s.damage,
                hits: s.hits,
                crits: s.crits,
                best: s.best,
                origins: s.origins,
            }),
            _ => None,
        });
        Self {
            seconds: tally.seconds(),
            total: tally.total(),
            characters: characters.collect(),
        }
    }
}

impl<'a> Tally<'a> {
    pub fn dps(self) -> f64 {
        self.total / self.seconds.max(1.0)
    }

    pub fn part(self, avatar: u64) -> Option<&'a Part> {
        self.characters.iter().find(|p| p.avatar == avatar)
    }
}

impl Part {
    /// As `Fight::shares` gives it.
    pub fn share(&self) -> Share {
        Share {
            source: Source::Avatar {
                // Not kept: only tells the characters apart.
                entity: self.avatar,
                avatar: self.avatar,
                team: true,
            },
            damage: self.damage,
            hits: self.hits,
            crits: self.crits,
            best: self.best,
            origins: self.origins.clone(),
            reactions: Vec::new(),
        }
    }
}

pub fn enemies(fight: &Fight) -> Vec<(u64, usize)> {
    let mut enemies: Vec<(u64, usize)> = Vec::new();
    for enemy in fight.enemies.values() {
        if let Kind::Monster(id) = enemy.kind {
            match enemies.iter_mut().find(|(e, _)| *e == id) {
                Some((_, count)) => *count += 1,
                None => enemies.push((id, 1)),
            }
        }
    }
    enemies
}

/// The last `limit` fights, oldest to newest. A damaged line, for example
/// after a power cut, is skipped. A fight that resumed after being saved is there
/// several times: the last one counts.
pub fn load(path: &Path, limit: usize) -> Vec<Summary> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut all: Vec<Summary> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    all.reverse();
    all.dedup_by_key(|fight| fight.at);
    all.reverse();
    all.drain(..all.len().saturating_sub(limit));
    all
}

pub fn append(path: &Path, summary: &Summary) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("{}\n", serde_json::to_string(summary)?).as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_and_skips_a_damaged_line() {
        let path = std::env::temp_dir().join(format!("history-{}.jsonl", std::process::id()));
        let fight = |at| Summary {
            at,
            seconds: 1.0,
            total: 2.0,
            enemies: vec![(20011001, 2)],
            characters: vec![Part {
                avatar: 10000150,
                damage: 2.0,
                hits: 1,
                crits: 0,
                best: 2.0,
                origins: vec![(Origin::Other, 2.0)],
            }],
            lent: Vec::new(),
            endgame: (at == 3).then_some(Endgame::Abyss {
                floor: 12,
                chamber: 1,
            }),
            shields: (at == 2).then(|| Totals {
                seconds: 2.0,
                total: 6.0,
                characters: Vec::new(),
            }),
            timed: None,
            timed_shields: None,
            stage: None,
        };
        for at in 1..=3 {
            append(&path, &fight(at)).unwrap();
        }
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"{\"at\":4\n")
            .unwrap();
        assert_eq!(load(&path, 2), [fight(2), fight(3)]);
        let dps = |at, shields| {
            let count = Count {
                shields,
                timer: true,
            };
            fight(at).tally(count).dps()
        };
        assert_eq!((dps(2, false), dps(2, true)), (2.0, 3.0));
        assert_eq!(dps(3, true), dps(3, false));
        // The last one resumed.
        let longer = Summary {
            seconds: 9.0,
            ..fight(3)
        };
        append(&path, &longer).unwrap();
        let kept = load(&path, 2);
        fs::remove_file(&path).unwrap();
        assert_eq!(kept, [fight(2), longer]);
    }
}
