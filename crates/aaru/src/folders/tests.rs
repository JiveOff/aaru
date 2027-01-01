use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use super::*;

/// A folder of this test alone, deleted with it.
pub(crate) struct Place(PathBuf);

impl Place {
    /// Numbered: tests run at the same time, and several can give the same name.
    pub(crate) fn new(name: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let (process, number) = (std::process::id(), MADE.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(format!("aaru-{name}-{process}-{number}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// The old folder.
    pub(crate) fn old(&self) -> PathBuf {
        self.0.join(".config").join(FOLDER)
    }

    pub(crate) fn write(&self, name: &str, text: &str) {
        write(&self.old().join(name), text);
    }

    /// The new folders, with these variables beside `HOME`.
    pub(crate) fn folders(&self, set: &[(&str, &Path)]) -> Folders {
        let mut set = set.to_vec();
        set.push(("HOME", &self.0));
        Folders::split_unix(variables(&set)).unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn variables(set: &[(&str, &Path)]) -> impl Fn(&str) -> Option<OsString> {
    let set: BTreeMap<String, OsString> = set
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.as_os_str().to_owned()))
        .collect();
    move |name| set.get(name).cloned()
}

/// Dated in the past, each differently, so that a time that is lost shows.
pub(crate) fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    let length = path.as_os_str().len() + text.len();
    let age = Duration::from_secs(86_400 + 60 * length as u64);
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - age).unwrap();
}

fn read(path: impl AsRef<Path>) -> String {
    let path = path.as_ref();
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every file in there, with what it holds and its time.
pub(crate) fn content(folder: &Path) -> BTreeMap<PathBuf, (String, SystemTime)> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = PathBuf::from(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            let inside = content(&entry.path()).into_iter();
            found.extend(inside.map(|(path, file)| (name.join(path), file)));
        } else {
            let time = entry.metadata().unwrap().modified().unwrap();
            found.insert(name, (read(entry.path()), time));
        }
    }
    found
}

/// Another text of the same size: only the time tells that it changed.
fn rewritten(name: &str) -> String {
    format!("what {name} holds").to_uppercase()
}

/// What `run` noted as copied, and that `finish` may then delete.
fn is_listed(name: &str, new: &Folders) -> bool {
    read(new.accounts.join("copied.json")).contains(&format!("\"{name}\""))
}

pub(crate) fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn keeps_what_the_old_name_saved() {
    let user = std::env::temp_dir().join(format!("aaru-{}", std::process::id()));
    let write = |folder: &str, text: &str| {
        fs::create_dir_all(user.join(folder)).unwrap();
        fs::write(user.join(folder).join("history.jsonl"), text).unwrap();
    };
    let read = || fs::read_to_string(user.join(FOLDER).join("history.jsonl")).unwrap();
    write(OLD_FOLDER, "old");
    adopt(&user).unwrap();
    assert_eq!(read(), "old");
    assert!(!user.join(OLD_FOLDER).exists());
    // Already taken over: nothing is overwritten.
    write(OLD_FOLDER, "other");
    adopt(&user).unwrap();
    assert_eq!(read(), "old");
    fs::remove_dir_all(&user).unwrap();
}

#[test]
fn places_of_the_same_name_are_apart() {
    let (one, other) = (Place::new("twice"), Place::new("twice"));
    assert_ne!(one.0, other.0);
    drop(other);
    assert!(one.0.exists());
}

#[test]
fn unix_folders_follow_the_variables() {
    let root = std::env::temp_dir();
    let folders = Folders::split_unix(variables(&[
        ("HOME", &root.join("home")),
        ("XDG_CONFIG_HOME", &root.join("config")),
        ("XDG_DATA_HOME", &root.join("data")),
        ("XDG_STATE_HOME", &root.join("state")),
        ("XDG_CACHE_HOME", &root.join("cache")),
        ("XDG_RUNTIME_DIR", &root.join("run")),
    ]))
    .unwrap();
    assert_eq!(folders.config, root.join("config/Aaru"));
    assert_eq!(folders.data, root.join("data/Aaru"));
    assert_eq!(folders.state, root.join("state/Aaru"));
    assert_eq!(folders.cache, root.join("cache/Aaru"));
    assert_eq!(folders.accounts, root.join("data/Aaru/accounts"));
    assert!(!folders.is_single());
    #[cfg(unix)]
    assert_eq!(folders.socket.parent().unwrap(), root.join("run/Aaru"));
}

#[test]
fn unix_folders_are_in_the_home_folder_without_usable_variables() {
    let home = std::env::temp_dir().join("home");
    let with = |value: Option<&str>| {
        let mut set = vec![("HOME", home.as_path())];
        for name in [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ] {
            set.extend(value.map(|value| (name, Path::new(value))));
        }
        Folders::split_unix(variables(&set)).unwrap()
    };
    for folders in [with(None), with(Some("")), with(Some("some/folder"))] {
        assert_eq!(folders.config, home.join(".config/Aaru"));
        assert_eq!(folders.data, home.join(".local/share/Aaru"));
        assert_eq!(folders.state, home.join(".local/state/Aaru"));
        assert_eq!(folders.cache, home.join(".cache/Aaru"));
        assert_eq!(folders.accounts, folders.data.join("accounts"));
        #[cfg(unix)]
        assert_eq!(folders.socket.parent().unwrap(), folders.state);
    }
    assert_eq!(Folders::split_unix(|_| None), None);
}

#[cfg(unix)]
#[test]
fn another_folder_of_data_has_another_socket() {
    let root = std::env::temp_dir();
    let socket = |data: &str| {
        let (data, run) = (root.join(data), root.join("run"));
        let set = [
            ("HOME", root.as_path()),
            ("XDG_DATA_HOME", &data),
            ("XDG_RUNTIME_DIR", &run),
        ];
        Folders::split_unix(variables(&set)).unwrap().socket
    };
    assert_eq!(socket("one"), socket("one"));
    assert_ne!(socket("one"), socket("other"));
    assert_eq!(socket("one").extension().unwrap(), "sock");
}

#[test]
fn windows_keeps_only_the_settings_in_appdata() {
    let root = std::env::temp_dir();
    let (roaming, local) = (root.join("Roaming"), root.join("Local"));
    let both = [
        ("APPDATA", roaming.as_path()),
        ("LOCALAPPDATA", local.as_path()),
    ];
    let folders = Folders::split_windows(variables(&both)).unwrap();
    assert_eq!(folders.config, roaming.join("Aaru"));
    let local = local.join("Aaru");
    assert_eq!(folders.data, local.join("data"));
    assert_eq!(folders.state, local.join("state"));
    assert_eq!(folders.cache, local.join("cache"));
    assert_eq!(folders.accounts, local.join("data").join("accounts"));
    assert!(!folders.is_single());
}

#[test]
fn windows_without_localappdata_uses_appdata() {
    let roaming = std::env::temp_dir().join("Roaming");
    for local in [None, Some(""), Some("some/folder")] {
        let mut set = vec![("APPDATA", roaming.as_path())];
        set.extend(local.map(|local| ("LOCALAPPDATA", Path::new(local))));
        let folders = Folders::split_windows(variables(&set)).unwrap();
        assert_eq!(folders.config, roaming.join("Aaru"));
        assert_eq!(folders.data, roaming.join("Aaru").join("data"));
        assert_eq!(folders.accounts, folders.data.join("accounts"));
    }
    assert_eq!(Folders::split_windows(|_| None), None);
}

#[test]
fn a_single_folder_holds_everything_as_before() {
    let old = std::env::temp_dir().join("Aaru");
    let folders = Folders::single(&old);
    for folder in [
        &folders.config,
        &folders.data,
        &folders.state,
        &folders.cache,
        &folders.accounts,
    ] {
        assert_eq!(folder, &old);
    }
    assert!(folders.is_single());
    #[cfg(unix)]
    assert_eq!(folders.socket, old.join("aaru.sock"));
}

/// What `a_player` has of each kind, and where it goes.
const ACCOUNTS: [&str; 7] = [
    "800000001/account.json",
    "800000001/fights/1700000000000.json",
    "800000002/wishes.json",
    "800000002/wishes.damaged.json",
    "history.jsonl",
    "wishes.before-import.json",
    "fights/1600000000000.json",
];
const DATA: [&str; 2] = ["stages.json", "teyvat.secret"];
const STATE: [&str; 2] = ["unknown.log", "not-installed.txt"];
const CONFIG: [&str; 3] = ["settings.toml", "protocol.toml", "tools.toml"];

pub(crate) fn a_player(name: &str) -> Place {
    let place = Place::new(name);
    for name in [&ACCOUNTS[..], &DATA, &STATE, &CONFIG].concat() {
        place.write(name, &format!("what {name} holds"));
    }
    place
}

#[test]
fn everything_goes_to_its_new_folder_with_its_time() {
    let place = a_player("everything");
    let (old, new) = (place.old(), place.folders(&[]));
    place.write("800000003-1700000000000.deleted/account.json", "deleted");
    place.write("mine.deleted/notes.txt", "of the player");
    place.write("images/a/icon.png", "image");
    place.write("notebook/list.json", "list");
    let before = content(&old);

    migration::run(&old, &new).unwrap();
    assert_eq!(content(&old), before);
    let arrived = |folder: &Path, names: &[&str]| {
        let found = content(folder);
        for name in names {
            let name = Path::new(name);
            assert_eq!(found.get(name), before.get(name), "{}", name.display());
        }
    };
    arrived(&new.accounts, &ACCOUNTS);
    arrived(&new.data, &DATA);
    arrived(&new.state, &STATE);
    // Those of the accounts, and the list of what was copied.
    assert_eq!(content(&new.accounts).len(), ACCOUNTS.len() + 1);
    assert_eq!(
        names(&new.data),
        ["accounts", "stages.json", "teyvat.secret"]
    );

    migration::finish(&old, &new);
    let left = [
        "mine.deleted",
        "protocol.toml",
        "settings.toml",
        "tools.toml",
    ];
    assert_eq!(names(&old), left);
    assert_eq!(content(&new.accounts).len(), ACCOUNTS.len());
    arrived(&new.accounts, &ACCOUNTS);
    arrived(&new.config, &CONFIG);
    assert_eq!(read(new.cache.join("images/a/icon.png")), "image");
    assert_eq!(read(new.cache.join("notebook/list.json")), "list");
}

#[test]
fn a_config_folder_elsewhere_gets_the_settings() {
    let place = a_player("elsewhere");
    let elsewhere = place.0.join("elsewhere");
    let (old, new) = (
        place.old(),
        place.folders(&[("XDG_CONFIG_HOME", &elsewhere)]),
    );
    let before = content(&old);
    write(&new.config.join("settings.toml"), "stale");
    migration::run(&old, &new).unwrap();
    assert_eq!(content(&old), before);
    migration::finish(&old, &new);
    let after = content(&new.config);
    for name in CONFIG {
        assert_eq!(after.get(Path::new(name)), before.get(Path::new(name)));
    }
    assert!(!old.exists());
}

#[test]
fn a_new_attempt_takes_what_changed_since_the_failed_one() {
    let place = a_player("attempts");
    let elsewhere = place.0.join("elsewhere");
    let (old, new) = (
        place.old(),
        place.folders(&[("XDG_CONFIG_HOME", &elsewhere)]),
    );
    // Stopped just before it was done.
    migration::prepare(&old, &new).unwrap();
    assert!(new.data.join("accounts.new").is_dir());
    assert!(!new.accounts.exists());
    place.write("settings.toml", "changed");
    place.write("800000001/account.json", "changed too");
    fs::remove_dir_all(old.join("800000002")).unwrap();
    fs::remove_file(old.join("teyvat.secret")).unwrap();

    migration::run(&old, &new).unwrap();
    assert!(!new.data.join("accounts.new").exists());
    assert_eq!(read(new.config.join("settings.toml")), "changed");
    assert_eq!(
        read(new.accounts.join("800000001/account.json")),
        "changed too"
    );
    assert!(!new.accounts.join("800000002").exists());
    // The player forgot this key in between.
    assert!(!new.data.join("teyvat.secret").exists());
}

#[test]
fn what_changes_during_the_copy_stops_it() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 4] = [
        ("changed", |old| {
            write(&old.join("history.jsonl"), "changed")
        }),
        ("rewritten", |old| {
            write(&old.join("history.jsonl"), &rewritten("history.jsonl"));
        }),
        ("added", |old| write(&old.join("800000001/new.json"), "new")),
        ("removed", |old| {
            fs::remove_file(old.join("stages.json")).unwrap();
        }),
    ];
    for (name, change) in changes {
        let place = a_player(name);
        let (old, new) = (place.old(), place.folders(&[]));
        let copied = migration::prepare(&old, &new).unwrap();
        change(&old);
        let before = content(&old);
        assert!(migration::commit(&old, &new, &copied).is_err(), "{name}");
        assert!(!new.accounts.exists());
        assert_eq!(content(&old), before);
    }
}

