//! Where each stored file is. Every path is asked here, by what the file is for, so that each
//! kind can get its own place. For now they all share one folder.

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

const FOLDER: &str = "Aaru";

/// The application's name until December 2026.
const OLD_FOLDER: &str = "Genshin Helper";

/// What the player set.
pub fn config(name: &str) -> Option<PathBuf> {
    in_aaru_folder(name)
}

/// What is kept about the player, and they would miss.
pub fn data(name: &str) -> Option<PathBuf> {
    in_aaru_folder(name)
}

/// What Aaru notes for itself on this computer.
pub fn state(name: &str) -> Option<PathBuf> {
    in_aaru_folder(name)
}

/// What can be had again.
pub fn cache(name: &str) -> Option<PathBuf> {
    in_aaru_folder(name)
}

/// The folder of the accounts.
pub fn accounts() -> Option<PathBuf> {
    Some(user_folder()?.join(FOLDER))
}

/// Of the running Aaru.
#[cfg(unix)]
pub fn socket() -> Option<PathBuf> {
    in_aaru_folder("aaru.sock")
}

fn in_aaru_folder(name: &str) -> Option<PathBuf> {
    Some(user_folder()?.join(FOLDER).join(name))
}

fn user_folder() -> Option<PathBuf> {
    Some(match std::env::var_os("APPDATA") {
        Some(folder) => PathBuf::from(folder),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    })
}

/// Takes over the history and settings saved under the old name. Call before
/// reading anything: a failure stops everything rather than starting afresh.
pub fn adopt_old_folder() -> Result<()> {
    user_folder().map_or(Ok(()), |folder| adopt(&folder))
}

fn adopt(user: &Path) -> Result<()> {
    let (old, new) = (user.join(OLD_FOLDER), user.join(FOLDER));
    if old.is_dir() && !new.exists() {
        fs::rename(&old, &new).with_context(|| format!("cannot rename {}", old.display()))?;
    }
    Ok(())
}
