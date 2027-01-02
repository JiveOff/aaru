//! Fights kept whole on disk, one compressed file each, to open them again later.
//!
//! These files stay on this computer: they hold what `fight_file` leaves out, such
//! as the identifiers of the player's gear.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use crate::account::gear;
use crate::combat::{Cast, Fight, Hit};

const EXTENSION: &str = ".json.gz";

fn path(folder: &Path, at: i64) -> PathBuf {
    folder.join(format!("{at}{EXTENSION}"))
}

/// Replaces the file of a fight that resumed. A fight without a hit is not kept.
pub fn save(folder: &Path, fight: &Fight) -> Result<()> {
    let Some(at) = fight.started() else {
        return Ok(());
    };
    fs::create_dir_all(folder)?;
    let path = path(folder, at);
    // Renamed once complete: a power cut must not leave half a fight.
    let partial = path.with_extension("tmp");
    let mut file = GzEncoder::new(File::create(&partial)?, Compression::fast());
    file.write_all(&serde_json::to_vec(fight)?)?;
    file.finish()?.sync_all()?;
    fs::rename(&partial, &path)?;
    Ok(())
}

pub fn load(folder: &Path, at: i64) -> Result<Fight> {
    let path = path(folder, at);
    let file = File::open(&path).with_context(|| path.display().to_string())?;
    let mut json = Vec::new();
    GzDecoder::new(file).read_to_end(&mut json)?;
    let mut fight: Fight =
        serde_json::from_slice(&json).with_context(|| path.display().to_string())?;
    // Up to 0.1.6, sprints such as Mizuki's in her drift were saved as skills.
    let is_cast = |skill| gear::cast(skill).is_some();
    fight.casts.retain(|c| c.skill.is_none_or(is_cast));
    fight.casts.iter_mut().for_each(Cast::reread);
    fight.hits.iter_mut().for_each(Hit::reread);
    fight.absorbed.iter_mut().for_each(Hit::reread);
    Ok(fight)
}

pub fn list(folder: &Path) -> BTreeSet<i64> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let kept = entries.filter_map(|entry| {
        let name = entry.file_name();
        name.to_str()?.strip_suffix(EXTENSION)?.parse().ok()
    });
    kept.collect()
}

pub fn delete_if(folder: &Path, chosen: impl Fn(i64) -> bool) {
    for at in list(folder).into_iter().filter(|at| chosen(*at)) {
        let _ = fs::remove_file(path(folder, at));
    }
}