#[test]
fn a_failed_attempt_leaves_only_the_old_folder() {
    let place = a_player("failed");
    let (old, new) = (place.old(), place.folders(&[]));
    let before = content(&old);
    // Nothing can be written there, and the accounts are copied before.
    fs::create_dir_all(new.state.join("unknown.log")).unwrap();
    assert!(migration::run(&old, &new).is_err());
    assert!(names(&new.data).contains(&"stages.json".into()));
    assert!(!new.data.join("accounts.new").exists());
    assert!(!new.accounts.exists());
    assert_eq!(content(&old), before);
}

#[test]
fn an_empty_old_folder_goes_unless_it_is_in_use() {
    for (config, kept) in [(".config", true), ("elsewhere", false)] {
        let place = Place::new("empty");
        place.write("history.jsonl", "fights");
        let config = place.0.join(config);
        let (old, new) = (place.old(), place.folders(&[("XDG_CONFIG_HOME", &config)]));
        migration::run(&old, &new).unwrap();
        migration::finish(&old, &new);
        assert!(names(&old).is_empty());
        assert_eq!(old.exists(), kept);
    }
}

#[test]
fn deleted_accounts_go_without_a_migration() {
    let place = Place::new("deleted");
    let (old, new) = (place.old(), place.folders(&[]));
    let deleted = "800000003-1700000000000.deleted";
    place.write(&format!("{deleted}/fights/1.json"), "deleted");
    place.write("800000001/account.json", "kept");
    place.write("mine.deleted/notes.txt", "of the player");
    #[cfg(unix)]
    symlink(old.join("800000001"), old.join("800000004-1.deleted")).unwrap();
    let mut beside = names(&old);
    beside.retain(|name| name != deleted);
    // With the accounts still there, this is for `accounts` to do.
    let accounts = old.clone();
    migration::finish(
        &old,
        &Folders {
            accounts,
            ..new.clone()
        },
    );
    assert!(old.join(deleted).exists());
    migration::finish(&old, &new);
    assert_eq!(names(&old), beside);
    assert_eq!(read(old.join("800000001/account.json")), "kept");
}

