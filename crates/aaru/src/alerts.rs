//! Notifications of the desktop, for what the player is about to lose for good.
//!
//! Each deadline is said once. Never while the game is open, nor over Aaru's own window,
//! whose overview says the same.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux"));

/// The last deadline said of each kind, in the account's folder.
pub type Said = BTreeMap<String, i64>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    /// Whose loss it is.
    pub uid: u64,
    pub kind: &'static str,
    /// Another one is another alert.
    pub deadline: i64,
    pub title: String,
    pub detail: String,
}

/// The first one that was not said yet.
pub fn first_new(alerts: Vec<Alert>, said: &Said) -> Option<Alert> {
    let is_new = |alert: &Alert| said.get(alert.kind) != Some(&alert.deadline);
    alerts.into_iter().find(is_new)
}

static SHOWING: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicBool = AtomicBool::new(false);
static CLICKED: AtomicBool = AtomicBool::new(false);

pub fn showing() -> bool {
    SHOWING.load(Ordering::Relaxed)
}

/// Whether one stayed long enough since the last call, on screen or among the notifications.
pub fn seen() -> bool {
    SEEN.swap(false, Ordering::Relaxed)
}

/// Whether the player clicked one since the last call.
pub fn clicked() -> bool {
    CLICKED.swap(false, Ordering::Relaxed)
}

/// Returns at once: a thread stays with it until it is clicked, or `hide`.
#[cfg(any(windows, target_os = "linux"))]
pub fn show(alert: Alert) {
    SHOWING.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        system::show(&alert);
        SHOWING.store(false, Ordering::Relaxed);
    });
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn show(_: Alert) {}

#[cfg(any(windows, target_os = "linux"))]
pub use system::hide;

#[cfg(not(any(windows, target_os = "linux")))]
pub fn hide() {}

/// By an icon of the notification area: the usual one may be off, and `tray-icon` cannot
/// notify. It needs nothing installed, unlike WinRT's. Windows erases the notification with its
/// icon, even from the list of those that were missed: the icon stays until it has served.
#[cfg(windows)]
mod system {
    use std::ptr;
    use std::sync::atomic::{AtomicPtr, Ordering};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON, NIIF_NOSOUND,
        NIIF_RESPECT_QUIET_TIME, NIIF_USER, NIM_ADD, NIM_DELETE, NIN_BALLOONUSERCLICK,
        NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
        DispatchMessageW, GetMessageW, HWND_MESSAGE, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW,
        MSGFLT_ALLOW, PostQuitMessage, RegisterClassW, SMTO_ABORTIFHUNG, SMTO_BLOCK,
        SendMessageTimeoutW, SetTimer, WM_APP, WM_CLOSE, WM_LBUTTONUP, WM_TIMER, WNDCLASSW,
    };
    use windows_sys::w;

    use super::{Alert, CLICKED, SEEN};

    const FROM_ICON: u32 = WM_APP + 1;
    const SEEN_AFTER_MS: u32 = 60 * 1000;
    const ICON_ID: u32 = 1;
    /// In `aaru.rc`.
    const ICON: usize = 1;
    const ICON_SIZE: i32 = 64;

    static WINDOW: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());

    /// Takes it back. Once this returns, the icon is gone: Aaru may close.
    pub fn hide() {
        let window = WINDOW.load(Ordering::Relaxed);
        if !window.is_null() {
            // SAFETY: a message to our own window, which fails without harm if it is gone.
            unsafe {
                SendMessageTimeoutW(
                    window,
                    WM_CLOSE,
                    0,
                    0,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    1000,
                    ptr::null_mut(),
                );
            }
        }
    }

    fn icon_of(window: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: ICON_ID,
            ..Default::default()
        }
    }

    /// Blocks until it is gone.
    pub fn show(alert: &Alert) {
        // SAFETY: plain system calls, on a window and an icon that only this thread has, and
        // that are given back below.
        unsafe {
            let module = GetModuleHandleW(ptr::null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(answer),
                hInstance: module,
                lpszClassName: w!("AaruAlert"),
                ..Default::default()
            };
            // Fails from the second time on: the class is still there.
            RegisterClassW(&raw const class);
            let window = CreateWindowExW(
                0,
                class.lpszClassName,
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                module,
                ptr::null(),
            );
            if window.is_null() {
                return;
            }
            // Aaru has more rights than the taskbar, whose messages could be refused.
            ChangeWindowMessageFilterEx(window, FROM_ICON, MSGFLT_ALLOW, ptr::null_mut());
            let icon = LoadImageW(
                module,
                ptr::without_provenance(ICON),
                IMAGE_ICON,
                ICON_SIZE,
                ICON_SIZE,
                LR_DEFAULTCOLOR,
            );
            let mut data = NOTIFYICONDATAW {
                uFlags: NIF_ICON | NIF_INFO | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: FROM_ICON,
                hIcon: icon,
                hBalloonIcon: icon,
                dwInfoFlags: NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME,
                ..icon_of(window)
            };
            super::fill(&mut data.szTip, "Aaru");
            super::fill(&mut data.szInfoTitle, &alert.title);
            super::fill(&mut data.szInfo, &alert.detail);
            if Shell_NotifyIconW(NIM_ADD, &raw const data) != 0 {
                WINDOW.store(window, Ordering::Relaxed);
                SetTimer(window, 1, SEEN_AFTER_MS, None);
                let mut message = Default::default();
                while GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&raw const message);
                }
                WINDOW.store(ptr::null_mut(), Ordering::Relaxed);
            }
            DestroyWindow(window);
            if !icon.is_null() {
                DestroyIcon(icon);
            }
        }
    }

    unsafe extern "system" fn answer(
        window: HWND,
        message: u32,
        wide: WPARAM,
        long: LPARAM,
    ) -> LRESULT {
        match message {
            WM_TIMER => SEEN.store(true, Ordering::Relaxed),
            FROM_ICON if [NIN_BALLOONUSERCLICK, WM_LBUTTONUP].contains(&(long as u32)) => {
                CLICKED.store(true, Ordering::Relaxed);
                end(window);
            }
            FROM_ICON => {}
            WM_CLOSE => end(window),
            // SAFETY: what Windows gave, as it is.
            _ => return unsafe { DefWindowProcW(window, message, wide, long) },
        }
        0
    }

    fn end(window: HWND) {
        // SAFETY: gives our icon back, then ends the loop of this thread.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &icon_of(window));
            PostQuitMessage(0);
        }
    }
}

