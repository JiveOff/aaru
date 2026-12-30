//! Installing Aaru, and removing it. There is no other program for that: Aaru, opened from
//! anywhere else, offers to copy itself to its own folder.
//! What the player sees is in `view/setup.rs`.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use aaru_core::lang::Lang;
use aaru_core::online::updates;
use anyhow::{Context as _, Result, ensure};

use crate::view::OFFICIAL;
use crate::{accounts, instance, restart, settings};

#[cfg(target_os = "linux")]
#[path = "setup/linux.rs"]
mod system;
#[cfg(not(any(windows, target_os = "linux")))]
#[path = "setup/none.rs"]
mod system;
#[cfg(windows)]
#[path = "setup/windows.rs"]
pub mod system;

/// Whether Aaru can install itself on this system.
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux"));

/// Offers to install Aaru, even to someone who chose to use it as it is.
pub const INSTALL: &str = "--install";
/// Given by the installed apps of Windows, or by the menu entry on Linux.
pub const UNINSTALL: &str = "--uninstall";

/// The name of its folder, wherever it is.
const FOLDER: &str = "Aaru";
const PROGRAM: &str = if cfg!(windows) { "aaru.exe" } else { "aaru" };
const LICENSES: &str = "licenses.txt";
/// All that Aaru writes in its folder. The others: during and after an update.
const FILES: &[&str] = if cfg!(windows) {
    &[PROGRAM, LICENSES, "aaru.old.exe", "aaru.new.exe"]
} else {
    &[PROGRAM, LICENSES, "aaru.new"]
};
/// The game's images, in the same folder: Aaru downloads them, so they are not data of the
/// player. An Aaru that is not installed keeps them with the data.
const IMAGES: &str = "images";
/// Where the program is that the player chose to use without installing it.
const KEPT_AS_IS: &str = "not-installed.txt";

/// Those of Aaru and of the libraries inside it: they go with the program.
const LICENSES_TEXT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/licenses.txt"));

/// The Aaru that the system knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub program: PathBuf,
    pub version: String,
}

/// What the window is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    /// `known`: someone who already uses Aaru without having installed it.
    Install {
        known: bool,
    },
    /// The installed one is older than this one.
    Replace(Installed),
    /// The installed one is at least as recent.
    Open(Installed),
    Uninstall,
}

/// Where this program is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Not installed, or on a system where it is not needed.
    Anywhere,
    /// In the usual folder.
    Usual,
    /// In a folder chosen by the player.
    Chosen,
}

/// What an open Aaru has to save itself and quit, before it is closed anyway.
const TO_QUIT: Duration = Duration::from_secs(10);

/// From the window that installs Aaru to the one it opens.
const LANGUAGE: &str = "AARU_LANGUAGE";

/// What the player can do something about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Another Aaru is running.
    StillOpen,
    /// The folder holds something else.
    NotEmpty,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::StillOpen => "Aaru is still open",
            Self::NotEmpty => "the folder is not empty",
        })
    }
}

/// What to do first at launch with these arguments. `None`: open Aaru as usual.
pub fn task(args: &[&str]) -> Option<Task> {
    // A build made to check the interface answers without touching anything.
    if cfg!(feature = "driver") {
        return pretended(args);
    }
    if !AVAILABLE || cfg!(debug_assertions) {
        return None;
    }
    let program = restart::program().ok()?;
    let installed = system::installed();
    let is_this_one = installed
        .as_ref()
        .is_some_and(|i| same(&i.program, program));
    match args {
        [UNINSTALL] if is_this_one => Some(Task::Uninstall),
        [INSTALL] if !is_this_one => Some(install_task(installed)),
        // Our own test builds only do it when asked.
        [] if OFFICIAL && !is_this_one && !kept_as_is(program) => Some(install_task(installed)),
        _ => None,
    }
}

fn install_task(installed: Option<Installed>) -> Task {
    match installed {
        None => Task::Install {
            known: !accounts::first_launch(),
        },
        Some(installed) if updates::reached(&installed.version, updates::VERSION) => {
            Task::Open(installed)
        }
        Some(installed) => Task::Replace(installed),
    }
}

fn pretended(args: &[&str]) -> Option<Task> {
    let installed = |version: &str| Installed {
        program: usual_folder().join(PROGRAM),
        version: version.into(),
    };
    match args {
        [INSTALL] => Some(Task::Install { known: false }),
        [INSTALL, "known"] => Some(Task::Install { known: true }),
        [INSTALL, "replace"] => Some(Task::Replace(installed("0.1.0"))),
        [INSTALL, "open"] => Some(Task::Open(installed(updates::VERSION))),
        [UNINSTALL] => Some(Task::Uninstall),
        _ => None,
    }
}

/// Where Aaru goes, unless the player chooses another folder.
pub fn usual_folder() -> PathBuf {
    system::programs().join(FOLDER)
}

