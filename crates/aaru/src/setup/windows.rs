//! What Windows knows of an installed app: its folder, its shortcuts, and its line in the
//! list of installed apps.

use std::os::windows::ffi::OsStringExt as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, process, thread};

use aaru_core::capture::game;
use aaru_core::online::updates;
use anyhow::{Context as _, Result, anyhow};
use windows::Win32::Foundation::{CloseHandle, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, IPersistFile,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_ProgramFiles, FOLDERID_PublicDesktop, IShellLinkW,
    KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface as _, PCWSTR, PWSTR, w};
use windows_registry::LOCAL_MACHINE;

use super::{Installed, PROGRAM, UNINSTALL, same};

/// The line of Aaru among the installed apps.
const APP: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Aaru";
const SHORTCUT: &str = "Aaru.lnk";

pub fn installed() -> Option<Installed> {
    let app = LOCAL_MACHINE.open(APP).ok()?;
    let folder = PathBuf::from(app.get_string("InstallLocation").ok()?);
    let program = folder.join(PROGRAM);
    program.is_file().then(|| Installed {
        program,
        version: app.get_string("DisplayVersion").unwrap_or_default(),
    })
}

pub fn programs() -> PathBuf {
    known_folder(&FOLDERID_ProgramFiles).unwrap_or_else(|_| r"C:\Program Files".into())
}

/// Asked to Windows: the variables of the user could say anything.
fn known_folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: the text is ours to free, once copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let folder = std::ffi::OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.as_ptr().cast()));
        Ok(folder.into())
    }
}

/// Without an answer, better go on: Windows refuses by itself to delete what is in use.
pub fn another_is_open() -> bool {
    !others().is_empty()
}

fn others() -> Vec<u32> {
    let mut all = game::all(&[PROGRAM]).unwrap_or_default();
    all.retain(|id| *id != process::id());
    all
}

/// The processes that run this very program, apart from this one.
pub fn running(program: &Path) -> Vec<u32> {
    let mut all = others();
    all.retain(|id| program_of(*id).is_some_and(|other| same(&other, program)));
    all
}

fn program_of(id: u32) -> Option<PathBuf> {
    let mut path = vec![0; 32_768];
    let mut length = path.len() as u32;
    // SAFETY: the process is closed once, and Windows writes at most `length` in `path`.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let path = PWSTR(path.as_mut_ptr());
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path, &mut length);
        let _ = CloseHandle(process);
        found.ok()?;
    }
    let path = path.get(..length as usize)?;
    Some(std::ffi::OsString::from_wide(path).into())
}

/// Without letting it save anything. Waits for its end, for a while.
pub fn stop(id: u32) {
    // SAFETY: the process is closed once, after its last use.
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, id) {
            let _ = TerminateProcess(process, 1);
            WaitForSingleObject(process, 3000);
            let _ = CloseHandle(process);
        }
    }
}

/// Everyone can open what is inside, only administrators and Windows can change it.
pub fn create_folder(folder: &Path) -> Result<()> {
    let rights = w!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)");
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `descriptor` is made by Windows, used by the second call, then freed once.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rights,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let created = CreateDirectoryW(&HSTRING::from(folder), Some(&security));
        LocalFree(Some(HLOCAL(descriptor.0)));
        Ok(created?)
    }
}

/// The shortcuts, for all the users of the computer, and the line among the installed apps.
pub fn declare(program: &Path, desktop: bool) -> Result<()> {
    let folder = program.parent().context("no folder")?;
    let mut shortcuts = vec![known_folder(&FOLDERID_CommonPrograms)?];
    if desktop {
        shortcuts.push(known_folder(&FOLDERID_PublicDesktop)?);
    }
    let target = program.to_owned();
    with_com(move || {
        shortcuts
            .iter()
            .try_for_each(|folder| shortcut(&folder.join(SHORTCUT), &target))
    })
    .context("cannot make the shortcuts")?;
    let text = |path: &Path| path.to_str().map(str::to_owned).context("not in Unicode");
    let app = LOCAL_MACHINE.create(APP)?;
    app.set_string("DisplayName", "Aaru")?;
    app.set_string("Publisher", "JiveOff")?;
    app.set_string("DisplayIcon", text(program)?)?;
    app.set_string("InstallLocation", text(folder)?)?;
    app.set_string("URLInfoAbout", env!("CARGO_PKG_REPOSITORY"))?;
    let remove = format!("\"{}\" {UNINSTALL}", text(program)?);
    app.set_string("UninstallString", remove)?;
    app.set_u32("NoModify", 1)?;
    app.set_u32("NoRepair", 1)?;
    follow_version(program)?;
    Ok(())
}

