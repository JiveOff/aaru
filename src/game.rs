//! Whether the game is open. Only reads the system's list of process names: the
//! game's process itself is never opened.

use std::mem::size_of;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

/// The global and Chinese versions.
const NAMES: [&str; 2] = ["GenshinImpact.exe", "YuanShen.exe"];

/// `None` when the system does not answer.
pub fn is_open() -> Option<bool> {
    find().map(|id| id.is_some())
}

/// The game's process, if it is open. `None` when the system does not answer.
pub fn find() -> Option<Option<u32>> {
    first(|entry| is_named(entry, &NAMES))
}

/// Whether a program of this name is open, other than the process `own`. `None` when the
/// system does not answer.
pub fn another(name: &str, own: u32) -> Option<bool> {
    first(|entry| entry.th32ProcessID != own && is_named(entry, &[name])).map(|id| id.is_some())
}

/// The first process of the list that is `wanted`.
fn first(wanted: impl Fn(&PROCESSENTRY32W) -> bool) -> Option<Option<u32>> {
    // SAFETY: plain system calls. `entry` outlives them and `dwSize` holds its
    // size, as they require; the handle is valid, and closed once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry);
        let answered = more != 0;
        let mut found = None;
        while more != 0 && found.is_none() {
            found = wanted(&entry).then_some(entry.th32ProcessID);
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        answered.then_some(found)
    }
}

fn is_named(entry: &PROCESSENTRY32W, names: &[&str]) -> bool {
    let name = &entry.szExeFile;
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let name = String::from_utf16_lossy(&name[..end]);
    names.iter().any(|known| name.eq_ignore_ascii_case(known))
}