#[test]
fn a_migration_is_done_only_once() {
    let place = a_player("once");
    let (old, new) = (place.old(), place.folders(&[]));
    write(&new.accounts.join("800000001/account.json"), "in use");
    write(&new.data.join("stages.json"), "in use");
    let before = content(&new.data);
    assert!(migration::run(&old, &new).is_err());
    assert_eq!(content(&new.data), before);
}

#[test]
fn an_interrupted_cleaning_ends_when_run_again() {
    let place = a_player("cleaning");
    let (old, new) = (place.old(), place.folders(&[]));
    migration::run(&old, &new).unwrap();
    // Stopped after the first ones. Then an older version wrote one of the others, and the
    // new one wrote its own copy.
    fs::remove_dir_all(old.join("800000001")).unwrap();
    let since = rewritten("800000002/wishes.json");
    place.write("800000002/wishes.json", &since);
    write(&new.accounts.join("history.jsonl"), "in use");

    migration::finish(&old, &new);
    assert_eq!(
        names(&old),
        ["800000002", "protocol.toml", "settings.toml", "tools.toml"]
    );
    assert_eq!(names(&old.join("800000002")), ["wishes.json"]);
    assert_eq!(read(old.join("800000002/wishes.json")), since);
    let kept = read(new.accounts.join("800000002/wishes.json"));
    assert_eq!(kept, "what 800000002/wishes.json holds");
    assert_eq!(read(new.accounts.join("history.jsonl")), "in use");
    assert!(!new.accounts.join("copied.json").exists());
    let before = (content(&old), content(&new.data));
    migration::finish(&old, &new);
    assert_eq!((content(&old), content(&new.data)), before);
}

