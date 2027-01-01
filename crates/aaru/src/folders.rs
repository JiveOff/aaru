//! Where each stored file is. Every path is asked here, by what the file is for, so that each
//! kind has its own place. Until January 2027 they all shared one folder, which stays in use as
//! long as its data could not be copied.

mod migration;
#[cfg(test)]
pub(crate) mod tests;

use std::ffi::OsString;
use std::fs;
#[cfg(unix)]
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, PoisonError, RwLock};

use anyhow::{Context, Result};

use crate::instance;

const FOLDER: &str = "Aaru";

/// The application's name until December 2026.
const OLD_FOLDER: &str = "Genshin Helper";

/// Not `Aaru`: by default, or at the player's choice, the program is installed in a folder
/// of that name at the same place, and deleting the data must never reach it.
const DATA_FOLDER: &str = "aaru-data";

const ACCOUNTS: &str = "accounts";

/// Where each kind of file is.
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

    /// The accounts only have a folder of their own when the others do too.
    fn is_single(&self) -> bool {
        self.accounts == self.data
    }

    /// Those of the XDG Base Directory Specification. `None`: there is no home folder.
    #[cfg(any(unix, test))]
    pub fn split_unix(variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let folder = |name: &str, usual: &str| in_home(&variable, name, usual);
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

/// The one that this variable names, else the usual one.
#[cfg(target_os = "linux")]
pub fn home_folder(name: &str, usual: &str) -> Result<PathBuf> {
    in_home(|name| std::env::var_os(name), name, usual).context("no home folder")
}

#[cfg(any(unix, test))]
fn in_home(
    variable: impl Fn(&str) -> Option<OsString>,
    name: &str,
    usual: &str,
) -> Option<PathBuf> {
    absolute(&variable, name).or_else(|| Some(absolute(&variable, "HOME")?.join(usual)))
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

/// Those in use. Only the launch sets them: `choose`, then `take_over` changes them at most once.
static IN_USE: LazyLock<RwLock<Option<Folders>>> = LazyLock::new(|| RwLock::new(split()));

fn in_use<T>(read: impl FnOnce(&Folders) -> T) -> Option<T> {
    let folders = IN_USE.read().unwrap_or_else(PoisonError::into_inner);
    folders.as_ref().map(read)
}

fn set_in_use(folders: Option<Folders>) {
    *IN_USE.write().unwrap_or_else(PoisonError::into_inner) = folders;
}

/// What the player set.
pub fn config(name: &str) -> Option<PathBuf> {
    in_use(|folders| folders.config.join(name))
}

/// What is kept about the player, and they would miss.
pub fn data(name: &str) -> Option<PathBuf> {
    in_use(|folders| folders.data.join(name))
}

/// What Aaru notes for itself on this computer.
pub fn state(name: &str) -> Option<PathBuf> {
    in_use(|folders| folders.state.join(name))
}

/// What can be had again.
pub fn cache(name: &str) -> Option<PathBuf> {
    in_use(|folders| folders.cache.join(name))
}

/// Whether everything is still in the old folder.
pub fn is_single() -> bool {
    in_use(Folders::is_single).unwrap_or(false)
}

/// The folder of the accounts.
pub fn accounts() -> Option<PathBuf> {
    in_use(|folders| folders.accounts.clone())
}

/// Of the running Aaru.
#[cfg(unix)]
pub fn socket() -> Option<PathBuf> {
    in_use(|folders| folders.socket.clone())
}

/// Of an Aaru that still uses the old folder, unless this one does too.
#[cfg(unix)]
pub fn older_socket() -> Option<PathBuf> {
    let older = Folders::single(&old_folder()?).socket;
    (socket().as_ref() != Some(&older)).then_some(older)
}

/// The old folder and the new ones, whichever is in use.
pub fn layouts() -> Vec<Folders> {
    let old = old_folder().map(|old| Folders::single(&old));
    old.into_iter().chain(split()).collect()
}

/// Whether Aaru stores something under this name, at the top of one of its folders.
pub fn is_stored(name: &str) -> bool {
    [ACCOUNTS, migration::UNFINISHED].contains(&name)
        || migration::is_deleted_account(name)
        || migration::place(name, &Folders::single(Path::new(""))).is_some()
}

fn split() -> Option<Folders> {
    let variable = |name: &str| std::env::var_os(name);
    #[cfg(unix)]
    return Folders::split_unix(variable);
    #[cfg(windows)]
    return Folders::split_windows(variable);
}

/// The single one of before January 2027.
fn old_folder() -> Option<PathBuf> {
    Some(user_folder()?.join(FOLDER))
}

fn user_folder() -> Option<PathBuf> {
    Some(match std::env::var_os("APPDATA") {
        Some(folder) => PathBuf::from(folder),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    })
}

/// Call before reading anything: the old folder stays in use while it holds data. A failure
/// stops everything: starting afresh would hide that data for good.
pub fn choose() -> Result<()> {
    adopt_old_folder()?;
    let chosen = match (old_folder(), split()) {
        (Some(old), Some(new)) => Some(choose_between(&old, new)?),
        (old, new) => new.or_else(|| old.map(|old| Folders::single(&old))),
    };
    let is_new = chosen == split();
    set_in_use(chosen);
    if is_new {
        prepare();
    }
    Ok(())
}

fn choose_between(old: &Path, new: Folders) -> Result<Folders> {
    let stays = !is_taken_over(&new)? && holds_data(old, &new)?;
    Ok(if stays { Folders::single(old) } else { new })
}

/// Whether the new folders are those that count.
fn is_taken_over(new: &Folders) -> Result<bool> {
    match fs::symlink_metadata(&new.accounts) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        known => known
            .map(|_| true)
            .with_context(|| format!("cannot look for {}", new.accounts.display())),
    }
}

/// Whether there is something to copy. Only by the names: the copy looks at what they are.
fn holds_data(old: &Path, new: &Folders) -> Result<bool> {
    let cannot_read = || format!("cannot read {}", old.display());
    let entries = match fs::read_dir(old) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(leads_nowhere(old)),
        entries => entries.with_context(cannot_read)?,
    };
    let this = old.canonicalize().with_context(cannot_read)?;
    for entry in entries {
        let name = entry.with_context(cannot_read)?.file_name();
        let place = name.to_str().and_then(|name| migration::place(name, new));
        // One that does not exist yet is another one. At worst, the copy finds nothing to do.
        let moves = |folder: &Path| {
            folder == new.accounts || folder.canonicalize().ok().as_ref() != Some(&this)
        };
        if place.is_some_and(moves) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Through a link, to a disk that is not there for now: the data may come back with it.
fn leads_nowhere(path: &Path) -> bool {
    path.ancestors()
        .any(|path| path.is_symlink() && !path.exists())
}

/// Call right after the claim, before anything else is read: moves from the old folder to the
/// new ones if nothing else can be writing there. `claimed`: as far as the system tells.
/// `false`: another one is open after all, so this one must close.
pub fn take_over(claimed: bool, another_is_open: impl FnOnce() -> bool) -> Result<bool> {
    let (Some(new), Some(chosen)) = (split(), in_use(Folders::clone)) else {
        return Ok(true);
    };
    let Some(old) = old_folder() else {
        create_or_say(&new.accounts);
        return Ok(true);
    };
    let settled = settle(&old, &new, claimed, another_is_open)?;
    let finish = || {
        if settled == new {
            migration::finish(&old, &new);
        }
    };
    if settled == chosen {
        finish();
        return Ok(true);
    }
    set_in_use(Some(settled.clone()));
    prepare();
    Ok(instance::follow(finish))
}

/// The folders to go on with. Once the accounts are in the new ones, what is written in the old
/// one is never read again. So they only go there when this Aaru is surely alone, even for
/// someone new: an older one that was closing may have saved its first data since `choose`.
fn settle(
    old: &Path,
    new: &Folders,
    claimed: bool,
    another_is_open: impl FnOnce() -> bool,
) -> Result<Folders> {
    if !is_taken_over(new)? && claimed && !another_is_open() {
        let started = if holds_data(old, new)? {
            migration::run(old, new)
        } else {
            create(&new.accounts)
        };
        if let Err(e) = started {
            eprintln!("still using {}: {e:#}", old.display());
        }
    }
    // Whatever happened above: another one may have done it meanwhile.
    Ok(if is_taken_over(new)? {
        new.clone()
    } else {
        Folders::single(old)
    })
}

/// The folders in use: not everything that writes there creates them.
fn prepare() {
    #[cfg(unix)]
    if older_socket().is_some()
        && absolute(|name| std::env::var_os(name), "XDG_RUNTIME_DIR").is_none()
    {
        eprintln!("XDG_RUNTIME_DIR is not set: the socket goes in the state folder");
    }
    for folder in [config(""), data(""), state(""), cache("")] {
        folder.iter().for_each(|folder| create_or_say(folder));
    }
}

fn create_or_say(folder: &Path) {
    if let Err(e) = create(folder) {
        eprintln!("{e:#}");
    }
}

/// Takes over the history and settings saved under the old name.
fn adopt_old_folder() -> Result<()> {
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
pub fn create(folder: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let created = builder.create(folder);
    created.with_context(|| format!("cannot create {}", folder.display()))
}
