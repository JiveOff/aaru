//! Opening Aaru with the computer, straight in the notification area. The system keeps this
//! setting: Aaru only asks it.

use std::path::Path;

use anyhow::{Result, ensure};

use crate::restart;
use crate::setup::{self, Place};

/// On Windows, only from the usual folder of installed programs.
pub fn available() -> bool {
    if cfg!(windows) {
        setup::place() == Place::Usual
    } else {
        cfg!(target_os = "linux")
    }
}

/// Given to an Aaru opened by the system: no window.
pub const HIDDEN: &str = "--hidden";

pub fn is_on() -> Result<bool> {
    system::program().map(|program| program.is_some())
}

pub fn set(on: bool) -> Result<()> {
    if on {
        ensure!(
            available(),
            "Aaru is not in the folder of installed programs"
        );
        system::add(restart::program()?)
    } else {
        system::remove()
    }
}

/// The folder of Aaru was moved: the system would open nothing. Another copy of Aaru that is
/// still there stays the one to open.
pub fn follow_move(program: &Path) {
    if !available() {
        return;
    }
    let moved = system::program().map(|known| known.is_some_and(|known| !known.exists()));
    if let Err(e) = moved.and_then(|moved| if moved { system::add(program) } else { Ok(()) }) {
        eprintln!("cannot update the opening with the computer: {e:#}");
    }
}

#[cfg(target_os = "linux")]
use crate::desktop::startup as system;

#[cfg(windows)]
#[path = "startup/windows.rs"]
mod system;

/// This program is going away.
#[cfg(any(windows, target_os = "linux"))]
pub fn forget(program: &Path) -> Result<()> {
    system::forget(program)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn forget(_: &Path) -> Result<()> {
    Ok(())
}

/// By default, a task stops after three days, does not start on battery, and runs after the
/// other programs (priority 7).
#[cfg(any(windows, test))]
fn task(program: &str, user: &str, argument: &str) -> String {
    let escaped = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let (program, user) = (escaped(program), escaped(user));
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Opens Aaru when you log in. Turned on in Aaru's settings.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger><UserId>{user}</UserId></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{program}</Command><Arguments>{argument}</Arguments></Exec>
  </Actions>
</Task>"#
    )
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use std::path::{Path, PathBuf};

    use anyhow::{Result, bail};

    pub fn program() -> Result<Option<PathBuf>> {
        Ok(None)
    }

    pub fn add(_: &Path) -> Result<()> {
        bail!("only on Windows and Linux")
    }

    pub fn remove() -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_strange_folder_stays_in_the_task() {
        let task = super::task(r"C:\R&D <1>\aaru.exe", r"PC\Zoé", super::HIDDEN);
        assert!(task.contains(
            r"<Command>C:\R&amp;D &lt;1&gt;\aaru.exe</Command><Arguments>--hidden</Arguments>"
        ));
        assert_eq!(task.matches(r"<UserId>PC\Zoé</UserId>").count(), 2);
    }
}