/// `XDG_DATA_HOME` and the others can name the old folder, or change between two launches.
#[test]
fn a_new_folder_that_is_the_old_one_keeps_its_files() {
    let place = a_player("same");
    place.write("images/icon.png", "image");
    place.write("notebook/list.json", "list");
    let config = place.0.join(".config");
    let elsewhere = place.0.join("elsewhere");
    let old = place.old();
    let set = [
        ("XDG_STATE_HOME", config.as_path()),
        ("XDG_CACHE_HOME", config.as_path()),
    ];
    let new = place.folders(&[("XDG_CONFIG_HOME", &elsewhere), set[0], set[1]]);
    migration::run(&old, &new).unwrap();
    assert!(STATE.iter().all(|name| !is_listed(name, &new)));
    // The settings are in the old folder again, which cannot be told before `later` exists.
    let later = place.0.join("later").join("..").join(".config");
    let new = place.folders(&[("XDG_CONFIG_HOME", &later), set[0], set[1]]);
    migration::finish(&old, &new);
    for name in [&STATE[..], &CONFIG].concat() {
        assert_eq!(read(old.join(name)), format!("what {name} holds"));
    }
    assert_eq!(read(old.join("images/icon.png")), "image");
    assert_eq!(read(old.join("notebook/list.json")), "list");
    assert!(!old.join("800000001").exists());
}

#[test]
fn the_data_folder_can_be_the_old_one() {
    let place = a_player("data");
    let old = place.old();
    let mut new = place.folders(&[]);
    new.data.clone_from(&old);
    new.accounts = old.join("accounts");
    migration::run(&old, &new).unwrap();
    migration::finish(&old, &new);
    let mut left = [&DATA[..], &CONFIG, &["accounts"]].concat();
    left.sort_unstable();
    assert_eq!(names(&old), left);
    let accounts = content(&new.accounts);
    assert_eq!(accounts.len(), ACCOUNTS.len());
    for name in ACCOUNTS {
        assert_eq!(accounts[Path::new(name)].0, format!("what {name} holds"));
    }
}

/// Windows without `LOCALAPPDATA`: the new folders are inside the old one.
#[test]
fn the_new_folders_can_be_inside_the_old_one() {
    let place = a_player("within");
    place.write("images/icon.png", "image");
    let old = place.old();
    let roaming = old.parent().unwrap();
    let new = Folders::split_windows(variables(&[("APPDATA", roaming)])).unwrap();
    assert!(holds_data(&old, &new).unwrap());
    migration::run(&old, &new).unwrap();
    migration::finish(&old, &new);
    let mut left = [&CONFIG[..], &["cache", "data", "state"]].concat();
    left.sort_unstable();
    assert_eq!(names(&old), left);
    assert_eq!(read(new.cache.join("images/icon.png")), "image");
    for (folder, files) in [
        (&new.accounts, &ACCOUNTS[..]),
        (&new.data, &DATA),
        (&new.state, &STATE),
    ] {
        for name in files {
            assert_eq!(read(folder.join(name)), format!("what {name} holds"));
        }
    }
    assert!(!holds_data(&old, &new).unwrap());
}

