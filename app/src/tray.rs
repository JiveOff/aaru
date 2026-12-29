//! Aaru's icon in the notification area, whose crystal turns red during a fight. On Windows,
//! the taskbar's too.

/// What the icon tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub fighting: bool,
    /// The capture stopped: the window has to say it.
    pub failed: bool,
    /// Under the mouse.
    pub tip: &'static str,
    pub open: &'static str,
    pub quit: &'static str,
}

/// What the player clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Open,
    Quit,
}

pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux"));

#[cfg(windows)]
pub use system::follow_window;
pub use system::{follow, present, remove};

#[cfg(any(windows, target_os = "linux"))]
mod system {
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    use anyhow::Result;
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use super::{Asked, Summary};

    const OPEN: &str = "open";
    const QUIT: &str = "quit";
    /// After a failure, and to check that the icon is still there.
    const LOOK_EVERY: Duration = Duration::from_secs(5);

    struct Tray {
        icon: TrayIcon,
        open: MenuItem,
        quit: MenuItem,
        shown: Summary,
    }

    #[derive(Default)]
    struct State {
        tray: Option<Tray>,
        looked: Option<Instant>,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::default();
    }

    /// Shows the icon as it should be, or removes it, and tells what was clicked.
    pub fn follow(wanted: Option<&Summary>) -> Option<Asked> {
        STATE.with_borrow_mut(|state| {
            let Some(summary) = wanted else {
                state.tray = None;
                return;
            };
            let due = state.looked.is_none_or(|at| at.elapsed() >= LOOK_EVERY);
            if let Some(tray) = &mut state.tray
                && (due || tray.shown != *summary)
            {
                state.looked = Some(Instant::now());
                // Windows forgets an icon added while the computer was starting.
                if let Err(e) = tray.update(summary) {
                    eprintln!("the icon is gone: {e:#}");
                    state.tray = None;
                }
            } else if state.tray.is_none() && due {
                state.looked = Some(Instant::now());
                match Tray::new(summary) {
                    Ok(tray) => state.tray = Some(tray),
                    Err(e) => eprintln!("cannot show an icon in the notification area: {e:#}"),
                }
            }
        });
        clicked()
    }

    /// Before Aaru closes: Windows would keep the icon until the mouse goes over it.
    pub fn remove() {
        STATE.with_borrow_mut(|state| state.tray = None);
    }

