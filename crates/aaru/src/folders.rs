//! Where each stored file is. Every path is asked here, by what the file is for, so that each
//! kind can get its own place. For now they all share one folder.

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the launch does not migrate yet")
)]
mod migration;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::fs;
#[cfg(unix)]
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

const FOLDER: &str = "Aaru";

/// The application's name until December 2026.
const OLD_FOLDER: &str = "Genshin Helper";

/// Not `Aaru`: by default, or at the player's choice, the program is installed in a folder
/// of that name at the same place, and deleting the data must never reach it.
const DATA_FOLDER: &str = "aaru-data";

const ACCOUNTS: &str = "accounts";

/// Where each kind of file is.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the launch does not choose a layout yet")
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    pub config: PathBuf,
    pub data: PathBuf,
    pub state: PathBuf,
    pub cache: PathBuf,
    /// Inside `data` when they are split, and there only once that layout is in use.
    pub accounts: PathBuf,
    #[cfg(unix)]
    pub socket: PathBuf,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the launch does not choose a layout yet")
)]
impl Folders {
    /// Everything in one folder, as until January 2027.
    pub fn single(old: &Path) -> Self {
        Self {
            config: old.into(),
            data: old.into(),
            state: old.into(),
            cache: old.into(),
            accounts: old.into(),
            #[cfg(unix)]
            socket: old.join("aaru.sock"),
        }
    }

    /// Those of the XDG Base Directory Specification. `None`: there is no home folder.
    #[cfg(any(unix, test))]
    pub fn split_unix(variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let folder = |name: &str, usual: &str| {
            absolute(&variable, name).or_else(|| Some(absolute(&variable, "HOME")?.join(usual)))
        };
        let data = folder("XDG_DATA_HOME", ".local/share")?.join(DATA_FOLDER);
        let state = folder("XDG_STATE_HOME", ".local/state")?.join(FOLDER);
        Some(Self {
            config: folder("XDG_CONFIG_HOME", ".config")?.join(FOLDER),
            cache: folder("XDG_CACHE_HOME", ".cache")?.join(FOLDER),
            accounts: data.join(ACCOUNTS),
            #[cfg(unix)]
            socket: absolute(&variable, "XDG_RUNTIME_DIR")
                .map_or_else(|| state.clone(), |folder| folder.join(FOLDER))
                .join(socket_name(&data)),
            data,
            state,
        })
    }

    /// Settings follow the user from one computer to another, the rest stays on this one.
    #[cfg(any(windows, test))]
    pub fn split_windows(variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let roaming = absolute(&variable, "APPDATA")?;
        let local = absolute(&variable, "LOCALAPPDATA").unwrap_or_else(|| roaming.clone());
        let data = local.join(DATA_FOLDER);
        Some(Self {
            config: roaming.join(FOLDER),
            state: data.clone(),
            cache: data.clone(),
            accounts: data.join(ACCOUNTS),
            // Only for the tests: Windows has events with a name instead.
            #[cfg(unix)]
            socket: data.join(socket_name(&data)),
            data,
        })
    }
}

/// An empty or relative value counts as unset.
fn absolute(variable: impl Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    variable(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Another folder of data is another Aaru, as in tests.
#[cfg(unix)]
fn socket_name(data: &Path) -> String {
    let mut folder = DefaultHasher::new();
    data.hash(&mut folder);
    format!("{:016x}.sock", folder.finish())
}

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

/// With its parents, and closed to the other users on Unix. One that exists keeps its rights.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "only the migration creates folders yet")
)]
pub fn create(folder: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let created = builder.create(folder);
    created.with_context(|| format!("cannot create {}", folder.display()))
}