#[test]
fn images_never_move_into_themselves() {
    let place = a_player("images");
    place.write("images/icon.png", "image");
    let inside = place.old().join("images");
    let (old, new) = (place.old(), place.folders(&[("XDG_CACHE_HOME", &inside)]));
    migration::run(&old, &new).unwrap();
    migration::finish(&old, &new);
    assert_eq!(content(&old.join("images")).len(), 1);
    assert_eq!(read(old.join("images/icon.png")), "image");
    assert!(!old.join("history.jsonl").exists());
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn a_link_among_the_data_stops_it() {
    for link in [
        "800000001/linked.json",
        "800000009",
        "goals.json",
        "my.secret",
    ] {
        let place = a_player("link");
        let (old, new) = (place.old(), place.folders(&[]));
        let target = place.0.join("target");
        write(&target, "elsewhere");
        symlink(&target, old.join(link)).unwrap();
        let before = content(&old);
        assert!(migration::run(&old, &new).is_err(), "{link}");
        assert_eq!(content(&old), before);
        assert!(!new.accounts.exists());
    }
}

/// `same`: another path of the folder that holds the old one.
#[cfg(unix)]
fn nothing_moves_through(place: &Place, same: &Path) {
    place.write("images/icon.png", "image");
    let old = place.old();
    let new = place.folders(&[
        ("XDG_CONFIG_HOME", same),
        ("XDG_STATE_HOME", same),
        ("XDG_CACHE_HOME", same),
    ]);
    let before = content(&old);
    migration::run(&old, &new).unwrap();
    assert_eq!(content(&old), before);
    let stay = [&STATE[..], &CONFIG].concat();
    assert!(stay.iter().all(|name| !is_listed(name, &new)));
    migration::finish(&old, &new);
    let after = content(&old);
    assert_eq!(after.len(), stay.len() + 1);
    assert!(
        after
            .iter()
            .all(|(name, file)| before.get(name) == Some(file))
    );
}

#[cfg(unix)]
#[test]
fn a_folder_reached_through_a_link_is_the_same() {
    let place = a_player("through");
    let link = place.0.join("link");
    symlink(place.0.join(".config"), &link).unwrap();
    nothing_moves_through(&place, &link);
}

#[cfg(unix)]
#[test]
fn a_folder_reached_through_a_missing_one_is_the_same() {
    let place = a_player("missing");
    nothing_moves_through(&place, &place.0.join("missing/../.config"));
}

/// Otherwise the originals could be deleted while the copy is not on disk.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_saved_stops_it() {
    let place = a_player("unsaved");
    let shut = place.0.join("shut");
    fs::create_dir(&shut).unwrap();
    // Written, but not opened.
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o300)).unwrap();
    let is_root = fs::read_dir(&shut).is_ok();
    let (old, new) = (place.old(), place.folders(&[("XDG_DATA_HOME", &shut)]));
    let before = content(&old);
    let done = migration::run(&old, &new);
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(done.is_ok(), is_root);
    assert_eq!(content(&old), before);
}

/// As some do to go on using an older version.
#[cfg(unix)]
#[test]
fn an_old_folder_that_leads_to_the_new_one_is_spared() {
    let place = a_player("leads");
    let (old, new) = (place.old(), place.folders(&[]));
    migration::run(&old, &new).unwrap();
    fs::remove_dir_all(&old).unwrap();
    symlink(&new.accounts, &old).unwrap();
    migration::finish(&old, &new);
    for name in ACCOUNTS {
        assert_eq!(read(new.accounts.join(name)), format!("what {name} holds"));
    }
}

#[cfg(unix)]
#[test]
fn an_old_folder_that_leads_to_the_unfinished_copy_is_spared() {
    let place = a_player("unfinished");
    let (old, new) = (place.old(), place.folders(&[]));
    let real = new.data.join("accounts.new");
    fs::create_dir_all(&new.data).unwrap();
    fs::rename(&old, &real).unwrap();
    symlink(&real, &old).unwrap();
    let before = content(&real);
    assert!(migration::run(&old, &new).is_err());
    assert_eq!(content(&real), before);
}

/// Whoever keeps their settings elsewhere links to them: writing through the link would
/// empty the file that is being copied.
#[cfg(unix)]
#[test]
fn a_stale_link_to_the_old_file_is_replaced() {
    let place = a_player("stale");
    let elsewhere = place.0.join("elsewhere");
    let (old, new) = (
        place.old(),
        place.folders(&[("XDG_CONFIG_HOME", &elsewhere)]),
    );
    fs::create_dir_all(&new.config).unwrap();
    symlink(old.join("settings.toml"), new.config.join("settings.toml")).unwrap();
    migration::run(&old, &new).unwrap();
    migration::finish(&old, &new);
    let settings = read(new.config.join("settings.toml"));
    assert_eq!(settings, "what settings.toml holds");
    assert!(!old.exists());
}

#[cfg(unix)]
#[test]
fn the_old_folder_may_be_a_link() {
    let place = a_player("linked");
    let (old, new) = (place.old(), place.folders(&[]));
    let real = place.0.join("real");
    fs::rename(&old, &real).unwrap();
    symlink(&real, &old).unwrap();
    migration::run(&old, &new).unwrap();
    migration::finish(&old, &new);
    assert_eq!(content(&new.accounts).len(), ACCOUNTS.len());
    assert_eq!(
        names(&real),
        ["protocol.toml", "settings.toml", "tools.toml"]
    );
}

