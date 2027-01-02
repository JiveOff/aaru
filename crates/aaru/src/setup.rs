//! Installing Aaru, and removing it. There is no other program for that: Aaru, opened from
//! anywhere else, offers to copy itself to its own folder.
//! What the player sees is in `view/setup.rs`.

#[cfg(target_os = "linux")]
#[path = "setup/linux.rs"]
mod system;
#[cfg(not(any(windows, target_os = "linux")))]
#[path = "setup/none.rs"]
mod system;
#[cfg(windows)]
#[path = "setup/windows.rs"]
pub mod system;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{fmt, fs, thread};

use aaru_core::lang::Lang;
use aaru_core::online::updates;
use anyhow::{Context as _, Result, ensure};

use crate::folders::{self, Folders};
use crate::view::OFFICIAL;
use crate::{accounts, instance, restart};

/// Whether Aaru can install itself on this system.
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux"));

/// Offers to install Aaru, even to someone who chose to use it as it is.
pub const INSTALL: &str = "--install";

/// Given by the installed apps of Windows, or by the menu entry on Linux.
pub const UNINSTALL: &str = "--uninstall";

const FOLDER: &str = "Aaru";

/// On Linux, the usual folder of the program is also that of the data. Not on Windows, where only
/// an administrator can write in the folder of the program.
const BESIDE_DATA: bool = cfg!(target_os = "linux");

const PROGRAM: &str = if cfg!(windows) { "aaru.exe" } else { "aaru" };

const LICENSES: &str = "licenses.txt";

/// All that Aaru writes in its folder. The others: during and after an update.
const FILES: &[&str] = if cfg!(windows) {
    &[PROGRAM, LICENSES, "aaru.old.exe", "aaru.new.exe"]
} else {
    &[PROGRAM, LICENSES, "aaru.new"]
};

/// The game's images, in the cache: Aaru downloads them, so they are not data of the player.
/// Until January 2027, an installed Aaru kept them beside its program.
pub(crate) const IMAGES: &str = "images";

/// Where the program is that the player chose to use without installing it.
pub(crate) const KEPT_AS_IS: &str = "not-installed.txt";

/// Those of Aaru and of the libraries inside it: they go with the program.
const LICENSES_TEXT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/licenses.txt"));

/// What an open Aaru has to save itself and quit, before it is closed anyway.
const TO_QUIT: Duration = Duration::from_secs(10);

/// What one that is closing has to end, once it no longer answers.
const TO_CLOSE: Duration = Duration::from_secs(2);

/// From the window that installs Aaru to the one it opens.
const LANGUAGE: &str = "AARU_LANGUAGE";

/// The Aaru that the system knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub program: PathBuf,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    /// `known`: someone who already uses Aaru without having installed it.
    Install {
        known: bool,
    },
    Replace(Installed),
    /// The installed one is at least as recent.
    Open(Installed),
    Uninstall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Not installed, or on a system where it is not needed.
    Anywhere,
    Usual,
    Chosen,
}

/// What the player can do something about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    StillOpen,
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
    // Its copy would no longer be updated with the other programs.
    if !AVAILABLE || cfg!(debug_assertions) || crate::packager::packager().is_some() {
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
    one == other || folders::is_same_file(one, other).unwrap_or(false)
}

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
    system::allow(&program);
    Ok(program)
}

pub fn images() -> Option<PathBuf> {
    let cache = folders::cache("")?;
    Some(match installed_in() {
        Some(program) => images_from_to(program, &cache, folders::is_single()).1,
        None => cache.join(IMAGES),
    })
}

/// At launch, once installed: those that are not where this Aaru looks for them.
/// Nothing is lost if it fails: images are downloaded again.
pub fn follow_images() {
    let (Some(program), Some(cache)) = (installed_in(), folders::cache("")) else {
        return;
    };
    let is_single = folders::is_single();
    // Two at the same time could each rename what the other has only half copied.
    if !is_single && !instance::is_claimed() {
        return;
    }
    let (from, to) = images_from_to(program, &cache, is_single);
    if !from.is_dir() {
        return;
    }
    if let Err(e) = move_images(&from, &to) {
        eprintln!("cannot move the images: {e:#}");
    }
}

/// The folder of this program, if it is the installed one.
fn installed_in() -> Option<&'static Path> {
    if place() == Place::Anywhere {
        return None;
    }
    restart::program().ok()?.parent()
}

/// Of an installed Aaru: where images may be left, and where it keeps them. `is_single`: as long
/// as the old folder is in use, they stay beside the program, as before.
fn images_from_to(program_folder: &Path, cache: &Path, is_single: bool) -> (PathBuf, PathBuf) {
    let (beside, cached) = (program_folder.join(IMAGES), cache.join(IMAGES));
    if is_single {
        (cached, beside)
    } else {
        (beside, cached)
    }
}