/// By D-Bus, as every desktop understands. Most keep it in a list until it is dismissed.
#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;
    use std::sync::{Mutex, PoisonError};
    use std::thread;
    use std::time::Duration;

    use anyhow::Result;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::Value;

    use super::{Alert, CLICKED, SEEN, SHOWING};

    const SERVICE: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";
    const SEEN_AFTER: Duration = Duration::from_secs(60);
    /// Why one is closed: it only left the screen.
    const EXPIRED: u32 = 1;

    static CURRENT: Mutex<Option<(Proxy<'static>, u32)>> = Mutex::new(None);

    fn take_current() -> Option<(Proxy<'static>, u32)> {
        let mut current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
        current.take()
    }

    fn is_current(id: u32) -> bool {
        let current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
        current.as_ref().is_some_and(|(_, shown)| *shown == id)
    }

    /// Takes it back, without waiting for an answer.
    pub fn hide() {
        if let Some((desktop, id)) = take_current() {
            let _ = desktop.call_noreply("CloseNotification", &(id,));
            SHOWING.store(false, Ordering::Relaxed);
        }
    }

    /// Blocks until it is gone.
    pub fn show(alert: &Alert) {
        if let Err(e) = follow(alert) {
            eprintln!("cannot notify: {e:#}");
        }
        take_current();
    }

    fn follow(alert: &Alert) -> Result<()> {
        let desktop = Proxy::new(&Connection::session()?, SERVICE, PATH, SERVICE)?;
        let can: Vec<String> = desktop.call("GetCapabilities", &())?;
        let keeps = can.iter().any(|name| name == "persistence");
        // Before it shows: nothing must be missed.
        let signals = desktop.receive_all_signals()?;
        let hints = HashMap::from([
            // The icon and the name, from the entry of the menu.
            ("desktop-entry", Value::from("aaru")),
            ("suppress-sound", Value::from(true)),
        ]);
        let id: u32 = desktop.call(
            "Notify",
            &(
                "Aaru",
                0_u32,
                "aaru",
                &alert.title,
                &alert.detail,
                // What a click on it does. Its name is not shown.
                ["default", "Aaru"].as_slice(),
                hints,
                -1_i32,
            ),
        )?;
        *CURRENT.lock().unwrap_or_else(PoisonError::into_inner) = Some((desktop, id));
        thread::spawn(move || {
            thread::sleep(SEEN_AFTER);
            if is_current(id) {
                SEEN.store(true, Ordering::Relaxed);
            }
        });
        for signal in signals {
            let header = signal.header();
            let body = signal.body();
            match header.member().map(|name| name.as_str()) {
                Some("ActionInvoked") if body.deserialize::<(u32, &str)>()?.0 == id => {
                    CLICKED.store(true, Ordering::Relaxed);
                    hide();
                    break;
                }
                Some("NotificationClosed") => {
                    let (closed, why): (u32, u32) = body.deserialize()?;
                    if closed != id || (why == EXPIRED && keeps) {
                        continue;
                    }
                    // By the player, unless `hide` came first.
                    if is_current(id) {
                        SEEN.store(true, Ordering::Relaxed);
                    }
                    break;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Cut to fit, the zero at the end included.
#[cfg_attr(not(windows), allow(dead_code))]
fn fill(field: &mut [u16], text: &str) {
    let mut at = 0;
    for letter in text.chars() {
        if at + letter.len_utf16() >= field.len() {
            break;
        }
        at += letter.encode_utf16(&mut field[at..]).len();
    }
    field[at..].fill(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deadline_is_said_once() {
        let alert = |kind, deadline| Alert {
            uid: 1,
            kind,
            deadline,
            title: String::new(),
            detail: String::new(),
        };
        let both = vec![alert("wishes", 5), alert("fights", 90)];
        let mut said = Said::new();
        assert_eq!(first_new(both.clone(), &said), Some(both[0].clone()));
        said.insert("wishes".into(), 5);
        assert_eq!(first_new(both.clone(), &said), Some(both[1].clone()));
        said.insert("fights".into(), 90);
        assert_eq!(first_new(both, &said), None);
        // Read again since: the next one is another deadline.
        let later = alert("wishes", 9);
        assert_eq!(first_new(vec![later.clone()], &said), Some(later));
    }

    #[test]
    fn a_long_text_is_cut_between_letters() {
        let mut field = [7; 5];
        fill(&mut field, "ab");
        assert_eq!(field, [97, 98, 0, 0, 0]);
        fill(&mut field, "abc🎲");
        assert_eq!(field, [97, 98, 99, 0, 0]);
    }
}
