//! An older Aaru looks for the accounts in the old folder. Started again after the move, it finds
//! them through these links: `<UID>` there leads to `accounts/<UID>`.
//!
//! Temporary: see "Links for older versions" in `docs/releases.md` for when this file goes.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::{fs, io};

use anyhow::{Context as _, Result};

use super::migration::{self, entries, is_true_folder};
use super::{ACCOUNTS, Folders, is_same};

/// The old folder and the new ones, once the accounts are linked.
static LINKED: OnceLock<(PathBuf, Folders)> = OnceLock::new();

/// At launch, once the new folders are in use and while nothing else can write in the old one.
pub(super) fn follow(old: &Path, new: &Folders) {
    if let Err(e) = adopt(old, new) {
        eprintln!("an account stays in {}: {e:#}", old.display());
    }
    refresh_or_say(old, new);
    let _ = LINKED.set((old.into(), new.clone()));
}

/// Call when this account is first played: an older Aaru would otherwise start it afresh.
pub fn add(uid: u64) {
    if let Some((old, new)) = LINKED.get() {
        super::create_or_say(&new.accounts.join(uid.to_string()));
        refresh_or_say(old, new);
    }
}

/// Call when an account was deleted. An older Aaru saves nothing through a link that leads
/// nowhere, and does not say so.
pub fn refresh_used() {
    if let Some((old, new)) = LINKED.get() {
        refresh_or_say(old, new);
    }
}

/// Aaru works as well without them: on Windows, they cannot lead to another computer.
fn refresh_or_say(old: &Path, new: &Folders) {
    if let Err(e) = refresh(old, new) {
        eprintln!("older versions may not find the accounts: {e:#}");
    }
}

/// One link for each account, and none that leads nowhere.
pub(super) fn refresh(old: &Path, new: &Folders) -> Result<()> {
    if !old.is_dir() || is_same(old, &new.accounts)? {
        return Ok(());
    }
    for entry in entries(old)? {
        let link = entry.path();
        if is_ours(&link) && !link.exists() {
            remove(&link).with_context(|| format!("cannot delete {}", link.display()))?;
        }
    }
    for entry in entries(&new.accounts)? {
        let account = entry.path();
        if !is_account(&account) || !is_true_folder(&account) {
            continue;
        }
        let link = old.join(entry.file_name());
        if is_true_folder(&link) {
            // Only if it is empty.
            let _ = fs::remove_dir(&link);
        }
        if fs::symlink_metadata(&link).is_err() {
            make(&account, &link).with_context(|| format!("cannot link {}", link.display()))?;
        }
    }
    Ok(())
}

/// Moves the accounts that were first played in an older Aaru since the move.
fn adopt(old: &Path, new: &Folders) -> Result<()> {
    // What is left there can also be what was copied, until it is all deleted.
    if is_same(old, &new.accounts)? || migration::is_cleaning(new) {
        return Ok(());
    }
    for entry in entries(old)? {
        let from = entry.path();
        let to = new.accounts.join(entry.file_name());
        if !is_account(&from) || !is_true_folder(&from) || fs::symlink_metadata(&to).is_ok() {
            continue;
        }
        match fs::rename(&from, &to) {
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                migration::move_account(old, &entry.file_name(), new)
            }
            moved => Ok(moved?),
        }
        .with_context(|| format!("cannot move {}", from.display()))?;
    }
    Ok(())
}

fn is_account(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.parse::<u64>().is_ok())
}

/// Whether Aaru made this link, even for folders that are not used any more. The player may have
/// made others, to keep an account on another disk.
pub(super) fn is_ours(path: &Path) -> bool {
    let Some(name) = path.file_name().filter(|_| is_account(path)) else {
        return false;
    };
    fs::read_link(path).is_ok_and(|to| to.ends_with(Path::new(ACCOUNTS).join(name)))
}

#[cfg(unix)]
fn make(account: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(account, link)
}

/// A junction: unlike a symbolic link, everyone can make one.
#[cfg(windows)]
fn make(account: &Path, link: &Path) -> io::Result<()> {
    std::os::windows::fs::junction_point(account, link).inspect_err(|_| {
        // It starts as an empty folder.
        let _ = fs::remove_dir(link);
    })
}