    fn clicked() -> Option<Asked> {
        let mut asked = None;
        for event in TrayIconEvent::receiver().try_iter() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                asked = Some(Asked::Open);
            }
        }
        for MenuEvent { id } in MenuEvent::receiver().try_iter() {
            asked = Some(if id == MenuId::new(QUIT) {
                Asked::Quit
            } else {
                Asked::Open
            });
        }
        asked
    }

    /// Linux desktops write the title above it.
    fn tooltip(summary: &Summary) -> String {
        if cfg!(windows) {
            format!("Aaru · {}", summary.tip)
        } else {
            summary.tip.to_owned()
        }
    }

    impl Tray {
        fn new(summary: &Summary) -> Result<Self> {
            let open = MenuItem::with_id(OPEN, summary.open, true, None);
            let quit = MenuItem::with_id(QUIT, summary.quit, true, None);
            let menu = Menu::with_items(&[&open, &quit])?;
            let icon = TrayIconBuilder::new()
                .with_id("aaru")
                .with_title("Aaru")
                .with_tooltip(tooltip(summary))
                .with_icon(icon(summary.fighting)?)
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()?;
            Ok(Self {
                icon,
                open,
                quit,
                shown: summary.clone(),
            })
        }

        fn update(&mut self, summary: &Summary) -> Result<()> {
            // Even unchanged: it fails when the icon is gone.
            #[cfg(windows)]
            self.icon.set_tooltip(Some(tooltip(summary)))?;
            #[cfg(not(windows))]
            if summary.tip != self.shown.tip {
                self.icon.set_tooltip(Some(tooltip(summary)))?;
            }
            if summary.fighting != self.shown.fighting {
                self.icon.set_icon(Some(icon(summary.fighting)?))?;
            }
            if summary.open != self.shown.open {
                self.open.set_text(summary.open);
                self.quit.set_text(summary.quit);
            }
            self.shown = summary.clone();
            Ok(())
        }
    }

    #[cfg(target_os = "linux")]
    use linux::icon;
    #[cfg(target_os = "linux")]
    pub use linux::present;
    #[cfg(windows)]
    pub use windows::follow_window;
    #[cfg(windows)]
    use windows::icon;

    /// Windows always has one, once the icon is accepted.
    #[cfg(windows)]
    pub fn present() -> bool {
        true
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use std::sync::LazyLock;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;
        use std::time::Duration;

        use anyhow::Result;
        use tray_icon::Icon;
        use zbus::blocking::Connection;
        use zbus::blocking::fdo::DBusProxy;

        const LOOK_EVERY: Duration = Duration::from_secs(3);
        /// Where desktops with a notification area answer. Bare GNOME does not.
        const WATCHER: &str = "org.kde.StatusNotifierWatcher";

        static PRESENT: AtomicBool = AtomicBool::new(false);
        static LOOKING: LazyLock<()> = LazyLock::new(|| {
            PRESENT.store(look().unwrap_or(false), Ordering::Relaxed);
            thread::spawn(|| {
                loop {
                    thread::sleep(LOOK_EVERY);
                    PRESENT.store(look().unwrap_or(false), Ordering::Relaxed);
                }
            });
        });

        /// Whether this desktop has a notification area. It may come after Aaru, or leave.
        pub fn present() -> bool {
            LazyLock::force(&LOOKING);
            PRESENT.load(Ordering::Relaxed)
        }

        fn look() -> Result<bool> {
            let connection = Connection::session()?;
            Ok(DBusProxy::new(&connection)?.name_has_owner(WATCHER.try_into()?)?)
        }

        pub fn icon(fighting: bool) -> Result<Icon> {
            let png: &[u8] = if fighting {
                include_bytes!("../assets/logo/tray-fight.png")
            } else {
                include_bytes!("../assets/logo/tray.png")
            };
            let image = image::load_from_memory(png)?.into_rgba8();
            let (width, height) = image.dimensions();
            Ok(Icon::from_rgba(image.into_raw(), width, height)?)
        }
    }

    #[cfg(windows)]
    mod windows {
        use std::cell::Cell;
        use std::ptr;

        use anyhow::Result;
        use gpui_kit::{AnyWindowHandle, AsyncApp, WindowId};
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use tray_icon::Icon;
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DestroyIcon, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW,
            SM_CXICON, SM_CXSMICON, SYSTEM_METRICS_INDEX, SendMessageW, WM_SETICON,
        };

        /// Their numbers in `aaru.rc`.
        const fn resource(fighting: bool) -> u16 {
            if fighting { 2 } else { 1 }
        }

        pub fn icon(fighting: bool) -> Result<Icon> {
            Ok(Icon::from_resource(resource(fighting), None)?)
        }

        thread_local! {
            /// What the taskbar shows, for which window. A new one has the usual icon.
            static SHOWN: Cell<Option<(WindowId, bool)>> = const { Cell::new(None) };
        }

        /// Gives the window, so its button in the taskbar, the icon of the moment. Never
        /// call this inside an update: Windows sends the window a message.
        pub fn follow_window(window: AnyWindowHandle, fighting: bool, cx: &mut AsyncApp) {
            let wanted = Some((window.window_id(), fighting));
            let same = SHOWN.get().is_some_and(|(id, _)| id == window.window_id());
            if SHOWN.get() == wanted || (!same && !fighting) {
                return;
            }
            let handle = window.update(cx, |_, window, _| {
                match HasWindowHandle::window_handle(window).ok()?.as_raw() {
                    RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
                    _ => None,
                }
            });
            let Ok(Some(handle)) = handle else { return };
            SHOWN.set(wanted);
            for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
                set(handle, kind, metric, resource(fighting));
            }
        }

        fn set(window: HWND, kind: u32, metric: SYSTEM_METRICS_INDEX, resource: u16) {
            // SAFETY: plain system calls on our own window, which fail without harm if it is
            // gone. The icon replaced is one of ours, or none: the usual one comes from the
            // window's class, and is not given back here.
            unsafe {
                let size = GetSystemMetricsForDpi(metric, GetDpiForWindow(window));
                let icon: HICON = LoadImageW(
                    GetModuleHandleW(ptr::null()),
                    ptr::without_provenance(usize::from(resource)),
                    IMAGE_ICON,
                    size,
                    size,
                    LR_DEFAULTCOLOR,
                );
                if icon.is_null() {
                    return;
                }
                let before = SendMessageW(window, WM_SETICON, kind as usize, icon as isize);
                if before != 0 {
                    DestroyIcon(before as HICON);
                }
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use super::{Asked, Summary};

    pub fn follow(_: Option<&Summary>) -> Option<Asked> {
        None
    }

    pub fn present() -> bool {
        false
    }

    pub fn remove() {}
}
