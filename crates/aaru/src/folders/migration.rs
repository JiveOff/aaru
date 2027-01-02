//! From the single folder of before to those of the system. Nothing can bring this data back:
//! it is copied, one rename makes the copy count, and only then is the original deleted.
//! Stopped anywhere before the rename, it starts again from an old folder that is untouched.
//! Stopped after it, `finish` goes on with what is left to delete.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, DirEntry, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::{Folders, create, is_inside, is_same, is_same_file, links};
use crate::{accounts, settings, setup};

/// The accounts until the copy is complete, beside their final place.
pub(super) const UNFINISHED: &str = "accounts.new";

/// Among the accounts: what is left to delete from the old folder.
const COPIED: &str = "copied.json";

/// What can be had again, moved once the rest is safe.
const CACHED: [&str; 2] = [setup::IMAGES, "notebook"];

/// A file of the old folder, as it was when it was copied.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub(super) struct Copied {
    /// From the old folder.
    path: PathBuf,
    size: u64,
    /// In nanoseconds since 1970.
    modified: i64,
}

/// Copies what the old folder holds, and puts the new folders in use. On an error, they are
/// not, and the old one is as before.
pub fn run(old: &Path, new: &Folders) -> Result<()> {
    let copied = prepare(old, new)?;
    commit(old, new, &copied)
}

/// Everything before the rename. What is in the new folders until then is stale.
pub(super) fn prepare(old: &Path, new: &Folders) -> Result<Vec<Copied>> {
    let mut written = BTreeSet::new();
    // First: a path such as `missing/../.config` only leads to the old folder once it exists.
    for folder in [&new.config, &new.data, &new.state] {
        create_noting(folder, &mut written)?;
    }
    ensure_apart(old, new)?;
    copy_all(old, new, written).inspect_err(|_| discard(new))
}

/// Before anything is deleted: no copy is in use, and none goes among what is copied.
fn ensure_apart(old: &Path, new: &Folders) -> Result<()> {
    match fs::symlink_metadata(&new.accounts) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e).context("cannot look for the accounts"),
        Ok(_) => bail!("{} is already in use", new.accounts.display()),
    }
    ensure!(
        !is_inside(old, &new.data.join(UNFINISHED))?,
        "the old folder is where its copy goes"
    );
    for folder in [&new.config, &new.data, &new.state] {
        for path in folder.canonicalize()?.ancestors() {
            let name = path.file_name().and_then(|name| name.to_str());
            let (Some(above), true) = (path.parent(), name.is_some_and(is_of_accounts)) else {
                continue;
            };
            ensure!(
                !is_same(above, old)?,
                "{} is among the accounts",
                folder.display()
            );
        }
    }
    Ok(())
}

/// `written`: the folders with a new entry so far.
fn copy_all(old: &Path, new: &Folders, mut written: BTreeSet<PathBuf>) -> Result<Vec<Copied>> {
    let unfinished = Folders {
        accounts: new.data.join(UNFINISHED),
        ..new.clone()
    };
    let found = scan(old, new)?;
    unless_missing(fs::remove_dir_all(&unfinished.accounts))
        .context("cannot delete an unfinished copy")?;
    create_noting(&unfinished.accounts, &mut written)?;
    if !is_same(old, &new.data)? {
        forget_stale_secrets(&new.data)?;
    }
    for file in &found {
        let to = target(&file.path, &unfinished).context("no place for this file")?;
        let folder = to.parent().context("no folder")?;
        create_noting(folder, &mut written)?;
        written.insert(folder.into());
        copy(&old.join(&file.path), &to, file.size)
            .with_context(|| format!("cannot copy {}", file.path.display()))?;
    }
    let mut list = new_file(&unfinished.accounts.join(COPIED), false)?;
    list.write_all(&serde_json::to_vec(&found)?)?;
    list.sync_all()?;
    written.insert(unfinished.accounts);
    sync_folders(&written)?;
    Ok(found)
}

/// A full disk would also keep the old folder from being written.
fn discard(new: &Folders) {
    let _ = fs::remove_dir_all(new.data.join(UNFINISHED));
}

