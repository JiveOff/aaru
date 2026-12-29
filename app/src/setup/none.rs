//! Nothing to install on the other systems. A build with the `driver` feature shows the
//! window anywhere, and pretends.

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::Installed;

pub fn installed() -> Option<Installed> {
    None
}

pub fn program_files() -> PathBuf {
    PathBuf::from(r"C:\Program Files")
}

pub fn another_is_open() -> bool {
    false
}

pub fn running(_: &Path) -> Vec<u32> {
    Vec::new()
}

pub fn stop(_: u32) {}

pub fn create_folder(folder: &Path) -> Result<()> {
    Ok(std::fs::create_dir(folder)?)
}

pub fn declare(_: &Path, _: bool) -> Result<()> {
    Ok(())
}

pub fn follow_version() -> Result<bool> {
    Ok(false)
}

pub fn forget() {}

pub fn delete_once_closed(_: &Path) -> Result<()> {
    Ok(())
}
