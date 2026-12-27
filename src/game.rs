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
        let mut open = false;
        while more != 0 && !open {
            open = is_game(&entry.szExeFile);
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        answered.then_some(open)
    }
}

fn is_game(name: &[u16]) -> bool {
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let name = String::from_utf16_lossy(&name[..end]);
    NAMES.iter().any(|game| name.eq_ignore_ascii_case(game))
}