#[cfg(unix)]
#[test]
fn what_it_creates_is_closed_to_others() {
    let place = a_player("closed");
    let (old, new) = (place.old(), place.folders(&[]));
    fs::create_dir_all(&new.state).unwrap();
    fs::set_permissions(&new.state, fs::Permissions::from_mode(0o755)).unwrap();
    migration::run(&old, &new).unwrap();
    assert_eq!(mode(&new.data), 0o700);
    assert_eq!(mode(&new.accounts), 0o700);
    assert_eq!(mode(&new.accounts.join("800000001/fights")), 0o700);
    assert_eq!(mode(&new.data.join("teyvat.secret")), 0o600);
    // One that exists keeps its rights.
    assert_eq!(mode(&new.state), 0o755);
}

/// What the launch chooses for this player, with these variables beside `HOME`.
fn chosen(place: &Place, set: &[(&str, &Path)]) -> Result<Folders> {
    choose_between(&place.old(), place.folders(set))
}

#[test]
fn the_accounts_in_the_new_folders_decide() {
    let place = a_player("decide");
    let new = place.folders(&[]);
    assert_eq!(
        chosen(&place, &[]).unwrap(),
        Folders::single(&place.old()),
        "nothing was copied"
    );
    // What a failed copy leaves does not count.
    write(&new.data.join("accounts.new/history.jsonl"), "unfinished");
    assert_ne!(chosen(&place, &[]).unwrap(), new);
    fs::create_dir(&new.accounts).unwrap();
    assert_eq!(chosen(&place, &[]).unwrap(), new);
}

#[test]
fn someone_new_starts_in_the_new_folders() {
    let place = Place::new("new");
    assert_eq!(chosen(&place, &[]).unwrap(), place.folders(&[]));
    place.write("images/icon.png", "image");
    place.write("notes.txt", "of the player");
    assert_eq!(chosen(&place, &[]).unwrap(), place.folders(&[]));
}

#[test]
fn each_kind_of_data_keeps_the_old_folder_in_use() {
    for name in [&ACCOUNTS[..], &DATA, &STATE].concat() {
        let place = Place::new("kinds");
        place.write(name, "something");
        let single = Folders::single(&place.old());
        assert_eq!(chosen(&place, &[]).unwrap(), single, "{name}");
    }
}

#[test]
fn settings_alone_only_keep_it_when_they_must_move() {
    for name in CONFIG {
        let place = Place::new("settings");
        place.write(name, "something");
        assert_eq!(chosen(&place, &[]).unwrap(), place.folders(&[]), "{name}");
        let elsewhere = place.0.join("elsewhere");
        let set = [("XDG_CONFIG_HOME", elsewhere.as_path())];
        let single = Folders::single(&place.old());
        assert_eq!(chosen(&place, &set).unwrap(), single, "{name}");
        // Also once that folder exists.
        fs::create_dir_all(place.folders(&set).config).unwrap();
        assert_eq!(chosen(&place, &set).unwrap(), single, "{name}");
    }
}

/// A file where a folder is expected: even an administrator cannot read it.
#[test]
fn a_folder_that_cannot_be_read_stops_the_launch() {
    let place = Place::new("unreadable");
    write(&place.old(), "not a folder");
    assert!(chosen(&place, &[]).is_err());
}

#[cfg(unix)]
#[test]
fn new_folders_that_cannot_be_read_stop_the_launch() {
    let place = Place::new("unreadable-new");
    write(&place.folders(&[]).data, "not a folder");
    assert!(chosen(&place, &[]).is_err());
}

