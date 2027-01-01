use super::*;
use crate::folders::tests::{a_player, content, names, write as write_in};

#[test]
fn aaru_has_a_folder_of_its_own() {
    let inside = |chosen: &str| folder_in(Path::new(chosen));
    assert_eq!(inside("/games"), Path::new("/games/Aaru"));
    assert_eq!(inside("/games/aaru"), Path::new("/games/aaru"));
    assert_eq!(inside("/"), Path::new("/Aaru"));
}

#[test]
fn only_our_files_are_removed() {
    let folder = std::env::temp_dir().join(format!("aaru-setup-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    assert!(only_ours(&folder).unwrap());
    for file in FILES {
        fs::write(folder.join(file), "").unwrap();
    }
    assert!(only_ours(&folder).unwrap());
    fs::write(folder.join("notes.txt"), "").unwrap();
    assert!(!only_ours(&folder).unwrap());
    let pictures = folder.join(IMAGES);
    fs::create_dir(&pictures).unwrap();
    let refused = make_folder(&folder).unwrap_err();
    assert_eq!(refused.downcast_ref(), Some(&Problem::NotEmpty));
    // Refused before anything was deleted.
    assert!(folder.join(PROGRAM).exists());
    fs::remove_file(folder.join("notes.txt")).unwrap();
    assert!(only_ours(&folder).unwrap());
    remove_files(&folder, FILES).unwrap();
    // Without our files, this folder may be the player's.
    assert!(!only_ours(&folder).unwrap());
    assert!(pictures.exists());
    fs::remove_dir_all(&folder).unwrap();
}

/// The usual folder of the program is also that of the data, in which Aaru may have been used
/// before it was installed.
#[cfg(target_os = "linux")]
#[test]
fn the_program_goes_beside_the_data() {
    let place = a_player("beside");
    let folder = place.folders(&[]).data;
    write_in(&folder.join("accounts/800000001/account.json"), "account");
    write_in(&folder.join("teyvat.secret"), "key");
    write_in(
        &folder.join("accounts.new/800000001/account.json"),
        "unfinished",
    );
    let data = content(&folder);
    // With what an unfinished removal left.
    write_in(&folder.join(PROGRAM), "old program");
    make_folder(&folder).unwrap();
    assert_eq!(content(&folder), data);

    write_in(&folder.join("notes.txt"), "not ours");
    let refused = make_folder(&folder).unwrap_err();
    assert_eq!(refused.downcast_ref(), Some(&Problem::NotEmpty));
}

/// It may hold the data later.
#[cfg(target_os = "linux")]
#[test]
fn a_new_folder_is_closed_to_other_users() {
    use std::os::unix::fs::PermissionsExt as _;

    let place = a_player("closed");
    let folder = place.folders(&[]).data;
    make_folder(&folder).unwrap();
    let mode = fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn images_leave_the_program() {
    for is_single in [false, true] {
        let place = a_player("images");
        let (program, cache) = (place.old().join("program"), place.folders(&[]).cache);
        write_in(&program.join("images/avatars/1"), "of the program");
        write_in(&program.join("images/2.png"), "of the program");
        write_in(&cache.join("images/avatars/1"), "of the cache");
        write_in(&cache.join("images/avatars/3"), "of the cache");

        let (from, to) = images_from_to(&program, &cache, is_single);
        move_images(&from, &to).unwrap();
        let (kept_in, left, first) = if is_single {
            (&program, &cache, "of the program")
        } else {
            (&cache, &program, "of the cache")
        };
        assert_eq!(to, kept_in.join(IMAGES));
        assert!(!left.join(IMAGES).exists());
        for (file, text) in [
            ("avatars/1", first),
            ("2.png", "of the program"),
            ("avatars/3", "of the cache"),
        ] {
            assert_eq!(fs::read_to_string(to.join(file)).unwrap(), text, "{file}");
        }
    }
}

#[test]
fn an_interrupted_move_leaves_no_half_image() {
    let place = a_player("half-image");
    let (from, to) = (place.old().join(IMAGES), place.folders(&[]).cache);
    write_in(&from.join("avatars/1"), "the whole image");
    write_in(&to.join("avatars/1.part"), "the wh");
    move_images(&from, &to).unwrap();
    let image = fs::read_to_string(to.join("avatars/1")).unwrap();
    assert_eq!(image, "the whole image");
    assert_eq!(names(&to.join("avatars")), ["1"]);
    assert!(!from.exists());

    // Stopped before the end of a copy: nothing under the final name.
    write_in(&from.join("avatars/2"), "the whole image");
    fs::create_dir(to.join("avatars/2.part")).unwrap();
    move_images(&from, &to).unwrap_err();
    assert!(!to.join("avatars/2").exists());
    assert!(from.join("avatars/2").exists());
}

#[test]
fn only_a_whole_image_counts_as_already_there() {
    let place = a_player("whole-image");
    let (from, to) = (place.old().join(IMAGES), place.folders(&[]).cache);
    // Empty: the site did not have it.
    write_in(&from.join("avatars/1"), "image");
    write_in(&to.join("avatars/1"), "");
    write_in(&from.join("avatars/2"), "");
    write_in(&to.join("avatars/2"), "image");
    write_in(&from.join("avatars/3"), "");
    move_images(&from, &to).unwrap();
    assert_eq!(names(&to.join("avatars")), ["1", "2"]);
    for file in ["avatars/1", "avatars/2"] {
        assert_eq!(
            fs::read_to_string(to.join(file)).unwrap(),
            "image",
            "{file}"
        );
    }

    write_in(&from.join("avatars/3"), "image");
    fs::create_dir(to.join("avatars/3")).unwrap();
    move_images(&from, &to).unwrap_err();
    assert!(from.join("avatars/3").exists());
}

#[test]
fn images_that_cannot_be_moved_stay() {
    let place = a_player("images-stay");
    let (from, to) = (place.old().join(IMAGES), place.folders(&[]).cache);
    write_in(&from.join("avatars/1"), "image");
    write_in(&to.join("avatars"), "a file instead of a folder");
    move_images(&from, &to).unwrap_err();
    assert!(from.join("avatars/1").exists());
}

/// The variables of the user, or the folder that they chose for the program, can do that.
#[test]
fn images_are_not_moved_into_themselves() {
    let place = a_player("images-same");
    let program = place.old();
    let images = program.join(IMAGES);
    write_in(&images.join("avatars/1"), "image");
    for cache in [&program, &images, &images.join("avatars")] {
        let (from, to) = images_from_to(&program, cache, false);
        move_images(&from, &to).unwrap();
        assert!(images.join("avatars/1").exists(), "{}", cache.display());
        // Nor is anything left there.
        assert_eq!(names(&images), ["avatars"]);
        assert_eq!(names(&images.join("avatars")), ["1"]);
    }
    let winding = program.join("missing/../images");
    let (from, to) = images_from_to(&program, &winding, false);
    move_images(&from, &to).unwrap();
    assert!(images.join("avatars/1").exists());
    // The program inside the images of the cache.
    let inside = images.join("program");
    write_in(&inside.join("images/2"), "image");
    let (from, to) = images_from_to(&inside, &program, false);
    move_images(&from, &to).unwrap();
    assert!(inside.join("images/2").exists());
}

#[cfg(unix)]
#[test]
fn links_lose_no_image() {
    use std::os::unix::fs::symlink;

    let place = a_player("images-links");
    let (from, to) = (place.old().join(IMAGES), place.folders(&[]).cache);
    let elsewhere = place.old().join("notes.txt");
    write_in(&from.join("avatars/1"), "image");
    write_in(&elsewhere, "not an image");

    // The whole folder, then one inside it, leads back to what would be deleted.
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    symlink(&from, &to).unwrap();
    move_images(&from, &to).unwrap();
    assert!(from.join("avatars/1").exists());
    fs::remove_file(&to).unwrap();
    fs::create_dir(&to).unwrap();
    symlink(from.join("avatars"), to.join("avatars")).unwrap();
    move_images(&from, &to).unwrap_err();
    assert!(from.join("avatars/1").exists());
    fs::remove_file(to.join("avatars")).unwrap();

    // One image alone is a link to the one that would be deleted.
    fs::create_dir(to.join("avatars")).unwrap();
    symlink(from.join("avatars/1"), to.join("avatars/1")).unwrap();
    move_images(&from, &to).unwrap();
    assert!(!to.join("avatars/1").is_symlink());
    assert_eq!(fs::read_to_string(to.join("avatars/1")).unwrap(), "image");
    fs::remove_dir_all(to.join("avatars")).unwrap();
    write_in(&from.join("avatars/1"), "image");

    // A link among the images is not followed, nor one left where a copy is written.
    symlink(&elsewhere, from.join("2")).unwrap();
    fs::create_dir(to.join("avatars")).unwrap();
    symlink(&elsewhere, to.join("avatars/1.part")).unwrap();
    move_images(&from, &to).unwrap();
    assert_eq!(names(&to), ["avatars"]);
    assert!(!to.join("avatars/1").is_symlink());
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "not an image");
}

/// With what a failed copy left in the new folders, and the images in both caches.
#[test]
fn uninstalling_takes_the_data_only_when_asked() {
    for is_new in [false, true] {
        for data in [false, true] {
            let place = a_player("uninstall");
            let (old, new) = (place.old(), place.folders(&[]));
            let layouts = [Folders::single(&old), new.clone()];
            let accounts = if is_new { "accounts" } else { "accounts.new" };
            write_in(&new.data.join(accounts).join("1/account.json"), "account");
            write_in(&new.data.join("stages.json"), "stages");
            write_in(&new.state.join("unknown.log"), "log");
            let all = || [&old, &new.config, &new.data, &new.state].map(|folder| content(folder));
            let before = all();
            for cache in [&old, &new.cache] {
                write_in(&cache.join("images/a/icon.png"), "image");
                write_in(&cache.join("notebook/list.json"), "list");
            }
            write_in(&new.cache.join("other.txt"), "not ours");

            delete_stored(&layouts, data, &place.old().join("program")).unwrap();
            assert_eq!(names(&new.cache), ["other.txt"]);
            if data {
                for folder in [&old, &new.config, &new.data, &new.state] {
                    assert!(!folder.exists(), "{}", folder.display());
                }
            } else {
                assert_eq!(all(), before);
                fs::remove_file(new.cache.join("other.txt")).unwrap();
            }
            // Again, as after a failure: what is gone stops nothing.
            delete_stored(&layouts, data, &place.old().join("program")).unwrap();
            assert_eq!(new.cache.exists(), data);
        }
    }
}

/// The folder that holds the three others goes with the last of them.
#[test]
fn uninstalling_leaves_no_empty_folder_on_windows() {
    let place = a_player("uninstall-windows");
    let root = place.old().join("../..");
    let new = Folders::split_windows(|name| {
        ["APPDATA", "LOCALAPPDATA"]
            .contains(&name)
            .then(|| root.join(name).into())
    })
    .unwrap();
    let local = root.join("LOCALAPPDATA");
    for data in [false, true] {
        write_in(&new.accounts.join("1/account.json"), "account");
        write_in(&new.state.join("unknown.log"), "log");
        write_in(&new.cache.join("images/a/icon.png"), "image");
        delete_stored(std::slice::from_ref(&new), data, &root.join("program")).unwrap();
        if data {
            assert!(names(&local).is_empty());
        } else {
            assert_eq!(names(&local.join("Aaru")), ["data", "state"]);
        }
    }
    assert!(local.exists());
}

/// The data is there on Linux, and the variables can put the state or the settings there too.
#[test]
fn deleting_the_data_spares_the_program() {
    let place = a_player("program");
    let folder = place.old();
    for name in [PROGRAM, LICENSES, "notes.txt"] {
        place.write(name, "not data");
    }
    place.write("800000003-1700000000000.deleted/account.json", "deleted");
    delete_stored(&[Folders::single(&folder)], true, &folder).unwrap();
    let mut left = [PROGRAM, LICENSES, "notes.txt"];
    left.sort_unstable();
    assert_eq!(names(&folder), left);
}

#[test]
fn an_older_one_is_replaced() {
    let installed = |version: &str| Installed {
        program: PathBuf::from(PROGRAM),
        version: version.into(),
    };
    let same = installed(updates::VERSION);
    assert_eq!(install_task(Some(same.clone())), Task::Open(same));
    let newer = installed("999.0.0");
    assert_eq!(install_task(Some(newer.clone())), Task::Open(newer));
    for older in ["0.0.1", "", "unreadable"] {
        let older = installed(older);
        assert_eq!(install_task(Some(older.clone())), Task::Replace(older));
    }
}

/// On the real folder and the real list of installed apps.
#[cfg(windows)]
#[test]
#[ignore = "installs Aaru, run by windows.yml"]
fn windows_installs_and_removes_it() {
    restart::prepare();
    let folder = usual_folder();
    assert!(!folder.exists(), "Aaru is installed on this computer");
    let program = install(&folder, true).unwrap();
    let installed = system::installed().unwrap();
    assert_eq!(installed.program, program);
    assert_eq!(installed.version, updates::VERSION);
    assert!(fs::metadata(folder.join(LICENSES)).unwrap().len() > 30_000);
    assert!(!system::follow_version(&program).unwrap());
    // Only administrators may write there.
    let rights = Command::new("icacls").arg(&folder).output().unwrap();
    let rights = String::from_utf8_lossy(&rights.stdout).into_owned();
    assert!(rights.contains(r"BUILTIN\Users:(OI)(CI)(RX)"), "{rights}");
    assert_eq!(rights.matches("(OI)(CI)").count(), 3, "{rights}");

    replace(&installed).unwrap();
    assert!(program.exists());

    let run = || {
        Command::new(&program)
            .args(["--ignored", "--exact", "setup::tests::runs_for_a_moment"])
            .spawn()
            .unwrap()
    };
    // Nothing there answers when asked to quit.
    let mut stopped = run();
    assert_eq!(system::running(&program), [stopped.id()]);
    close(&program, false).unwrap();
    assert!(!stopped.wait().unwrap().success());

    // It goes even while it runs, as when it removes itself.
    let mut running = run();
    assert!(system::another_is_open());
    let refused = replace(&installed).unwrap_err();
    assert_eq!(refused.downcast_ref(), Some(&Problem::StillOpen));
    let data = std::env::temp_dir().join(format!("aaru-data-{}", std::process::id()));
    fs::create_dir_all(data.join("1")).unwrap();
    remove(&program, &[Folders::single(&data)], true).unwrap();
    assert!(!data.exists());
    assert!(!program.exists());
    assert_eq!(system::installed(), None);
    assert!(folder.exists());
    running.wait().unwrap();
    for _ in 0..40 {
        if !folder.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!("{:?}", fs::read_dir(&folder).unwrap().collect::<Vec<_>>());
}

/// In the folders given by the `XDG_*` variables.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "installs Aaru, run by linux.yml"]
fn linux_installs_and_removes_it() {
    use std::os::unix::fs::PermissionsExt as _;

    use crate::{desktop, startup};

    restart::prepare();
    let folder = usual_folder();
    assert!(!folder.exists(), "Aaru is installed on this computer");
    // Never `folders::layouts()`: the old folder is the real one.
    let place = a_player("installed");
    let mut folders = place.folders(&[]);
    folders.data.clone_from(&folder);
    folders.accounts = folder.join("accounts");
    let layouts = [folders];
    let account = folder.join("accounts/1/account.json");
    write_in(&account, "account");
    assert_eq!(system::installed(), None);
    // One used from its archive until then, and opened with the computer.
    desktop::add_to_menu(Path::new("/usr/bin/env"), None).unwrap();
    desktop::startup::add(Path::new("/usr/bin/env")).unwrap();
    assert_eq!(system::installed(), None);

    let program = install(&folder, false).unwrap();
    let installed = system::installed().unwrap();
    assert_eq!(installed.program, program);
    assert_eq!(installed.version, updates::VERSION);
    let mode = fs::metadata(&program).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    assert_eq!(startup::is_on().ok(), Some(true));
    assert_eq!(desktop::startup::program().unwrap(), Some(program.clone()));
    assert!(!system::follow_version(&program).unwrap());
    replace(&installed).unwrap();

    // Its entry was deleted: it is still found, then written again.
    desktop::remove_from_menu();
    assert_eq!(system::installed().unwrap().program, program);
    assert!(system::follow_version(&program).unwrap());

    // Nothing there answers when asked to quit.
    let mut running = Command::new(&program)
        .args(["--ignored", "--exact", "setup::tests::runs_for_a_moment"])
        .spawn()
        .unwrap();
    assert_eq!(system::running(&program), [running.id()]);
    close(&program, false).unwrap();
    assert!(!running.wait().unwrap().success());

    fs::write(folder.join("notes.txt"), "").unwrap();
    fs::create_dir(folder.join(IMAGES)).unwrap();
    remove(&program, &layouts, false).unwrap();
    assert_eq!(system::installed(), None);
    assert_eq!(startup::is_on().ok(), Some(false));
    assert_eq!(names(&folder), ["accounts", "notes.txt"]);
    assert_eq!(fs::read_to_string(&account).unwrap(), "account");

    // Installed again beside the data, which then goes with it.
    fs::remove_file(folder.join("notes.txt")).unwrap();
    let program = install(&folder, false).unwrap();
    remove(&program, &layouts, true).unwrap();
    assert!(!folder.exists());
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
#[ignore = "started by the tests above"]
fn runs_for_a_moment() {
    std::thread::sleep(Duration::from_secs(4));
}
