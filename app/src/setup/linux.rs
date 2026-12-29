//! What the desktop knows of an installed Aaru: its entry in the applications menu, which
//! also tells where it is and its version.

use std::fs;
use std::path::{Path, PathBuf};

use aaru_core::updates;
use anyhow::{Context as _, Result};

use super::{FOLDER, Installed, PROGRAM, same};
use crate::{desktop, instance, startup};

pub fn installed() -> Option<Installed> {
    let in_menu = desktop::installed().map(|(program, version)| Installed { program, version });
    in_menu.filter(|it| it.program.is_file()).or_else(|| {
        // The entry of the menu may have been deleted or written again by something else.
        let program = programs().join(FOLDER).join(PROGRAM);
        program.is_file().then(|| Installed {
            program,
            version: String::new(),
        })
    })
}

/// Of this user only: no right is needed there.
pub fn programs() -> PathBuf {
    desktop::data_folder().unwrap_or_else(|_| "/".into())
}

/// It also shows its window.
pub fn another_is_open() -> bool {
    instance::is_open()
}

pub fn create_folder(folder: &Path) -> Result<()> {
    Ok(fs::create_dir_all(folder)?)
}

/// The entry of the menu, and the opening with the computer if another Aaru had it.
pub fn declare(program: &Path, _: bool) -> Result<()> {
    desktop::add_to_menu(program, Some(updates::VERSION))
        .context("cannot write the applications menu")?;
    if startup::is_on()? {
        desktop::startup::add(program)?;
    }
    Ok(())
}

/// Whether it changed.
pub fn follow_version(program: &Path) -> Result<bool> {
    let known = desktop::installed();
    if known.is_some_and(|(known, version)| same(&known, program) && version == updates::VERSION) {
        return Ok(false);
    }
    desktop::add_to_menu(program, Some(updates::VERSION))?;
    Ok(true)
}

/// What `declare` did.
pub fn forget() {
    desktop::remove_from_menu();
}

/// The right to read the network belongs to the file, so each new one needs it. Aaru asks
/// again when it opens without it: a refusal stops nothing here.
pub fn allow(program: &Path) {
    match desktop::allow(program) {
        Ok(true) => {}
        Ok(false) => eprintln!("the password window was closed"),
        Err(e) => eprintln!("cannot ask for the right to capture: {e:#}"),
    }
}

/// Linux keeps the running program until it closes.
pub fn delete_once_closed(program: &Path) -> Result<()> {
    fs::remove_file(program).context("cannot delete the program")?;
    // Something else may be there.
    let _ = program.parent().map(fs::remove_dir);
    Ok(())
}
