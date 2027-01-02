//! The files of an account.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{fs, io};

use aaru_core::account::roster::Roster;
use aaru_core::account::sessions::Sessions;
use aaru_core::account::{Account, Profile};
use aaru_core::combat::marks::Marks;
use aaru_core::combat::{Fight, fight_store, history};
use aaru_core::wishes::gifts::Gifts;
use aaru_core::wishes::ledger::Ledger;
use aaru_core::wishes::{History, wish_files};
use chrono::Local;
use serde::de::DeserializeOwned;

use super::{
    ACCOUNT, ALERTS, ALL, FIGHTS, GIFTS, HISTORY, LEDGER, MARKS, ROSTER, SESSIONS, WISHES,
};
use crate::alerts::{Alert, Said};
use crate::engine::KEPT_HISTORY;
use crate::{folders, settings};

/// End of the name of a folder that is being deleted.
const DELETED: &str = ".deleted";

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    /// `None` for the data saved before accounts were told apart.
    pub uid: Option<u64>,
    pub profile: Option<Profile>,
    used: SystemTime,
}

/// A file of this account; see `Saved::uid`.
pub fn file(uid: Option<u64>, name: &str) -> Option<PathBuf> {
    Some(folders::accounts()?.join(within(uid, name)))
}

fn within(uid: Option<u64>, name: &str) -> String {
    uid.map_or_else(|| name.to_owned(), |uid| format!("{uid}/{name}"))
}

pub(super) fn read<T: DeserializeOwned + Default>(path: Option<PathBuf>) -> T {
    path.and_then(|path| fs::read(path).ok())
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

/// What is left to save, to be written without holding the model.
#[derive(Default)]
pub struct Files {
    pub files: Vec<(PathBuf, Vec<u8>)>,
    pub fights: Option<(PathBuf, Vec<Fight>)>,
}

/// Failing is not serious: the game sends the files again, and the totals of the
/// fights are saved separately.
pub fn write(files: Files) {
    for (path, json) in files.files {
        let _ = path.parent().map(fs::create_dir_all);
        let _ = fs::write(path, json);
    }
    if let Some((folder, fights)) = files.fights {
        for fight in fights {
            let _ = fight_store::save(&folder, &fight);
        }
    }
}

/// Deletes the details of the fights older than this many days, for every account;
/// 0 keeps them all. Those of the fights the player deleted go after a while, those
/// of the pinned ones never. The totals stay.
pub fn delete_old_fights(days: u32) {
    if let Some(folder) = folder() {
        delete_outdated(&folder, days, Local::now().timestamp_millis());
    }
}

pub(super) fn delete_outdated(folder: &Path, days: u32, now: i64) {
    for saved in list(folder) {
        // Without knowing which fights are pinned, better keep them all.
        let Ok(marks) = Marks::load(&folder.join(within(saved.uid, MARKS))) else {
            continue;
        };
        let fights = folder.join(within(saved.uid, FIGHTS));
        fight_store::delete_if(&fights, |at| marks.is_outdated(at, days, now));
    }
}

pub(super) fn saved_sessions(uid: Option<u64>) -> Sessions {
    file(uid, SESSIONS).map_or_else(Sessions::default, |path| Sessions::load(&path))
}

pub(super) fn saved_marks(uid: Option<u64>) -> Marks {
    let marks = file(uid, MARKS).and_then(|path| Marks::load(&path).ok());
    marks.unwrap_or_default()
}

pub(super) fn saved_fights(uid: Option<u64>) -> BTreeSet<i64> {
    file(uid, FIGHTS).map_or_else(BTreeSet::new, |folder| fight_store::list(&folder))
}

pub fn saved_wishes(uid: u64) -> io::Result<History> {
    let path = file(Some(uid), WISHES);
    let mut history = path.map_or_else(|| Ok(History::default()), |path| History::load(&path))?;
    wish_files::identify(&mut history);
    Ok(history)
}

pub(super) fn saved_gifts(uid: Option<u64>) -> io::Result<Gifts> {
    file(uid, GIFTS).map_or_else(|| Ok(Gifts::default()), |path| Gifts::load(&path))
}

/// So that this deadline is not said again. Its account may have been deleted since.
pub fn note_alert(alert: &Alert) {
    let path = file(Some(alert.uid), ALERTS);
    let Some(path) = path.filter(|path| path.parent().is_some_and(Path::is_dir)) else {
        return;
    };
    let mut said: Said = read(Some(path.clone()));
    said.insert(alert.kind.into(), alert.deadline);
    if let Ok(json) = serde_json::to_vec(&said) {
        write(Files {
            files: vec![(path, json)],
            fights: None,
        });
    }
}

pub fn saved_ledger(uid: u64) -> io::Result<Ledger> {
    file(Some(uid), LEDGER).map_or_else(|| Ok(Ledger::default()), |path| Ledger::load(&path))
}

/// What the player would lose with this account, and could not get back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holding {
    pub wishes: usize,
    pub fights: usize,
}

