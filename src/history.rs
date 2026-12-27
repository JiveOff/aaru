//! Résumé des combats passés, gardé sur le disque : une ligne JSON par combat.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::combat::{Fight, Kind, Source};
use crate::endgame::Endgame;
use crate::origins::Origin;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// Premier coup, en millisecondes Unix. Identifie le combat.
    pub at: i64,
    pub seconds: f64,
    pub total: f64,
    /// Ennemis touchés et leur nombre.
    pub enemies: Vec<(u64, usize)>,
    pub characters: Vec<Part>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endgame: Option<Endgame>,
}

/// La part d'un personnage de l'équipe.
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
    /// `None` si l'équipe n'a porté aucun coup.
    pub fn new(fight: &Fight) -> Option<Self> {
        let mut enemies: Vec<(u64, usize)> = Vec::new();
        for enemy in fight.enemies.values() {
            if let Kind::Monster(id) = enemy.kind {
                match enemies.iter_mut().find(|(e, _)| *e == id) {
                    Some((_, count)) => *count += 1,
                    None => enemies.push((id, 1)),
                }
            }
        }
        let characters = fight.shares().into_iter().filter_map(|s| match s.source {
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
        Some(Self {
            at: fight.started()?,
            seconds: fight.seconds(),
            total: fight.total(),
            enemies,
            characters: characters.collect(),
            endgame: fight.endgame,
        })
    }

    pub fn dps(&self) -> f64 {
        self.total / self.seconds.max(1.0)
    }

    pub fn part(&self, avatar: u64) -> Option<&Part> {
        self.characters.iter().find(|p| p.avatar == avatar)
    }
}

/// Les `limit` derniers combats, du plus ancien au plus récent. Une ligne
/// abîmée, par exemple par une coupure, est ignorée.
pub fn load(path: &Path, limit: usize) -> Vec<Summary> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut all: Vec<Summary> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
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
            endgame: (at == 3).then_some(Endgame::Abyss {
                floor: 12,
                chamber: 1,
            }),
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
        let kept = load(&path, 2);
        fs::remove_file(&path).unwrap();
        assert_eq!(kept, [fight(2), fight(3)]);
    }
}
