//! A task of Windows' scheduler. The usual ways, the registry and the Startup folder, do not
//! open a program that asks for administrator rights. A task does, without a prompt.

use std::env;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{
    IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE,
    TASK_ENUM_HIDDEN, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Interface as _};

use super::HIDDEN;
use crate::setup::{same, system::with_com};

/// Followed by the user: the scheduler is common to all of them.
const NAME: &str = "Aaru (";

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
            opened_by(&task).map(Some)
        }
    })
}

fn opened_by(task: &IRegisteredTask) -> Result<PathBuf> {
    // SAFETY: as above.
    unsafe {
        let action = task.Definition()?.Actions()?.get_Item(1)?;
        let mut path = BSTR::new();
        action.cast::<IExecAction>()?.Path(&mut path)?;
        Ok(PathBuf::from(path.to_string()))
    }
}

/// The tasks that open this program, for all the users of the computer.
pub fn forget(program: &Path) -> Result<()> {
    let program = program.to_owned();
    with_tasks(move |folder| {
        // SAFETY: as above.
        unsafe {
            let tasks = folder.GetTasks(TASK_ENUM_HIDDEN.0)?;
            // From the last one: their numbers change as they go. They start at 1.
            for number in (1..=tasks.Count()?).rev() {
                let task = tasks.get_Item(&VARIANT::from(number))?;
                let name = task.Name()?;
                let ours = name.to_string().starts_with(NAME);
                if ours && opened_by(&task).is_ok_and(|known| same(&known, &program)) {
                    folder.DeleteTask(&name, 0)?;
                }
            }
        }
        Ok(())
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

fn with_tasks<T: Send + 'static>(
    work: impl FnOnce(&ITaskFolder) -> Result<T> + Send + 'static,
) -> Result<T> {
    with_com(|| root().and_then(|folder| work(&folder))).context("Windows' task scheduler")
}

fn root() -> Result<ITaskFolder> {
    // SAFETY: called through `with_com`, on a thread that is ready for it.
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none)?;
        Ok(service.GetFolder(&BSTR::from("\\"))?)
    }
}

fn name() -> Result<String> {
    Ok(format!("{NAME}{})", env::var("USERNAME")?))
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
    let name = || format!("{NAME}test {})", std::process::id());
    let program = Path::new(r"C:\R&D <1>\aaru.exe");
    assert_eq!(program_of(name()).unwrap(), None);
    add_as(name(), program).unwrap();
    add_as(name(), program).unwrap();
    let known = program_of(name());
    remove_as(name()).unwrap();
    assert_eq!(known.unwrap().unwrap(), program);
    assert_eq!(program_of(name()).unwrap(), None);
    remove_as(name()).unwrap();
    add_as(name(), program).unwrap();
    forget(Path::new(r"C:\other\aaru.exe")).unwrap();
    assert!(program_of(name()).unwrap().is_some());
    forget(program).unwrap();
    assert_eq!(program_of(name()).unwrap(), None);
}
