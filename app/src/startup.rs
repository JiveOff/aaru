//! Opening Aaru with the computer, straight in the notification area. The system keeps this
//! setting: Aaru only asks it.

use std::path::Path;

use anyhow::Result;

use crate::restart;

/// Not on Windows yet: it comes with the installer.
pub const AVAILABLE: bool = cfg!(target_os = "linux");

/// Given to an Aaru opened by the system: no window.
pub const HIDDEN: &str = "--hidden";

pub fn is_on() -> Result<bool> {
    system::program().map(|program| program.is_some())
}

pub fn set(on: bool) -> Result<()> {
    if on {
        system::add(restart::program()?)
    } else {
        system::remove()
    }
}

/// The folder of Aaru was moved: the system would open nothing. Another copy of Aaru that is
/// still there stays the one to open.
pub fn follow_move(program: &Path) {
    let moved = system::program().map(|known| known.is_some_and(|known| !known.exists()));
    if let Err(e) = moved.and_then(|moved| if moved { system::add(program) } else { Ok(()) }) {
        eprintln!("cannot update the opening with the computer: {e:#}");
    }
}

#[cfg(target_os = "linux")]
use crate::desktop::startup as system;

#[cfg(not(target_os = "linux"))]
mod system {
    use std::path::{Path, PathBuf};

    use anyhow::{Result, bail};

    pub fn program() -> Result<Option<PathBuf>> {
        Ok(None)
    }

    pub fn add(_: &Path) -> Result<()> {
        bail!("only on Linux")
    }

    pub fn remove() -> Result<()> {
        Ok(())
    }
}
