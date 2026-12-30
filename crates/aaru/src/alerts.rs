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

/// Leaves nothing in the system: turned off, or Aaru is uninstalled.
pub fn forget() {
    hide();
    #[cfg(windows)]
    system::undeclare();
}

/// By WinRT: the icon of the notification area can notify too, but Windows never keeps those
/// among the notifications. The name and the icon come from the registry: nothing has to be
/// installed.
#[cfg(windows)]
mod system {
    use std::fs;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;

    use anyhow::{Result, bail};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{
        ToastDismissalReason, ToastDismissedEventArgs, ToastFailedEventArgs, ToastNotification,
        ToastNotificationManager,
    };
    use windows::core::{HSTRING, IInspectable, h};
    use windows_registry::CURRENT_USER;

    use super::{Alert, CLICKED, SEEN};
    use crate::settings;

    const ID: &HSTRING = h!("JiveOff.Aaru");
    const KEY: &str = r"Software\Classes\AppUserModelId\JiveOff.Aaru";
    /// The registry wants a file.
    const ICON: &str = "notification.png";
    const LOOK: Duration = Duration::from_secs(60);
    const HIDE: Duration = Duration::from_secs(1);
    const SHAPE: &HSTRING = h!(
        r#"<toast><visual><binding template="ToastGeneric"><text/><text/></binding></visual><audio silent="true"/></toast>"#
    );

    enum Event {
        Clicked,
        /// By the player. One that only left the screen stays among the notifications.
        Dismissed,
        Failed(String),
        Hide(Sender<()>),
    }

    static CURRENT: Mutex<Option<Sender<Event>>> = Mutex::new(None);

    fn set_current(events: Option<Sender<Event>>) {
        *CURRENT.lock().unwrap_or_else(PoisonError::into_inner) = events;
    }

    /// Takes it back. Once this returns, it is gone: Aaru may close.
    pub fn hide() {
        let current = CURRENT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let (done, gone) = mpsc::channel();
        if current.is_some_and(|events| events.send(Event::Hide(done)).is_ok()) {
            let _ = gone.recv_timeout(HIDE);
        }
    }

    /// Blocks until it is gone.
    pub fn show(alert: &Alert) {
        if let Err(e) = follow(alert) {
            eprintln!("cannot notify: {e:#}");
        }
        set_current(None);
    }

    fn follow(alert: &Alert) -> Result<()> {
        declare()?;
        let toast = toast(alert)?;
        let (events, received) = mpsc::channel();
        listen(&toast, &events)?;
        set_current(Some(events));
        ToastNotificationManager::CreateToastNotifierWithId(ID)?.Show(&toast)?;
        loop {
            match received.recv_timeout(LOOK) {
                Ok(Event::Clicked) => {
                    CLICKED.store(true, Ordering::Relaxed);
                    return clear();
                }
                Ok(Event::Dismissed) => SEEN.store(true, Ordering::Relaxed),
                Ok(Event::Failed(why)) => bail!("refused by Windows: {why}"),
                Ok(Event::Hide(done)) => {
                    let cleared = clear();
                    let _ = done.send(());
                    return cleared;
                }
                Err(RecvTimeoutError::Timeout) if kept()? => SEEN.store(true, Ordering::Relaxed),
                Err(_) => return Ok(()),
            }
        }
    }

    /// What Windows shows as the sender.
    fn declare() -> Result<()> {
        let key = CURRENT_USER.create(KEY)?;
        key.set_string("DisplayName", "Aaru")?;
        if let Some(icon) = settings::file(ICON)
            && fs::write(&icon, include_bytes!("../assets/logo/tray.png")).is_ok()
        {
            key.set_hstring("IconUri", &HSTRING::from(icon.as_path()))?;
        }
        Ok(())
    }

    pub fn undeclare() {
        let _ = CURRENT_USER.remove_tree(KEY);
        if let Some(icon) = settings::file(ICON) {
            let _ = fs::remove_file(icon);
        }
    }

    fn toast(alert: &Alert) -> Result<ToastNotification> {
        let shape = XmlDocument::new()?;
        shape.LoadXml(SHAPE)?;
        let lines = shape.GetElementsByTagName(h!("text"))?;
        for (at, text) in [&alert.title, &alert.detail].into_iter().enumerate() {
            let text = shape.CreateTextNode(&HSTRING::from(text))?;
            lines.Item(at as u32)?.AppendChild(&text)?;
        }
        Ok(ToastNotification::CreateToastNotification(&shape)?)
    }

    fn listen(toast: &ToastNotification, events: &Sender<Event>) -> Result<()> {
        let to = events.clone();
        toast.Activated(&TypedEventHandler::<_, IInspectable>::new(move |_, _| {
            let _ = to.send(Event::Clicked);
            Ok(())
        }))?;
        let to = events.clone();
        toast.Dismissed(&TypedEventHandler::<_, ToastDismissedEventArgs>::new(
            move |_, why| {
                if let Some(why) = why.as_ref()
                    && why.Reason()? == ToastDismissalReason::UserCanceled
                {
                    let _ = to.send(Event::Dismissed);
                }
                Ok(())
            },
        ))?;
        let to = events.clone();
        toast.Failed(&TypedEventHandler::<_, ToastFailedEventArgs>::new(
            move |_, why| {
                let why = why.as_ref().and_then(|why| why.ErrorCode().ok());
                let _ = to.send(Event::Failed(format!("{why:?}")));
                Ok(())
            },
        ))?;
        Ok(())
    }

    /// Whether Windows still has it, on screen or among the notifications.
    fn kept() -> Result<bool> {
        let kept = ToastNotificationManager::History()?.GetHistoryWithId(ID)?;
        Ok(kept.Size()? > 0)
    }

    fn clear() -> Result<()> {
        Ok(ToastNotificationManager::History()?.ClearWithId(ID)?)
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
}