/// Never what it leads to.
fn remove(link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return fs::remove_file(link);
    #[cfg(windows)]
    return fs::remove_dir(link);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Place, a_player, names, write};
    use super::super::{holds_data, settle};
    use super::*;

    const ONE: &str = "800000001";
    const TWO: &str = "800000002";

    /// The data of a player, moved and linked.
    fn moved(name: &str) -> (Place, PathBuf, Folders) {
        let place = a_player(name);
        let (old, new) = (place.old(), place.folders(&[]));
        migration::run(&old, &new).unwrap();
        migration::finish(&old, &new);
        adopt(&old, &new).unwrap();
        refresh(&old, &new).unwrap();
        (place, old, new)
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn an_older_one_finds_the_accounts_and_saves_in_them() {
        let (_place, old, new) = moved("links");
        for uid in [ONE, TWO] {
            assert!(is_ours(&old.join(uid)));
        }
        let file = Path::new(ONE).join("account.json");
        assert_eq!(read(&old.join(&file)), read(&new.accounts.join(&file)));
        write(&old.join(&file), "saved by an older one");
        assert_eq!(read(&new.accounts.join(&file)), "saved by an older one");
    }

    #[test]
    fn a_missing_link_comes_back_and_a_dead_one_goes() {
        let (_place, old, new) = moved("links-again");
        remove(&old.join(ONE)).unwrap();
        fs::remove_dir_all(new.accounts.join(TWO)).unwrap();
        refresh(&old, &new).unwrap();
        assert!(is_ours(&old.join(ONE)) && old.join(ONE).exists());
        assert!(fs::symlink_metadata(old.join(TWO)).is_err());
        // An interrupted one on Windows.
        remove(&old.join(ONE)).unwrap();
        fs::create_dir(old.join(ONE)).unwrap();
        refresh(&old, &new).unwrap();
        assert!(is_ours(&old.join(ONE)));
    }

    #[test]
    fn what_an_older_one_deletes_is_only_the_link() {
        let (_place, old, new) = moved("links-deleted");
        // As it does for an account, then for everything.
        let aside = old.join(format!("{ONE}-1700000000000.deleted"));
        fs::rename(old.join(ONE), &aside).unwrap();
        fs::remove_dir_all(&aside).unwrap();
        fs::remove_dir_all(&old).unwrap();
        for file in [format!("{ONE}/account.json"), format!("{TWO}/wishes.json")] {
            assert_eq!(
                read(&new.accounts.join(&file)),
                format!("what {file} holds")
            );
        }
        // Nothing is linked where there is no old folder.
        refresh(&old, &new).unwrap();
        assert!(!old.exists());
    }

    #[test]
    fn links_are_not_data_to_move() {
        let (place, old, new) = moved("links-ignored");
        assert!(!holds_data(&old, &new).unwrap());
        migration::finish(&old, &new);
        assert!(is_ours(&old.join(ONE)));
        // Other new folders, as in a check: the links lead to those of before, and stay so.
        let elsewhere = place.old().join("../../elsewhere");
        let other = place.folders(&[("XDG_DATA_HOME", &elsewhere)]);
        assert!(!holds_data(&old, &other).unwrap());
        assert_eq!(settle(&old, &other, true, || false).unwrap(), other);
        assert!(names(&other.accounts).is_empty());
        refresh(&old, &other).unwrap();
        assert!(old.join(ONE).join("account.json").exists());
        // With data to move beside them, only that is moved.
        fs::remove_dir(&other.accounts).unwrap();
        write(&old.join("800000005/account.json"), "new");
        migration::run(&old, &other).unwrap();
        assert_eq!(names(&other.accounts), ["800000005", "copied.json"]);
    }

    #[test]
    fn a_link_of_the_player_is_not_ours() {
        let (place, old, new) = moved("links-of-player");
        let disk = place.old().join("../../disk/genshin");
        write(&disk.join("account.json"), "on another disk");
        make(&disk, &old.join("800000007")).unwrap();
        assert!(!is_ours(&old.join("800000007")));
        assert!(holds_data(&old, &new).unwrap());
        fs::remove_dir_all(&disk).unwrap();
        refresh(&old, &new).unwrap();
        assert!(fs::symlink_metadata(old.join("800000007")).is_ok());
    }

    #[test]
    fn an_account_first_played_in_an_older_one_is_moved() {
        let (_place, old, new) = moved("links-adopted");
        let (five, six) = ("800000005/account.json", "800000006/fights/1.json");
        write(&old.join(five), "five");
        adopt(&old, &new).unwrap();
        // From one disk to another.
        write(&old.join(six), "six");
        migration::move_account(&old, "800000006".as_ref(), &new).unwrap();
        for (file, text) in [(five, "five"), (six, "six")] {
            assert_eq!(read(&new.accounts.join(file)), text);
            assert!(!old.join(file).exists());
        }
        assert!(!new.data.join(migration::UNFINISHED).exists());
        refresh(&old, &new).unwrap();
        assert_eq!(read(&old.join(six)), "six");
    }

    #[test]
    fn an_account_on_both_sides_is_left_alone() {
        let (_place, old, new) = moved("links-both");
        remove(&old.join(ONE)).unwrap();
        let file = Path::new(ONE).join("account.json");
        write(&old.join(&file), "another");
        adopt(&old, &new).unwrap();
        refresh(&old, &new).unwrap();
        assert_eq!(read(&old.join(&file)), "another");
        assert_ne!(read(&new.accounts.join(&file)), "another");
        // Nor what could be a copied original that is not deleted yet.
        write(&new.accounts.join("copied.json"), "[]");
        write(&old.join("800000005/account.json"), "five");
        adopt(&old, &new).unwrap();
        assert!(!new.accounts.join("800000005").exists());
    }
}
