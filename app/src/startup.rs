//! Opening Aaru with the computer, straight in the notification area. The system keeps this
//! setting: Aaru only asks it.

use std::path::Path;

use anyhow::Result;

use crate::restart;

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

/// A task of Windows' scheduler. The usual ways, the registry and the Startup folder, do not
/// open a program that asks for administrator rights. A task does, without a prompt.
#[cfg(windows)]
mod system {
    use std::env;
    use std::path::{Path, PathBuf};
    use std::thread;

    use anyhow::{Context as _, Result, anyhow};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::System::TaskScheduler::{
        IExecAction, ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE,
        TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::{BSTR, Interface as _};

    use super::HIDDEN;

    /// The program that the task opens. `None`: no task, or turned off by the player.
    pub fn program() -> Result<Option<PathBuf>> {
        program_of(name()?)
    }

    pub fn add(program: &Path) -> Result<()> {
        add_as(name()?, program)
    }

    pub fn remove() -> Result<()> {
        remove_as(name()?)
    }

    fn program_of(name: String) -> Result<Option<PathBuf>> {
        with_tasks(move |folder| {
            // SAFETY: calls to the scheduler, with values that outlive them.
            unsafe {
                let task = match folder.GetTask(&BSTR::from(name)) {
                    Ok(task) => task,
                    Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(None),
                    Err(e) => return Err(e.into()),
                };
                if !task.Enabled()?.as_bool() {
                    return Ok(None);
                }
                let action = task.Definition()?.Actions()?.get_Item(1)?;
                let mut path = BSTR::new();
                action.cast::<IExecAction>()?.Path(&mut path)?;
                Ok(Some(PathBuf::from(path.to_string())))
            }
        })
    }

    fn add_as(name: String, program: &Path) -> Result<()> {
        let task = task(program, &user()?)?;
        with_tasks(move |folder| {
            // The text goes straight to the scheduler: another program could change a file.
            // SAFETY: as above.
            unsafe {
                folder.RegisterTask(
                    &BSTR::from(name),
                    &BSTR::from(task),
                    TASK_CREATE_OR_UPDATE.0,
                    &VARIANT::default(),
                    &VARIANT::default(),
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &VARIANT::default(),
                )?;
            }
            Ok(())
        })
    }

    fn remove_as(name: String) -> Result<()> {
        with_tasks(move |folder| {
            // SAFETY: as above.
            match unsafe { folder.DeleteTask(&BSTR::from(name), 0) } {
                Err(e) if e.code() != ERROR_FILE_NOT_FOUND.to_hresult() => Err(e.into()),
                _ => Ok(()),
            }
        })
    }

    /// In a thread of its own, since the scheduler wants it set up in a certain way.
    fn with_tasks<T: Send + 'static>(
        work: impl FnOnce(&ITaskFolder) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let thread = thread::spawn(move || {
            // SAFETY: closed below, once `work` has dropped all it got from the scheduler.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            let done = root().and_then(|folder| work(&folder));
            // SAFETY: as above.
            unsafe { CoUninitialize() };
            done
        });
        let done = thread
            .join()
            .map_err(|_| anyhow!("the scheduler's thread crashed"));
        done?.context("Windows' task scheduler")
    }

    fn root() -> Result<ITaskFolder> {
        // SAFETY: called by `with_tasks`, on a thread that is ready for it.
        unsafe {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            service.Connect(&none, &none, &none, &none)?;
            Ok(service.GetFolder(&BSTR::from("\\"))?)
        }
    }

    /// The scheduler is common to all the users of the computer.
    fn name() -> Result<String> {
        Ok(format!("Aaru ({})", env::var("USERNAME")?))
    }

    fn user() -> Result<String> {
        Ok(format!(
            "{}\\{}",
            env::var("USERDOMAIN")?,
            env::var("USERNAME")?
        ))
    }

    fn task(program: &Path, user: &str) -> Result<String> {
        let program = program.to_str().context("the path is not in Unicode")?;
        Ok(super::task(program, user, HIDDEN))
    }

    /// Under another name than the real one, which stays as it is.
    #[test]
    #[ignore = "needs administrator rights, run by release.yml"]
    fn the_scheduler_takes_the_task() {
        let name = || format!("Aaru test {}", std::process::id());
        let program = Path::new(r"C:\R&D <1>\aaru.exe");
        assert_eq!(program_of(name()).unwrap(), None);
        add_as(name(), program).unwrap();
        add_as(name(), program).unwrap();
        let known = program_of(name());
        remove_as(name()).unwrap();
        assert_eq!(known.unwrap().unwrap(), program);
        assert_eq!(program_of(name()).unwrap(), None);
        remove_as(name()).unwrap();
    }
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
