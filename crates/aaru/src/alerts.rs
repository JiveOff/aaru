//! Windows' notifications, for what the player is about to lose for good.
//!
//! Each deadline is said once. Never while the game is open, nor over Aaru's own window,
//! whose overview says the same.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub const AVAILABLE: bool = cfg!(windows);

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

static SEEN: AtomicBool = AtomicBool::new(false);
static CLICKED: AtomicBool = AtomicBool::new(false);

/// Whether one really showed since the last call. With Do Not Disturb, Windows takes it back
/// at once.
pub fn seen() -> bool {
    SEEN.swap(false, Ordering::Relaxed)
}

/// Whether the player clicked one since the last call.
pub fn clicked() -> bool {
    CLICKED.swap(false, Ordering::Relaxed)
}

/// Returns at once: a thread stays with it, see `seen` and `clicked`.
#[cfg(windows)]
pub fn show(alert: Alert) {
    std::thread::spawn(move || system::show(&alert));
}

#[cfg(not(windows))]
pub fn show(_: Alert) {}

/// By an icon of the notification area, there for as long as the notification: the usual one
/// may be off, and `tray-icon` cannot notify. It needs nothing installed, unlike WinRT's.
#[cfg(windows)]
mod system {
    use std::cell::Cell;
    use std::ptr;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON, NIIF_NOSOUND,
        NIIF_RESPECT_QUIET_TIME, NIIF_USER, NIM_ADD, NIM_DELETE, NIN_BALLOONHIDE, NIN_BALLOONSHOW,
        NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
        DispatchMessageW, GetMessageW, HWND_MESSAGE, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW,
        MSGFLT_ALLOW, PostQuitMessage, RegisterClassW, SetTimer, WM_APP, WM_TIMER, WNDCLASSW,
    };
    use windows_sys::w;

    use super::{Alert, CLICKED, SEEN};

    const FROM_ICON: u32 = WM_APP + 1;
    /// Windows may never say that the notification is gone.
    const LONGEST_MS: u32 = 5 * 60 * 1000;
    /// Gone sooner, nobody saw it.
    const SEEN_AFTER: Duration = Duration::from_secs(1);
    /// Timers.
    const LONGEST: usize = 1;
    const STILL_THERE: usize = 2;
    /// In `aaru.rc`.
    const ICON: usize = 1;
    const ICON_SIZE: i32 = 64;

    thread_local! {
        static ADDED: Cell<Option<Instant>> = const { Cell::new(None) };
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
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: window,
                uID: 1,
                uFlags: NIF_ICON | NIF_INFO | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: FROM_ICON,
                hIcon: icon,
                hBalloonIcon: icon,
                dwInfoFlags: NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME,
                ..Default::default()
            };
            super::fill(&mut data.szTip, "Aaru");
            super::fill(&mut data.szInfoTitle, &alert.title);
            super::fill(&mut data.szInfo, &alert.detail);
            ADDED.set(Some(Instant::now()));
            if Shell_NotifyIconW(NIM_ADD, &raw const data) != 0 {
                SetTimer(window, LONGEST, LONGEST_MS, None);
                let mut message = Default::default();
                while GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&raw const message);
                }
                Shell_NotifyIconW(NIM_DELETE, &raw const data);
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
        let gone = match message {
            WM_TIMER if wide == STILL_THERE => {
                SEEN.store(true, Ordering::Relaxed);
                false
            }
            WM_TIMER => true,
            FROM_ICON => match long as u32 {
                NIN_BALLOONSHOW => {
                    // SAFETY: a timer of our own window.
                    unsafe { SetTimer(window, STILL_THERE, SEEN_AFTER.as_millis() as u32, None) };
                    false
                }
                NIN_BALLOONUSERCLICK => {
                    SEEN.store(true, Ordering::Relaxed);
                    CLICKED.store(true, Ordering::Relaxed);
                    true
                }
                NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE => {
                    if ADDED.get().is_some_and(|at| at.elapsed() >= SEEN_AFTER) {
                        SEEN.store(true, Ordering::Relaxed);
                    }
                    true
                }
                _ => false,
            },
            // SAFETY: what Windows gave, as it is.
            _ => return unsafe { DefWindowProcW(window, message, wide, long) },
        };
        if gone {
            // SAFETY: ends the loop of this thread.
            unsafe { PostQuitMessage(0) };
        }
        0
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