/// `written` also gets the folders in which this makes an entry.
fn create_noting(folder: &Path, written: &mut BTreeSet<PathBuf>) -> Result<()> {
    let missing = folder.ancestors().take_while(|folder| !folder.exists());
    written.extend(missing.filter_map(Path::parent).map(Path::to_path_buf));
    create(folder)
}

/// The rename, if the old folder still holds exactly what was copied.
pub(super) fn commit(old: &Path, new: &Folders, copied: &[Copied]) -> Result<()> {
    let rename = || {
        ensure!(
            scan(old, new)? == copied,
            "the old folder changed while it was copied"
        );
        fs::rename(new.data.join(UNFINISHED), &new.accounts).context("cannot rename the copy")
    };
    // Nothing may fail after the rename: the caller would go on with the old folder, and what
    // it writes there would be hidden at the next launch. So `finish` checks that it is on disk.
    rename().inspect_err(|_| discard(new))
}

/// Deletes what was copied from the old folder, and moves the images. Does nothing once it is
/// done, and ends what was interrupted.
pub fn finish(old: &Path, new: &Folders) {
    // As in `prepare`: without them, there is no telling whether one is the old folder.
    let folders = [&new.config, &new.data, &new.state, &new.cache];
    if let Err(e) = folders.into_iter().try_for_each(|folder| create(folder)) {
        eprintln!("{}: {e:#}", old.display());
        return;
    }
    let steps = [
        delete_copied(old, new).context("cannot delete what was copied"),
        delete_deleted_accounts(old, new).context("cannot delete a deleted account"),
        move_cache(old, new).context("cannot move the images"),
        delete_if_empty(old, new).context("cannot delete the old folder"),
    ];
    for e in steps.into_iter().filter_map(Result::err) {
        eprintln!("{}: {e:#}", old.display());
    }
}

/// The folder for this name of the old one. `None`: it is not ours, or it is not kept.
pub(super) fn place<'a>(name: &str, new: &'a Folders) -> Option<&'a Path> {
    match name {
        settings::FILE | "protocol.toml" | "tools.toml" => Some(&new.config),
        "stages.json" => Some(&new.data),
        "unknown.log" | setup::KEPT_AS_IS => Some(&new.state),
        _ if is_secret(Path::new(name)) => Some(&new.data),
        _ if is_of_accounts(name) => Some(&new.accounts),
        _ => None,
    }
}

/// The folder of an account, or a file from before they were told apart.
fn is_of_accounts(name: &str) -> bool {
    let aside = |known: &str, end: &str| Path::new(known).with_extension(end) == Path::new(name);
    name.parse::<u64>().is_ok()
        || accounts::ALL.iter().any(|known| {
            name == *known || aside(known, "damaged.json") || aside(known, "before-import.json")
        })
}

fn is_secret(path: &Path) -> bool {
    path.extension().is_some_and(|end| end == "secret")
}

/// `path`: from the old folder.
fn target(path: &Path, new: &Folders) -> Option<PathBuf> {
    let name = path.iter().next()?.to_str()?;
    Some(place(name, new)?.join(path))
}

/// Every file to copy, always in the same order. Those whose new folder is the old one stay.
/// An error if that folder does not exist: it could not be told.
fn scan(old: &Path, new: &Folders) -> Result<Vec<Copied>> {
    let cannot_read = |folder: &Path| format!("cannot read {}", folder.display());
    let mut found = Vec::new();
    for entry in fs::read_dir(old).with_context(|| cannot_read(old))? {
        let name = entry?.file_name();
        let Some(folder) = name.to_str().and_then(|name| place(name, new)) else {
            continue;
        };
        if links::is_ours(&old.join(&name)) {
            continue;
        }
        let whole = folder == new.accounts;
        if !whole {
            folder.metadata().with_context(|| cannot_read(folder))?;
        }
        if whole || !is_same(folder, old).with_context(|| cannot_read(folder))? {
            add(old, Path::new(&name), whole, &mut found)?;
        }
    }
    found.sort_unstable();
    Ok(found)
}

