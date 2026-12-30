//! The overlay's window, seen from Windows: it covers the game's window, follows
//! it, and lets every click through. The game itself is not touched: only the
//! position of its window is read, and whether Windows shows the mouse's pointer.

use std::time::{Duration, Instant};

use aaru_core::capture::game;
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK, MapVirtualKeyExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, FindWindowExW, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetClientRect, GetCursorInfo, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
    HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, LWA_ALPHA, SW_HIDE, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_sys::w;

use super::Keys;

/// Listing the processes is not free.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// Where the keys are on the keyboard, whatever is printed on them.
const SKILL: u32 = 0x12;
const BURST: u32 = 0x10;
const SLOTS: [u32; 4] = [0x02, 0x03, 0x04, 0x05];

pub struct Follower {
    own: HWND,
    styled: bool,
    game: Option<HWND>,
    looked: Option<Instant>,
}

impl Follower {
    pub fn new(window: &Window) -> Option<Self> {
        let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
        else {
            return None;
        };
        Some(Self {
            own: handle.hwnd.get() as HWND,
            styled: false,
            game: None,
            looked: None,
        })
    }

    /// Puts the overlay over the game, or hides it when the game is not in
    /// front. Tells whether it shows. Windows answers with messages to the
    /// overlay: never call this while the application is being updated.
    pub fn follow(&mut self, wanted: bool) -> bool {
        let place = if wanted { self.place() } else { None };
        // SAFETY: plain system calls on our own window. They fail without harm if
        // it is gone, and `now` outlives the call that fills it.
        unsafe {
            let Some(place) = place else {
                if IsWindowVisible(self.own) != 0 {
                    ShowWindow(self.own, SW_HIDE);
                }
                return false;
            };
            if !self.styled {
                self.let_clicks_through();
                self.styled = true;
            }
            let mut now = RECT::default();
            GetWindowRect(self.own, &mut now);
            let edges = |r: &RECT| (r.left, r.top, r.right, r.bottom);
            if IsWindowVisible(self.own) == 0 || edges(&now) != edges(&place) {
                SetWindowPos(
                    self.own,
                    HWND_TOPMOST,
                    place.left,
                    place.top,
                    place.right - place.left,
                    place.bottom - place.top,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                );
            }
        }
        true
    }

    /// What is printed on the game's default keys, with the player's keyboard.
    pub fn keys(&self) -> Keys {
        let Some(game) = self.game else {
            return Keys::default();
        };
        // SAFETY: a plain system call, which answers 0 when it fails.
        keys(unsafe { GetWindowThreadProcessId(game, std::ptr::null_mut()) })
    }

    /// The inside of the game's window, on the screen.
    fn place(&mut self) -> Option<RECT> {
        let game = self.game()?;
        // SAFETY: plain system calls. The structures they fill outlive them.
        unsafe {
            if GetForegroundWindow() != game || IsIconic(game) != 0 {
                return None;
            }
            let mut inside = RECT::default();
            let mut corner = POINT::default();
            if GetClientRect(game, &mut inside) == 0 || ClientToScreen(game, &mut corner) == 0 {
                return None;
            }
            (inside.right > 0 && inside.bottom > 0).then_some(RECT {
                left: corner.x,
                top: corner.y,
                right: corner.x + inside.right,
                bottom: corner.y + inside.bottom,
            })
        }
    }

    fn game(&mut self) -> Option<HWND> {
        // SAFETY: any value is allowed.
        self.game = self.game.filter(|game| unsafe { IsWindow(*game) } != 0);
        if self.game.is_none() && self.looked.is_none_or(|at| at.elapsed() >= LOOK_EVERY) {
            self.looked = Some(Instant::now());
            self.game = game::find().flatten().and_then(window_of);
        }
        self.game
    }

    /// The window becomes a bare layer: no frame, never in focus, and invisible
    /// to the mouse.
    ///
    /// # Safety
    ///
    /// `own` must be a window of this thread.
    unsafe fn let_clicks_through(&self) {
        let style = WS_EX_TRANSPARENT
            | WS_EX_LAYERED
            | WS_EX_NOACTIVATE
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | WS_EX_NOREDIRECTIONBITMAP;
        // SAFETY: guaranteed by the caller.
        unsafe {
            SetWindowLongPtrW(self.own, GWL_STYLE, WS_POPUP as isize);
            SetWindowLongPtrW(self.own, GWL_EXSTYLE, style as isize);
            SetLayeredWindowAttributes(self.own, 0, 255, LWA_ALPHA);
        }
    }
}

/// What is printed on the game's default keys, with the keyboard of this thread. 0: the
/// calling one.
pub fn keys(thread: u32) -> Keys {
    // SAFETY: a plain system call, which answers 0 when it fails.
    let layout = unsafe { GetKeyboardLayout(thread) };
    let printed = |scan: u32| {
        // SAFETY: as above.
        let code = unsafe {
            let key = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK, layout);
            MapVirtualKeyExW(key, MAPVK_VK_TO_CHAR, layout)
        };
        // The top bit marks accents waiting for a letter.
        char::from_u32(code & 0xffff).filter(|c| !c.is_control())
    };
    let mut keys = Keys::default();
    let places = [SKILL, BURST].into_iter().chain(SLOTS);
    for (key, scan) in keys.all_mut().zip(places) {
        *key = printed(scan).unwrap_or(*key);
    }
    keys
}

/// Whether the mouse's pointer shows, when the game is in front. The game hides it while the
/// player explores or fights, and shows it in dialogues and menus.
pub fn pointer() -> Option<bool> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..CURSORINFO::default()
    };
    // One more than the class: a longer name must not pass for it.
    let mut class = [0; 13];
    // SAFETY: plain system calls. The structure and the text they fill outlive them, and
    // `class` is as long as told.
    let length = unsafe {
        if GetCursorInfo(&mut info) == 0 {
            return None;
        }
        GetClassNameW(
            GetForegroundWindow(),
            class.as_mut_ptr(),
            class.len() as i32,
        )
    };
    let name = class.get(..usize::try_from(length).ok()?)?;
    if String::from_utf16_lossy(name) != "UnityWndClass" {
        return None;
    }
    match info.flags {
        0 => Some(false),
        CURSOR_SHOWING => Some(true),
        // Hidden by Windows itself, for a touch screen.
        _ => None,
    }
}

/// The game is made with Unity, whose windows all have the same class.
fn window_of(process: u32) -> Option<HWND> {
    let mut window: HWND = std::ptr::null_mut();
    loop {
        // SAFETY: plain system calls, `owner` outlives the one that fills it.
        let owner = unsafe {
            window = FindWindowExW(
                std::ptr::null_mut(),
                window,
                w!("UnityWndClass"),
                std::ptr::null(),
            );
            if window.is_null() {
                return None;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            owner
        };
        if owner == process {
            return Some(window);
        }
    }
}