/// Copied, then deleted: moved, they would keep the rights of the folder that they leave on
/// Windows. Does nothing if one folder is inside the other, whatever the links.
pub(crate) fn move_images(from: &Path, to: &Path) -> Result<()> {
    let existing = to.ancestors().find(|path| path.exists());
    if let Some(folder) = existing
        && folders::is_inside(folder, from)?
    {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    // Again: a path such as `missing/../images` only leads there once it exists.
    if folders::is_inside(from, to)? || folders::is_inside(to, from)? {
        return Ok(());
    }
    copy_images(from, to, from)?;
    fs::remove_dir_all(from)?;
    Ok(())
}

/// Only true files and folders, never what leads elsewhere. `leaving`: the whole folder that is
/// deleted afterwards, to which a link must not lead back.
fn copy_images(from: &Path, to: &Path, leaving: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    ensure!(
        !folders::is_inside(to, leaving)? && !folders::is_same(to, from)?,
        "{} leads back to the images to move",
        to.display()
    );
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (known, to) = (entry.metadata()?, to.join(entry.file_name()));
        if known.is_dir() {
            copy_images(&entry.path(), &to, leaving)?;
        } else if is_image(&known) && !fs::symlink_metadata(&to).is_ok_and(|to| is_image(&to)) {
            copy_image(&entry.path(), &to)?;
        }
    }
    Ok(())
}

/// Not a link, which may lead to what is deleted, nor the empty file that older versions left for
/// what the site does not have.
fn is_image(known: &fs::Metadata) -> bool {
    known.is_file() && known.len() > 0
}

/// Never leaves half a file under the final name: the next move would keep it, and delete
/// the whole one.
fn copy_image(from: &Path, to: &Path) -> Result<()> {
    let part = to.with_extension("part");
    // Replaced rather than written into: it can be a link.
    let _ = fs::remove_file(&part);
    fs::copy(from, &part)?;
    fs::rename(&part, to)?;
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
/// else than what an unfinished removal left, and the data where it can be there.
fn make_folder(folder: &Path) -> Result<()> {
    if folder.exists() {
        ensure!(only_ours(folder)?, Problem::NotEmpty);
        remove_images(folder)?;
        remove_files(folder, FILES)?;
        if !BESIDE_DATA {
            fs::remove_dir(folder).context("cannot replace the folder")?;
        }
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
        if BESIDE_DATA && name.to_str().is_some_and(folders::is_stored) {
            continue;
        }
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

/// Whether one is open, and not only closing: it may still be saving.
pub fn another_stays_open() -> bool {
    let asked = Instant::now();
    while system::another_is_open() {
        if asked.elapsed() > TO_CLOSE {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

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
    let layouts = folders::layouts();
    close(program, data)?;
    if data {
        for folders in &layouts {
            crate::teyvat::forget_secrets(&folders.data)?;
            crate::tools::forget_identity(&folders.data)?;
        }
    }
    remove(program, &layouts, data)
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

/// `data`: also that of the player.
fn remove(program: &Path, layouts: &[Folders], data: bool) -> Result<()> {
    let folder = program.parent().context("no folder")?;
    crate::startup::forget(program)?;
    delete_stored(layouts, data, folder)?;
    remove_images(folder)?;
    remove_files(folder, &FILES[1..])?;
    system::forget();
    system::delete_once_closed(program)
}

/// What can be had again, and the data only when asked. Both may share a folder.
fn delete_stored(layouts: &[Folders], data: bool, program_folder: &Path) -> Result<()> {
    for folders in layouts {
        for name in [IMAGES, "notebook"] {
            delete(&folders.cache.join(name)).context("cannot delete the images")?;
        }
        if data {
            for folder in [&folders.config, &folders.data, &folders.state] {
                delete_data(folder, program_folder).context("cannot delete the data")?;
            }
        }
        // Unless something else is there.
        let _ = fs::remove_dir(&folders.cache);
        // On Windows, the one that holds them all.
        if let Some(above) = folders
            .cache
            .parent()
            .filter(|above| above.ends_with(FOLDER))
        {
            let _ = fs::remove_dir(above);
        }
    }
    Ok(())
}

/// The whole folder, unless the program is there too, as it usually is on Linux.
fn delete_data(folder: &Path, program_folder: &Path) -> Result<()> {
    if !folders::is_inside(program_folder, folder)? {
        return Ok(delete(folder)?);
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(folders::is_stored) {
            delete(&entry.path())?;
        }
    }
    Ok(())
}

/// A file or a folder, if it is there. Of a link, only the link.
fn delete(path: &Path) -> std::io::Result<()> {
    let is_file = fs::symlink_metadata(path).is_ok_and(|known| known.is_file());
    let deleted = if is_file {
        fs::remove_file(path)
    } else {
        fs::remove_dir_all(path)
    };
    deleted.or_else(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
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
    let known = folders::state(KEPT_AS_IS).and_then(|file| fs::read_to_string(file).ok());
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
    let file = folders::state(KEPT_AS_IS).context("user folder not found")?;
    folders::create(file.parent().context("no folder")?)?;
    fs::write(&file, program).with_context(|| file.display().to_string())
}