/// `whole`: a folder is expected here, with all it holds. Never what leads elsewhere: Aaru is
/// an administrator on Windows, and would copy what the player cannot read.
fn add(old: &Path, path: &Path, whole: bool, found: &mut Vec<Copied>) -> Result<()> {
    let full = old.join(path);
    let known =
        fs::symlink_metadata(&full).with_context(|| format!("cannot read {}", full.display()))?;
    if known.is_file() {
        found.push(Copied {
            path: path.into(),
            size: known.len(),
            modified: modified(&known)?,
        });
        return Ok(());
    }
    ensure!(
        known.is_dir() && whole,
        "{} is not a true file",
        full.display()
    );
    for entry in fs::read_dir(&full).with_context(|| format!("cannot read {}", full.display()))? {
        add(old, &path.join(entry?.file_name()), whole, found)?;
    }
    Ok(())
}

fn modified(known: &Metadata) -> Result<i64> {
    let time = known.modified()?;
    Ok(match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos())?,
        Err(before) => -i64::try_from(before.duration().as_nanos())?,
    })
}

/// A key that the player forgot after an unfinished copy must not come back. The other files
/// stay even if the original is gone: in a folder of settings elsewhere, they may not be ours.
fn forget_stale_secrets(data: &Path) -> Result<()> {
    for entry in entries(data)? {
        if is_secret(&entry.path()) {
            fs::remove_file(entry.path()).context("cannot delete an older key")?;
        }
    }
    Ok(())
}

/// With its time, by which the accounts are in order.
fn copy(from: &Path, to: &Path, size: u64) -> Result<()> {
    let mut source = File::open(from)?;
    let mut target = new_file(to, is_secret(to))?;
    ensure!(
        io::copy(&mut source, &mut target)? == size,
        "it changed while it was copied"
    );
    target.set_modified(source.metadata()?.modified()?)?;
    Ok(target.sync_all()?)
}

/// Replaces a stale one rather than writing into it: it can be a link to the original.
/// `closed`: to the other users, from the start.
fn new_file(path: &Path, closed: bool) -> io::Result<File> {
    unless_missing(fs::remove_file(path))?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if closed {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = closed;
    options.open(path)
}

/// Those written now have to succeed: whoever made an entry in a folder may also save it. Those
/// above are only tried, in case an interrupted attempt created them: some belong to the system,
/// such as `C:\Users`, and refuse it to the player.
fn sync_folders(written: &BTreeSet<PathBuf>) -> Result<()> {
    for folder in written {
        sync_folder(folder).with_context(|| format!("cannot save {}", folder.display()))?;
    }
    let above: BTreeSet<&Path> = written
        .iter()
        .flat_map(|folder| folder.ancestors())
        .collect();
    for folder in above
        .into_iter()
        .filter(|folder| !written.contains(*folder))
    {
        let _ = sync_folder(folder);
    }
    Ok(())
}

/// The names in it, which a file does not save with itself.
#[cfg(unix)]
fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

/// As on Unix, but Windows only opens a folder with this flag, and only saves what is open for
/// writing.
#[cfg(windows)]
fn sync_folder(folder: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt as _;

    use windows::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;

    let mut options = OpenOptions::new();
    options
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0);
    options.open(folder)?.sync_all()
}

/// The list goes last: until then, this can start again.
fn delete_copied(old: &Path, new: &Folders) -> Result<()> {
    let list = new.accounts.join(COPIED);
    let json = match fs::read(&list) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        json => json?,
    };
    let copied: Vec<Copied> = serde_json::from_slice(&json)?;
    // The rename itself. Without it on disk, the originals could be all that is left.
    sync_folder(&new.data)?;
    for file in &copied {
        delete_original(old, new, file).with_context(|| file.path.display().to_string())?;
    }
    for entry in entries(old)? {
        let ours = entry.file_name().to_str().is_some_and(is_of_accounts);
        if ours && entry.file_type()?.is_dir() {
            delete_empty_folders(&entry.path())?;
        }
    }
    Ok(fs::remove_file(list)?)
}