#[cfg(unix)]
#[test]
fn a_folder_closed_to_the_user_stops_the_launch() {
    let place = a_player("shut");
    let old = place.old();
    fs::set_permissions(&old, fs::Permissions::from_mode(0o000)).unwrap();
    let is_root = fs::read_dir(&old).is_ok();
    let found = chosen(&place, &[]);
    fs::set_permissions(&old, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(found.is_ok(), is_root);
}

#[cfg(unix)]
#[test]
fn a_link_among_the_data_keeps_the_old_folder_in_use() {
    let place = Place::new("link-chosen");
    fs::create_dir_all(place.old()).unwrap();
    symlink(place.0.join("missing"), place.old().join("800000001")).unwrap();
    let single = Folders::single(&place.old());
    assert_eq!(chosen(&place, &[]).unwrap(), single);
    let settled = settle(&place.old(), &place.folders(&[]), true, || false);
    assert_eq!(settled.unwrap(), single);
}

/// As when the disk it leads to is not there yet.
#[cfg(unix)]
#[test]
fn a_link_to_a_missing_folder_is_not_someone_new() {
    for link in [".config", ".config/Aaru"] {
        let place = Place::new("unplugged");
        let link = place.0.join(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(place.0.join("disk"), &link).unwrap();
        let single = Folders::single(&place.old());
        assert_eq!(chosen(&place, &[]).unwrap(), single);
    }
}

#[test]
fn nothing_moves_unless_this_one_is_surely_alone() {
    for (claimed, open) in [(false, false), (true, true), (false, true)] {
        let place = a_player("alone");
        let (old, new) = (place.old(), place.folders(&[]));
        let before = content(&old);
        let single = Folders::single(&old);
        let settled = settle(&old, &new, claimed, || open).unwrap();
        assert_eq!(settled, single, "claimed: {claimed}, open: {open}");
        assert_eq!(content(&old), before);
        assert!(!new.data.exists());
    }
}

#[test]
fn the_one_that_is_alone_moves_to_the_new_folders() {
    let place = a_player("moves");
    let (old, new) = (place.old(), place.folders(&[]));
    let settled = settle(&old, &new, true, || false).unwrap();
    assert_eq!(settled, new);
    assert_eq!(content(&new.accounts).len(), ACCOUNTS.len() + 1);
}

#[test]
fn a_copy_that_fails_keeps_the_old_folder_in_use() {
    let place = a_player("keeps");
    let (old, new) = (place.old(), place.folders(&[]));
    let before = content(&old);
    fs::create_dir_all(new.state.join("unknown.log")).unwrap();
    let single = Folders::single(&old);
    let settled = settle(&old, &new, true, || false).unwrap();
    assert_eq!(settled, single);
    assert_eq!(content(&old), before);
    assert!(!new.accounts.exists());
}

#[test]
fn what_another_one_moved_since_is_used_and_not_moved_again() {
    // Before this one had the claim, or while it waited for the other one to close.
    for while_waiting in [false, true] {
        let place = a_player("since");
        let (old, new) = (place.old(), place.folders(&[]));
        let moved = || write(&new.accounts.join("800000001/account.json"), "in use");
        if !while_waiting {
            moved();
        }
        let before = content(&old);
        let settled = settle(&old, &new, true, || {
            if while_waiting {
                moved();
            }
            false
        });
        assert_eq!(settled.unwrap(), new);
        assert_eq!(content(&old), before);
        assert_eq!(content(&new.accounts).len(), 1);
    }
}

/// An older version on its first use, that was closing when `choose` looked.
#[test]
fn what_an_older_one_saved_since_is_moved() {
    for while_waiting in [false, true] {
        let place = Place::new("closing");
        let (old, new) = (place.old(), place.folders(&[]));
        assert_eq!(chosen(&place, &[]).unwrap(), new);
        let save = || place.write("800000001/account.json", "its first data");
        if !while_waiting {
            save();
        }
        let settled = settle(&old, &new, true, || {
            if while_waiting {
                save();
            }
            false
        });
        assert_eq!(settled.unwrap(), new);
        let moved = read(new.accounts.join("800000001/account.json"));
        assert_eq!(moved, "its first data");
    }
}

#[test]
fn what_an_older_one_saved_since_is_used_if_it_cannot_move() {
    let place = Place::new("closing-fails");
    let (old, new) = (place.old(), place.folders(&[]));
    assert_eq!(chosen(&place, &[]).unwrap(), new);
    place.write("800000001/account.json", "its first data");
    place.write("unknown.log", "log");
    fs::create_dir_all(new.state.join("unknown.log")).unwrap();
    let settled = settle(&old, &new, true, || false).unwrap();
    assert_eq!(settled, Folders::single(&old));
    assert!(!new.accounts.exists());
}

#[test]
fn someone_new_waits_in_the_old_folder_unless_surely_alone() {
    for (claimed, open) in [(false, false), (true, true), (false, true)] {
        let place = Place::new("waits");
        let (old, new) = (place.old(), place.folders(&[]));
        assert_eq!(chosen(&place, &[]).unwrap(), new);
        let settled = settle(&old, &new, claimed, || open).unwrap();
        let single = Folders::single(&old);
        assert_eq!(settled, single, "claimed: {claimed}, open: {open}");
        assert!(!new.accounts.exists());
        // What it then saves there is moved by the next launch.
        place.write("history.jsonl", "fights");
        assert_eq!(chosen(&place, &[]).unwrap(), single);
        assert_eq!(settle(&old, &new, true, || false).unwrap(), new);
        assert_eq!(read(new.accounts.join("history.jsonl")), "fights");
    }
}

/// Once the accounts are there, the old folder no longer counts, whoever is open.
#[test]
fn the_new_folders_stay_in_use_with_another_one_open() {
    let place = a_player("stay");
    let (old, new) = (place.old(), place.folders(&[]));
    fs::create_dir_all(&new.accounts).unwrap();
    assert_eq!(settle(&old, &new, false, || true).unwrap(), new);
}

#[test]
fn an_account_deleted_by_the_player_does_not_keep_the_old_folder() {
    let place = Place::new("deleted");
    place.write("800000003-1700000000000.deleted/account.json", "deleted");
    assert_eq!(chosen(&place, &[]).unwrap(), place.folders(&[]));
}

/// Otherwise an older version, opened later, would bring back the old folder.
#[test]
fn someone_new_has_the_accounts_folder_from_the_start() {
    let place = Place::new("start");
    let (old, new) = (place.old(), place.folders(&[]));
    let settled = settle(&old, &new, true, || false).unwrap();
    assert_eq!(settled, new);
    assert!(new.accounts.is_dir());
    place.write("history.jsonl", "of an older version");
    assert_eq!(chosen(&place, &[]).unwrap(), new);
}

#[cfg(unix)]
#[test]
fn what_someone_new_gets_is_closed_to_others() {
    let place = Place::new("closed-new");
    let (old, new) = (place.old(), place.folders(&[]));
    fs::create_dir_all(&new.config).unwrap();
    fs::set_permissions(&new.config, fs::Permissions::from_mode(0o755)).unwrap();
    for folder in [&new.config, &new.state, &new.cache] {
        create(folder).unwrap();
    }
    settle(&old, &new, true, || false).unwrap();
    for folder in [&new.data, &new.accounts, &new.state, &new.cache] {
        assert_eq!(mode(folder), 0o700, "{}", folder.display());
    }
    assert_eq!(mode(&new.config), 0o755);
}

/// Hard links stand for what is mounted at two places, which takes an administrator: two paths
/// that no link relates, and one thing behind them.
#[cfg(unix)]
#[test]
fn what_two_paths_lead_to_tells_whether_they_are_the_same() {
    let place = a_player("identity");
    let one = place.old().join("settings.toml");
    let other = place.0.join("other.toml");
    fs::hard_link(&one, &other).unwrap();
    assert_ne!(one.canonicalize().unwrap(), other.canonicalize().unwrap());
    assert!(is_same(&one, &other).unwrap());
    assert!(!is_same_file(&one, &other).unwrap());
    assert!(is_same_file(&one, &place.old().join("fights/../settings.toml")).unwrap());
    fs::copy(&one, place.0.join("copy.toml")).unwrap();
    assert!(!is_same(&one, &place.0.join("copy.toml")).unwrap());
    assert!(!is_same(&one, &place.0.join("missing")).unwrap());
    assert!(!is_same(&place.0.join("missing"), &place.0.join("missing")).unwrap());
}

/// As on some file systems, which number their files anew.
#[cfg(unix)]
#[test]
fn a_path_is_the_same_whatever_its_number() {
    let found = |real: &str, inode| same::Found {
        real: real.into(),
        identity: (1, inode),
    };
    assert!(found("/one", 1).is(&found("/one", 2)));
    assert!(found("/one", 1).is(&found("/mounted", 1)));
    assert!(!found("/one", 1).is(&found("/other", 2)));
}

/// Nothing may be deleted on a guess.
#[test]
fn what_cannot_be_looked_at_is_not_another_folder() {
    let place = a_player("unknown");
    let old = place.old();
    let nul = old.join("nul\0");
    assert!(is_same(&nul, &old).is_err());
    assert!(is_same(&old, &nul).is_err());
    assert!(is_inside(&nul, &old).is_err());
    assert!(is_inside(&old, &nul).is_err());
}

#[test]
fn a_folder_is_inside_those_above_it() {
    let place = a_player("inside");
    let (old, account) = (place.old(), place.old().join("800000001"));
    assert!(is_inside(&account, &old).unwrap());
    assert!(is_inside(&old, &old).unwrap());
    assert!(is_inside(&account.join("../800000002"), &old).unwrap());
    assert!(!is_inside(&old, &account).unwrap());
    assert!(!is_inside(&account, &old.join("800000002")).unwrap());
    assert!(!is_inside(&account.join("missing"), &old).unwrap());
}

#[test]
fn nothing_goes_among_the_accounts_that_are_copied() {
    let place = a_player("among");
    let old = place.old();
    for inside in ["800000001", "800000001/fights"] {
        let inside = old.join(inside);
        let new = place.folders(&[("XDG_STATE_HOME", &inside)]);
        let before = content(&old);
        assert!(migration::run(&old, &new).is_err());
        assert_eq!(content(&old), before);
    }
}

/// Some tools replace files that hold the same by hard links.
#[cfg(unix)]
#[test]
fn a_hard_link_is_a_copy_of_its_own() {
    let place = a_player("hard-link");
    let elsewhere = place.0.join("elsewhere");
    let (old, new) = (
        place.old(),
        place.folders(&[("XDG_CONFIG_HOME", &elsewhere)]),
    );
    let (original, copy) = (old.join("settings.toml"), new.config.join("settings.toml"));
    fs::create_dir_all(&new.config).unwrap();
    fs::hard_link(&original, &copy).unwrap();
    let before = content(&old);
    migration::run(&old, &new).unwrap();
    assert_eq!(content(&old), before);
    assert!(!is_same(&original, &copy).unwrap());

    fs::remove_file(&copy).unwrap();
    fs::hard_link(&original, &copy).unwrap();
    assert!(!is_same_file(&original, &copy).unwrap());
    migration::finish(&old, &new);
    assert!(!old.exists());
    assert_eq!(read(&copy), "what settings.toml holds");
}