/// Whether it changed.
pub fn follow_version(_: &Path) -> Result<bool> {
    let app = LOCAL_MACHINE.create(APP)?;
    if app.get_string("DisplayVersion").ok().as_deref() == Some(updates::VERSION) {
        return Ok(false);
    }
    // In kilobytes.
    app.set_u32("EstimatedSize", (super::size() / 1024) as u32)?;
    app.set_string("DisplayVersion", updates::VERSION)?;
    Ok(true)
}

/// What `declare` did. Nothing stops there: a shortcut may have been deleted by hand.
pub fn forget() {
    for id in [&FOLDERID_CommonPrograms, &FOLDERID_PublicDesktop] {
        if let Ok(folder) = known_folder(id) {
            let _ = fs::remove_file(folder.join(SHORTCUT));
        }
    }
    let _ = LOCAL_MACHINE.remove_tree(APP);
}

/// Nothing more to ask: Aaru runs as administrator.
pub fn allow(_: &Path) {}

fn shortcut(file: &Path, target: &Path) -> Result<()> {
    // SAFETY: called by `with_com`, with texts that outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target))?;
        if let Some(folder) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(file), true)?;
    }
    Ok(())
}

/// In a thread of its own, since these parts of Windows want it set up in a certain way.
pub fn with_com<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let thread = thread::spawn(move || {
        // SAFETY: closed below, once `work` has dropped all it got.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        let done = work();
        // SAFETY: as above.
        unsafe { CoUninitialize() };
        done
    });
    thread.join().map_err(|_| anyhow!("the thread crashed"))?
}

/// Windows keeps a running program, but lets it change its name. Under the new one, a small
/// command deletes it, then the folder if nothing else is there; at worst, Windows does it
/// when the computer starts again. An Aaru installed in the meantime is not concerned.
pub fn delete_once_closed(program: &Path) -> Result<()> {
    let folder = program.parent().context("no folder")?;
    let gone = folder.join(format!("aaru.removed-{}.exe", process::id()));
    fs::rename(program, &gone).context("cannot remove the program")?;
    for path in [&*gone, folder] {
        // SAFETY: the text outlives the call.
        let _ = unsafe {
            MoveFileExW(
                &HSTRING::from(path),
                PCWSTR::null(),
                MOVEFILE_DELAY_UNTIL_REBOOT,
            )
        };
    }
    let system = system_folder()?;
    // The paths go through variables: nothing in them can be taken for a command.
    let command = r#"/d /c "for /l %i in (1,1,60) do @(del /f /q "%AARU_FILE%" 2>nul & if exist "%AARU_FILE%" (ping.exe -n 2 127.0.0.1 >nul) else (rd "%AARU_FOLDER%" 2>nul & exit))""#;
    let spawned = Command::new(system.join("cmd.exe"))
        .raw_arg(command)
        .env_clear()
        .env("SystemRoot", system.parent().unwrap_or(&system))
        .env("PATH", &system)
        .env("AARU_FILE", &gone)
        .env("AARU_FOLDER", folder)
        .current_dir(&system)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn();
    if let Err(e) = spawned {
        eprintln!("the program will go when the computer starts again: {e}");
    }
    Ok(())
}

fn system_folder() -> Result<PathBuf> {
    let mut path = [0; 260];
    // SAFETY: Windows writes in `path`, at most its size.
    let length = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    let path = path.get(..length).filter(|path| !path.is_empty());
    let path = path.context("no system folder")?;
    Ok(std::ffi::OsString::from_wide(path).into())
}