/// Aaru always has a folder of its own, inside the one that was chosen.
pub fn folder_in(chosen: &Path) -> PathBuf {
    let already = chosen.file_name().and_then(|name| name.to_str());
    if already.is_some_and(|name| name.eq_ignore_ascii_case(FOLDER)) {
        chosen.into()
    } else {
        chosen.join(FOLDER)
    }
}

/// Looked at once: it does not change while Aaru runs.
pub fn place() -> Place {
    static PLACE: OnceLock<Place> = OnceLock::new();
    *PLACE.get_or_init(|| {
        let (Some(installed), Ok(program)) = (system::installed(), restart::program()) else {
            return Place::Anywhere;
        };
        if !same(&installed.program, program) {
            Place::Anywhere
        } else if same(program, &usual_folder().join(PROGRAM)) {
            Place::Usual
        } else {
            Place::Chosen
        }
    })
}

/// Whatever the way they are written: Windows ignores capitals.
pub fn same(one: &Path, other: &Path) -> bool {
    let real = |path: &Path| path.canonicalize().ok();
    one == other || real(one).is_some_and(|one| real(other) == Some(one))
}

/// The size of this program, in bytes.
pub fn size() -> u64 {
    let program = restart::program().ok();
    let known = program.and_then(|program| program.metadata().ok());
    known.map_or(0, |known| known.len())
}

/// Opens this Aaru, which speaks the language chosen here if it is its first launch.
pub fn open(program: &Path, language: Lang) -> Result<()> {
    if cfg!(feature = "driver") {
        return Ok(());
    }
    let mut command = Command::new(program);
    command.env(LANGUAGE, language.code()).spawn()?;
    Ok(())
}

/// The one chosen in the window that installed Aaru, when it has just opened it.
pub fn language() -> Option<Lang> {
    let chosen = std::env::var(LANGUAGE).ok()?;
    Lang::ALL.into_iter().find(|lang| lang.code() == chosen)
}

/// Copies this program to `folder`, and tells the system. Returns the new one.
pub fn install(folder: &Path, desktop: bool) -> Result<PathBuf> {
    if cfg!(feature = "driver") {
        return Ok(folder.join(PROGRAM));
    }
    ensure!(!system::another_is_open(), Problem::StillOpen);
    let this = fs::read(restart::program()?).context("cannot read this program")?;
    make_folder(folder)?;
    let program = folder.join(PROGRAM);
    let written = write(folder, &this).and_then(|()| system::declare(&program, desktop));
    if let Err(e) = written {
        system::forget();
        let _ = remove_files(folder, FILES);
        let _ = fs::remove_dir(folder);
        return Err(e);
    }
    take_images(folder);
    system::allow(&program);
    Ok(program)
}

/// Where the game's images are kept.
pub fn images() -> Option<PathBuf> {
    if place() == Place::Anywhere {
        return settings::file(IMAGES);
    }
    Some(restart::program().ok()?.parent()?.join(IMAGES))
}

/// At launch, once installed: those of an Aaru used before without being installed.
pub fn follow_images() {
    if place() != Place::Anywhere
        && let Some(folder) = restart::program().ok().and_then(Path::parent)
    {
        take_images(folder);
    }
}

/// Nothing is lost if it fails: images are downloaded again.
fn take_images(folder: &Path) {
    let Some(before) = settings::file(IMAGES).filter(|before| before.is_dir()) else {
        return;
    };
    if let Err(e) = move_images(&before, &folder.join(IMAGES)) {
        eprintln!("cannot move the images: {e:#}");
    }
}

/// Copied, then deleted: moved, they would keep the rights of the user's folder on Windows.
fn move_images(from: &Path, to: &Path) -> Result<()> {
    copy_images(from, to)?;
    fs::remove_dir_all(from)?;
    Ok(())
}

/// Only true files and folders, never what leads elsewhere.
fn copy_images(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            copy_images(&entry.path(), &to)?;
        } else if kind.is_file() && !to.exists() {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// Written rather than copied: a copy would keep the mark of what comes from the Internet.
fn write(folder: &Path, program: &[u8]) -> Result<()> {
    let file = folder.join(PROGRAM);
    fs::write(&file, program).context("cannot write the program")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
    }
    write_licenses(folder)
}

fn write_licenses(folder: &Path) -> Result<()> {
    fs::write(folder.join(LICENSES), LICENSES_TEXT).context("cannot write the licenses")
}

/// Puts this version in the place of an older one, as an update does.
pub fn replace(installed: &Installed) -> Result<PathBuf> {
    if cfg!(feature = "driver") {
        return Ok(installed.program.clone());
    }
    ensure!(!system::another_is_open(), Problem::StillOpen);
    let this = fs::read(restart::program()?).context("cannot read this program")?;
    updates::install(&installed.program, &this)?;
    system::allow(&installed.program);
    Ok(installed.program.clone())
}

