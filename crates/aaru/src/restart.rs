//! Starting Aaru again, on the version that an update has just installed.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use gpui_kit::App;

use crate::engine::Engine;
use crate::setup::INSTALL;
use crate::startup::HIDDEN;
use crate::tools::Tools;

/// Read at launch: an update renames or deletes the running program.
static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
static WANTED: AtomicBool = AtomicBool::new(false);
/// Starts again to install itself.
static TO_INSTALL: AtomicBool = AtomicBool::new(false);

/// Call first, at launch.
pub fn prepare() {
    if let Ok(program) = env::current_exe() {
        let _ = PROGRAM.set(program);
    }
    #[cfg(windows)]
    if let Some(program) = PROGRAM.get() {
        std::thread::spawn(|| aaru_core::online::updates::clean(program));
    }
}

/// The file to replace, and to start again.
pub fn program() -> Result<&'static Path> {
    let program = PROGRAM.get().context("the program's own path is unknown")?;
    Ok(program)
}

/// Not while Genshin is open: the new Aaru would have missed the login, and could not
/// read the session.
pub fn try_now(cx: &mut App) {
    if !game_is_open() {
        now(cx);
    }
}

/// Even while Genshin is open: for when there is no session to lose.
pub fn now(cx: &mut App) {
    WANTED.store(true, Ordering::Relaxed);
    cx.quit();
}

/// Closes Aaru to open the window that installs it. `false`, and nothing happens, while
/// Genshin is open: its session would be lost.
pub fn to_install(cx: &mut App) -> bool {
    if game_is_open() {
        return false;
    }
    TO_INSTALL.store(true, Ordering::Relaxed);
    now(cx);
    true
}

#[cfg(any(windows, target_os = "linux"))]
fn game_is_open() -> bool {
    // Without an answer, better wait than lose the session.
    aaru_core::capture::game::is_open().unwrap_or(true)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn game_is_open() -> bool {
    false
}

/// Last step of quitting: the capture has stopped and everything is saved. Only a click in
/// the window asks for it: the new one shows its own.
pub fn start_if_wanted(engine: &Engine) {
    if !WANTED.swap(false, Ordering::Relaxed) {
        return;
    }
    // The new one needs the port of the WebSocket.
    engine.set_tools(&Tools::default());
    if let Ok(program) = program() {
        let mut args: Vec<OsString> = env::args_os().skip(1).collect();
        args.retain(|arg| arg != HIDDEN && arg != INSTALL);
        if TO_INSTALL.load(Ordering::Relaxed) {
            args = vec![INSTALL.into()];
        }
        // Windows: as administrator too, it takes over the rights of this one.
        let _ = Command::new(program).args(args).spawn();
    }
}
