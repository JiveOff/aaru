//! The overlay's window on Linux. It is there only while the game is in front, since a
//! window that Wayland shows cannot be hidden.
//!
//! - Wayland, with layer-shell (KDE Plasma, Hyprland, Sway, COSMIC…): a layer over a whole
//!   screen, on which the game's place is worked out.
//! - X11, and GNOME, which has no layer-shell: an X11 window that covers the game's.

use std::env;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use aaru_core::capture::report;
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use uuid::Uuid;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};

use crate::engine::Engine;
use crate::settings::Settings;
use crate::view::Stats;

use super::x11::{Follower, Place};
use super::{Overlay, Pointer, REFRESH, REFRESH_IDLE, WHOLE};

/// After a failure to open the window.
const TRY_AGAIN: Duration = Duration::from_secs(5);

/// How the overlay goes over the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Way {
    /// This desktop needs all of Aaru to be an X11 application, chosen at launch.
    NotNow,
    Layer,
    X11,
}

static WAY: AtomicU8 = AtomicU8::new(Way::NotNow as u8);

fn way() -> Way {
    match WAY.load(Ordering::Relaxed) {
        way if way == Way::Layer as u8 => Way::Layer,
        way if way == Way::X11 as u8 => Way::X11,
        _ => Way::NotNow,
    }
}

/// Whether the overlay, just turned on, waits for Aaru to be started again.
pub fn needs_restart() -> bool {
    way() == Way::NotNow
}

/// The application, on Wayland or X11. On Wayland without layer-shell, only X11 windows go
/// over the others: Aaru is one if the overlay is wanted.
pub fn application(settings: &Settings) -> Application {
    let set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    let (way, name) = if !set("WAYLAND_DISPLAY") {
        (Way::X11, "X11")
    } else if has_layers() {
        (Way::Layer, "Wayland layer")
    } else if settings.over_game() && set("DISPLAY") {
        (Way::X11, "X11 on Wayland")
    } else {
        (Way::NotNow, "none on this desktop yet")
    };
    WAY.store(way as u8, Ordering::Relaxed);
    report::note("Overlay window", name);
    if way == Way::X11 {
        platform::linux(WindowingModes::X11)
    } else {
        gpui_kit::application()
    }
}

/// Whether the desktop has layer-shell.
fn has_layers() -> bool {
    struct Listed;
    impl Dispatch<WlRegistry, GlobalListContents> for Listed {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    let Ok(connection) = Connection::connect_to_env() else {
        return false;
    };
    registry_queue_init::<Listed>(&connection).is_ok_and(|(globals, _)| {
        let is_layers = |name: &str| name == "zwlr_layer_shell_v1";
        let list = globals.contents().clone_list();
        list.iter().any(|global| is_layers(&global.interface))
    })
}

struct Shown {
    window: WindowHandle<Overlay>,
    /// Name of the screen that a layer covers.
    screen: Option<String>,
    /// Of the X11 window.
    id: Option<u32>,
}

/// Shows the overlay over the game from then on, while the setting is on.
pub fn open(engine: Arc<Engine>, stats: WeakEntity<Stats>, cx: &mut App) {
    let way = way();
    if way == Way::NotNow {
        return;
    }
    cx.spawn(async move |cx| {
        let mut follower = Follower::default();
        let mut pointer = Pointer::default();
        let mut shown: Option<Shown> = None;
        while let Ok(wanted) = stats.read_with(cx, |stats, _| stats.settings().overlay) {
            let place = if wanted { follower.place() } else { None };
            let elsewhere = |shown: &mut Shown| match &place {
                Some(place) => way == Way::Layer && shown.screen != place.screen.name,
                None => true,
            };
            if let Some(gone) = shown.take_if(elsewhere) {
                let _ = gone
                    .window
                    .update(cx, |_, window, _| window.remove_window());
            }
            let Some(place) = place else {
                cx.background_executor().timer(REFRESH_IDLE).await;
                continue;
            };
            if shown.is_none() {
                match show(way, &place, &engine, &stats, cx).await {
                    Ok(new) => shown = Some(new),
                    Err(e) => {
                        eprintln!("cannot open the overlay: {e:#}");
                        report::note("Overlay error", format!("{e:#}"));
                        cx.background_executor().timer(TRY_AGAIN).await;
                        continue;
                    }
                }
            }
            let Some(open) = &shown else { continue };
            let area = match way {
                Way::Layer => place.on_screen(),
                _ => WHOLE,
            };
            if let Some(id) = open.id {
                follower.cover(id, &place);
            }
            let keys = follower.keys();
            let pointer = pointer.stays(follower.pointer(), Instant::now());
            let refreshed = open.window.update(cx, |overlay, _, cx| {
                overlay.set_area(area, cx);
                overlay.refresh(true, keys, pointer, cx)
            });
            // Closed by the desktop, for instance with its screen.
            let Ok((_, moving)) = refreshed else {
                shown = None;
                cx.background_executor().timer(REFRESH_IDLE).await;
                continue;
            };
            let wait = if moving { REFRESH } else { REFRESH_IDLE };
            cx.background_executor().timer(wait).await;
        }
    })
    .detach();
}

async fn show(
    way: Way,
    place: &Place,
    engine: &Arc<Engine>,
    stats: &WeakEntity<Stats>,
    cx: &mut AsyncApp,
) -> Result<Shown> {
    let name = place.screen.name.clone();
    let options = cx.update(|cx| match way {
        Way::Layer => layer(name.as_deref(), cx),
        _ => popup(),
    });
    let (engine, stats) = (engine.clone(), stats.clone());
    let opening = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            // Every click goes through. No effect on X11, see `Follower::cover`.
            window.set_input_region(Some(&[]));
            cx.new(|_| Overlay::new(engine, stats))
        })
    });
    let window = opening.await?;
    let id = window.update(cx, |_, window, _| {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
            RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
            _ => None,
        }
    })?;
    let [_, _, width, height] = place.window;
    report::note("Overlay shown over", format!("{width} x {height}"));
    Ok(Shown {
        window,
        screen: name,
        id,
    })
}

fn common() -> WindowOptions {
    WindowOptions {
        titlebar: None,
        focus: false,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: Some(super::SHORTEST_FRAME),
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

/// Over a whole screen, panels included.
fn layer(screen: Option<&str>, cx: &App) -> WindowOptions {
    // How GPUI identifies screens. Without an answer, the desktop chooses.
    let id = screen.map(|name| Uuid::new_v5(&Uuid::NAMESPACE_DNS, name.as_bytes()));
    let displays = cx.displays();
    let mut displays = displays.iter();
    let display = displays.find(|d| id.is_some() && d.uuid().ok() == id);
    WindowOptions {
        // Zero: as large as the screen, from the edges it is attached to.
        window_bounds: Some(WindowBounds::Windowed(Bounds::default())),
        display_id: display.map(|d| d.id()),
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "aaru-overlay".into(),
            layer: Layer::Overlay,
            anchor: Anchor::all(),
            exclusive_zone: Some(px(-1.)),
            keyboard_interactivity: KeyboardInteractivity::None,
            ..LayerShellOptions::default()
        }),
        ..common()
    }
}

/// Out of sight, until `Follower::cover` puts it over the game.
fn popup() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(-100.), px(-100.)),
            size(px(10.), px(10.)),
        ))),
        kind: WindowKind::PopUp,
        ..common()
    }
}