pub fn holding(uid: Option<u64>) -> Holding {
    let wishes = file(uid, WISHES).and_then(|path| History::load(&path).ok());
    let marks = saved_marks(uid);
    let fights = file(uid, HISTORY).map(|path| history::load(&path, KEPT_HISTORY));
    let fights = fights.unwrap_or_default();
    Holding {
        wishes: wishes.map_or(0, |history| history.wishes.len()),
        fights: fights.iter().filter(|f| !marks.is_deleted(f.at)).count(),
    }
}

/// Renames the folder of an account, which is then as good as deleted, and gives its new
/// name. All or nothing: on Windows, this fails if one of its files is open.
pub(super) fn set_aside(folder: &Path, uid: Option<u64>) -> io::Result<PathBuf> {
    let now = Local::now().timestamp_millis();
    let aside = folder.join(format!("{}-{now}{DELETED}", uid.unwrap_or_default()));
    if let Some(uid) = uid {
        fs::rename(folder.join(uid.to_string()), &aside)?;
        return Ok(aside);
    }
    // The folders of the accounts are beside these files, and the settings too in the old folder.
    fs::create_dir(&aside)?;
    let mut moved = Vec::new();
    for name in ALL {
        match fs::rename(folder.join(name), aside.join(name)) {
            Ok(()) => moved.push(name),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                for name in moved {
                    let _ = fs::rename(aside.join(name), folder.join(name));
                }
                let _ = fs::remove_dir(&aside);
                return Err(e);
            }
        }
    }
    Ok(aside)
}

/// Deletes what `set_aside` left, if Aaru was closed too early.
pub fn finish_deleting() {
    if let Some(folder) = folder() {
        delete_set_aside(&folder);
    }
}

pub(super) fn delete_set_aside(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = name.to_str().and_then(|name| {
            let (uid, at) = name.strip_suffix(DELETED)?.split_once('-')?;
            uid.parse::<u64>().ok().zip(at.parse::<i64>().ok())
        });
        if ours.is_some() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Nothing was ever saved here: neither settings nor an account.
pub fn first_launch() -> bool {
    let paths = folders::config(settings::FILE).zip(folder());
    paths.is_some_and(|(settings, accounts)| nothing_saved(&settings, &accounts))
}

pub(super) fn nothing_saved(settings: &Path, accounts: &Path) -> bool {
    !settings.exists() && list(accounts).is_empty()
}

pub(super) fn list(folder: &Path) -> Vec<Saved> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let uids = entries.filter_map(|e| e.file_name().to_str()?.parse::<u64>().ok());
    let mut found: Vec<Saved> = uids
        .map(Some)
        .chain([None])
        .filter_map(|uid| {
            let path = |name: &str| folder.join(within(uid, name));
            let dates = [ROSTER, ACCOUNT, HISTORY, WISHES]
                .iter()
                .filter_map(|name| path(name).metadata().ok()?.modified().ok());
            Some(Saved {
                uid,
                used: dates.max()?,
                profile: read::<Account>(Some(path(ACCOUNT))).profile,
            })
        })
        .collect();
    found.sort_by_key(|saved| std::cmp::Reverse(saved.used));
    found
}

/// Gives the data saved before accounts were told apart to the account it comes
/// from: same nickname, and a character in common. Otherwise it stays where it
/// is.
pub(super) fn adopt(folder: &Path, uid: u64, nickname: Option<&str>, roster: &Roster) {
    let account: Account = read(Some(folder.join(ACCOUNT)));
    let characters: Roster = read(Some(folder.join(ROSTER)));
    let same = account
        .profile
        .is_some_and(|p| Some(&*p.nickname) == nickname)
        && characters.overlaps(roster);
    let files = [ROSTER, ACCOUNT, HISTORY, MARKS];
    let target = folder.join(uid.to_string());
    if !same || files.iter().any(|name| target.join(name).exists()) {
        return;
    }
    let _ = fs::create_dir_all(&target);
    for name in files {
        let _ = fs::rename(folder.join(name), target.join(name));
    }
}

pub(super) fn folder() -> Option<PathBuf> {
    folders::accounts()
}