/// A new folder, that only an administrator can change on Windows. An existing one must hold nothing
/// else than what an unfinished removal left.
fn make_folder(folder: &Path) -> Result<()> {
    if folder.exists() {
        ensure!(only_ours(folder)?, Problem::NotEmpty);
        remove_images(folder)?;
        remove_files(folder, FILES)?;
        fs::remove_dir(folder).context("cannot replace the folder")?;
    }
    system::create_folder(folder).with_context(|| format!("cannot create {}", folder.display()))
}

/// This program does not count as ours to delete: it is in use.
fn only_ours(folder: &Path) -> Result<bool> {
    if restart::program().is_ok_and(|program| program.parent() == Some(folder)) {
        return Ok(false);
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        // Beside our licenses only: alone, this name could be anyone's.
        if name == IMAGES && entry.file_type()?.is_dir() && folder.join(LICENSES).is_file() {
            continue;
        }
        let ours = FILES.iter().any(|file| name.eq_ignore_ascii_case(file));
        if !ours || !entry.file_type()?.is_file() {
            return Ok(false);
        }
    }
    Ok(true)
}

fn remove_images(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder.join(IMAGES)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).context("cannot delete the images")
        }
        _ => Ok(()),
    }
}

/// Never the whole folder: the player may have put something there.
fn remove_files(folder: &Path, files: &[&str]) -> Result<()> {
    for file in files {
        let path = folder.join(file);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(e).with_context(|| format!("cannot delete {}", path.display()));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Opens the window that removes this Aaru, beside it.
pub fn ask_to_uninstall() -> Result<()> {
    Command::new(restart::program()?).arg(UNINSTALL).spawn()?;
    Ok(())
}

/// Removes this Aaru from the computer. Its data only when asked: nothing can bring it back.
/// The program itself goes once it has closed.
pub fn uninstall(data: bool) -> Result<()> {
    if cfg!(feature = "driver") {
        return Ok(());
    }
    let program = restart::program()?;
    let data = settings::file("").filter(|folder| data && folder.exists());
    close(program, data.is_some())?;
    if let Some(data) = &data {
        crate::teyvat::forget_key(data)?;
    }
    remove(program, data.as_deref())
}

/// Closes the Aaru that runs this program: it is asked to quit, as with its own button, then
/// stopped if it does not. `any`: also asks one that is elsewhere, which uses the same data.
fn close(program: &Path, any: bool) -> Result<()> {
    let open = || !system::running(program).is_empty() || (any && system::another_is_open());
    if !open() {
        return Ok(());
    }
    if instance::ask_to_quit() {
        let asked = Instant::now();
        while open() && asked.elapsed() < TO_QUIT {
            thread::sleep(Duration::from_millis(100));
        }
    }
    for id in system::running(program) {
        eprintln!("Aaru did not quit: stopped");
        system::stop(id);
    }
    ensure!(!open(), Problem::StillOpen);
    Ok(())
}

fn remove(program: &Path, data: Option<&Path>) -> Result<()> {
    let folder = program.parent().context("no folder")?;
    crate::startup::forget(program)?;
    if let Some(data) = data {
        fs::remove_dir_all(data).context("cannot delete the data")?;
    }
    remove_images(folder)?;
    remove_files(folder, &FILES[1..])?;
    system::forget();
    system::delete_once_closed(program)
}

/// At launch: the system knows the version of this Aaru, which an update changed.
pub fn follow_update() {
    if place() == Place::Anywhere {
        return;
    }
    let followed = restart::program().and_then(|program| {
        let changed = system::follow_version(program)?;
        match program.parent() {
            Some(folder) if changed => write_licenses(folder),
            _ => Ok(()),
        }
    });
    if let Err(e) = followed {
        eprintln!("cannot tell the system the new version: {e:#}");
    }
}

/// Whether the player chose to use this very program without installing it.
fn kept_as_is(program: &Path) -> bool {
    let known = settings::file(KEPT_AS_IS).and_then(|file| fs::read_to_string(file).ok());
    known.is_some_and(|known| Some(known.as_str()) == program.to_str())
}

/// Not in the settings: they would no longer be those of a first launch.
pub fn keep_as_is() -> Result<()> {
    if cfg!(feature = "driver") {
        return Ok(());
    }
    let program = restart::program()?
        .to_str()
        .context("the path is not in Unicode")?;
    let file = settings::file(KEPT_AS_IS).context("user folder not found")?;
    fs::create_dir_all(file.parent().context("no folder")?)?;
    fs::write(&file, program).with_context(|| file.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    #[ignore = "installs Aaru, run by release.yml"]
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
        remove(&program, Some(&data)).unwrap();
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

    /// In the folders given by `XDG_DATA_HOME` and `XDG_CONFIG_HOME`.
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
        remove(&program, None).unwrap();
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
}
