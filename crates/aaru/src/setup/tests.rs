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

#[test]
fn images_follow_the_program() {
    let folder = std::env::temp_dir().join(format!("aaru-images-{}", std::process::id()));
    let (from, to) = (folder.join("data"), folder.join("program"));
    for (place, file) in [
        (&from, "avatars/1.png"),
        (&from, "2"),
        (&to, "avatars/3.png"),
    ] {
        let file = place.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "image").unwrap();
    }
    move_images(&from, &to).unwrap();
    assert!(!from.exists());
    for file in ["avatars/1.png", "2", "avatars/3.png"] {
        assert_eq!(fs::read(to.join(file)).unwrap(), b"image");
    }
    fs::remove_dir_all(&folder).unwrap();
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

/// The variables can put the state or the settings where the program is installed.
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
    let data = folder.join("data");
    fs::create_dir(&data).unwrap();
    fs::write(data.join("settings.toml"), "").unwrap();
    remove(&program, &[Folders::single(&data)], false).unwrap();
    assert!(data.join("settings.toml").exists());
    fs::remove_dir_all(&data).unwrap();
    assert_eq!(system::installed(), None);
    assert_eq!(startup::is_on().ok(), Some(false));
    let left: Vec<_> = fs::read_dir(&folder).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "{left:?}");
    fs::remove_dir_all(&folder).unwrap();
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
#[ignore = "started by the tests above"]
fn runs_for_a_moment() {
    std::thread::sleep(Duration::from_secs(4));
}