/// Spares one that an older version wrote since, and one that is now the copy itself: the
/// folders may have been linked or set otherwise after the copy.
fn delete_original(old: &Path, new: &Folders, file: &Copied) -> Result<()> {
    let original = old.join(&file.path);
    let known = match fs::symlink_metadata(&original) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        known => known?,
    };
    let unchanged =
        known.is_file() && known.len() == file.size && modified(&known)? == file.modified;
    let copy = target(&file.path, new).context("no place for this file")?;
    if unchanged && !is_same_file(&copy, &original)? && is_inside(&original, old)? {
        fs::remove_file(original)?;
    }
    Ok(())
}

/// Whether the old folder may still hold what was copied from it.
pub(super) fn is_cleaning(new: &Folders) -> bool {
    new.accounts.join(COPIED).exists()
}

/// An account of the old folder, to the new ones on another disk, once they are in use.
pub(super) fn move_account(old: &Path, name: &OsStr, new: &Folders) -> Result<()> {
    let unfinished = new.data.join(UNFINISHED);
    unless_missing(fs::remove_dir_all(&unfinished))?;
    let mut found = Vec::new();
    add(old, Path::new(name), true, &mut found)?;
    let mut written = BTreeSet::new();
    create_noting(&unfinished.join(name), &mut written)?;
    for file in &found {
        let to = unfinished.join(&file.path);
        let folder = to.parent().context("no folder")?;
        create_noting(folder, &mut written)?;
        written.insert(folder.into());
        copy(&old.join(&file.path), &to, file.size)?;
    }
    sync_folders(&written)?;
    fs::rename(unfinished.join(name), new.accounts.join(name))?;
    sync_folder(&new.accounts)?;
    fs::remove_dir(unfinished)?;
    Ok(fs::remove_dir_all(old.join(name))?)
}

fn delete_empty_folders(folder: &Path) -> io::Result<()> {
    for entry in entries(folder)? {
        if entry.file_type()?.is_dir() {
            delete_empty_folders(&entry.path())?;
        }
    }
    unless_used(fs::remove_dir(folder))
}

/// Those that the player deleted while Aaru was closing, or with an older version since. Nothing
/// else looks for them in the old folder.
fn delete_deleted_accounts(old: &Path, new: &Folders) -> Result<()> {
    if is_same(old, &new.accounts)? {
        return Ok(());
    }
    for entry in entries(old)? {
        let deleted = entry.file_name().to_str().is_some_and(is_deleted_account);
        if deleted && entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

/// As `accounts` names them: a UID, a dash and a date.
pub(super) fn is_deleted_account(name: &str) -> bool {
    name.strip_suffix(".deleted")
        .and_then(|name| name.split_once('-'))
        .is_some_and(|(uid, at)| uid.parse::<u64>().is_ok() && at.parse::<i64>().is_ok())
}

/// It ends by deleting where it copied from, which must then be elsewhere.
fn move_cache(old: &Path, new: &Folders) -> Result<()> {
    if is_same(old, &new.cache)? {
        return Ok(());
    }
    for name in CACHED {
        let (from, to) = (old.join(name), new.cache.join(name));
        if is_true_folder(&from) && !is_inside(&new.cache, &from)? && !is_inside(&to, &from)? {
            setup::move_images(&from, &to)?;
        }
    }
    Ok(())
}

fn delete_if_empty(old: &Path, new: &Folders) -> Result<()> {
    // A link was made by the player.
    if !is_true_folder(old) {
        return Ok(());
    }
    for folder in [
        &new.config,
        &new.data,
        &new.state,
        &new.cache,
        &new.accounts,
    ] {
        if is_same(folder, old)? {
            return Ok(());
        }
    }
    Ok(unless_used(fs::remove_dir(old))?)
}

/// None if there is no such folder.
pub(super) fn entries(folder: &Path) -> io::Result<Vec<DirEntry>> {
    match fs::read_dir(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        entries => entries?.collect(),
    }
}

pub(super) fn is_true_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|known| known.is_dir())
}

fn unless_missing(done: io::Result<()>) -> io::Result<()> {
    done.or_else(|e| match e.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
}

fn unless_used(done: io::Result<()>) -> io::Result<()> {
    unless_missing(done).or_else(|e| match e.kind() {
        ErrorKind::DirectoryNotEmpty => Ok(()),
        _ => Err(e),
    })
}
