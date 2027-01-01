//! Aaru's main window: it may close while the rest goes on, and come back.
//!
//! Hidden, it does not exist any more, rather than being invisible: Wayland cannot hide a
//! window. `Stats` stays, with the page on display.

use std::time::{Duration, Instant};

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::accounts;
use crate::alerts::{self, Alert};
use crate::tray::{self, Asked};
use crate::view::{Stats, access};
use crate::{instance, overlay};

const USUAL: Size<Pixels> = size(px(1440.), px(900.));
const SMALLEST: Size<Pixels> = size(px(1200.), px(620.));
/// Between two looks at the icon, and at whether Aaru was opened again.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Hidden without an icon for that long, Aaru shows its window. When the computer starts,
/// the desktop takes some time to be ready.
const LOST: Duration = Duration::from_secs(20);
/// Between two looks at what is about to be lost, and between two notifications, seen or not.
const ALERTS_EVERY: Duration = Duration::from_secs(60);
const ALERTS_APART: Duration = Duration::from_secs(3600);

struct Home {
    stats: Entity<Stats>,
    window: Option<AnyWindowHandle>,
    opening: bool,
    bounds: Option<WindowBounds>,
    /// Started without its window: the icon shows whatever the setting.
    started_hidden: bool,
}

impl Global for Home {}

pub fn start(stats: Entity<Stats>, hidden: bool, cx: &mut App) {
    // See `closed`.
    cx.set_quit_mode(QuitMode::Explicit);
    cx.set_global(Home {
        stats,
        window: None,
        opening: false,
        bounds: None,
        started_hidden: hidden,
    });
    cx.on_window_closed(closed).detach();
    if !hidden {
        show(cx);
    }
    cx.spawn(async move |cx| watch(cx).await).detach();
}

fn show(cx: &mut App) {
    let home = cx.global_mut::<Home>();
    if let Some(window) = home.window {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        return;
    }
    if std::mem::replace(&mut home.opening, true) {
        return;
    }
    let stats = home.stats.clone();
    let bounds = home.bounds;
    let options = options(bounds, cx);
    let window = gpui_kit::open_window(options, cx, move |window, cx| {
        window.set_window_title("Aaru");
        stats.update(cx, |stats, cx| {
            stats.enter_window(window, cx);
            cx.observe_window_bounds(window, |_, window, cx| {
                let bounds = window.window_bounds();
                cx.global_mut::<Home>().bounds = Some(bounds);
            })
            .detach();
        });
        stats
    });
    cx.spawn(async move |cx| {
        let opened = window.await;
        cx.update(|cx| {
            let home = cx.global_mut::<Home>();
            home.opening = false;
            match opened {
                Ok((window, _)) => {
                    home.window = Some(window);
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                }
                Err(e) => {
                    eprintln!("cannot open the window: {e:#}");
                    cx.quit();
                }
            }
        });
    })
    .detach();
}

fn options(bounds: Option<WindowBounds>, cx: &App) -> WindowOptions {
    let usual = || WindowBounds::Windowed(Bounds::centered(None, window_size(cx), cx));
    let options = WindowOptions {
        window_bounds: Some(bounds.unwrap_or_else(usual)),
        window_min_size: Some(SMALLEST),
        // Linux: finds the icon, in the `aaru.desktop` that `desktop` writes.
        app_id: Some("aaru".into()),
        // Linux: Aaru draws its own title bar, a second one would go above it.
        window_decorations: Some(WindowDecorations::Client),
        inactive_frame_interval: Some(overlay::SHORTEST_FRAME),
        ..TitleBar::window_options()
    };
    // Checking build: off screen, without taking focus.
    #[cfg(feature = "driver")]
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(-6000.), px(-6000.)),
            USUAL,
        ))),
        focus: false,
        ..options
    };
    options
}

/// Windows makes a window fit in the screen, Wayland does not.
#[cfg(not(target_os = "linux"))]
fn window_size(_: &App) -> Size<Pixels> {
    USUAL
}

/// The screen where the window goes is not known yet: fits in all of them, with some room
/// for the task bar.
#[cfg(target_os = "linux")]
fn window_size(cx: &App) -> Size<Pixels> {
    const AROUND: Size<Pixels> = size(px(40.), px(90.));
    let screens = cx.displays();
    let fitting = screens.iter().fold(USUAL, |fitting, screen| {
        fitting.min(&(screen.bounds().size - AROUND))
    });
    fitting.max(&SMALLEST)
}

/// The overlay's windows close too, and do not count.
fn closed(cx: &mut App, id: WindowId) {
    let home = cx.global_mut::<Home>();
    if home.window.is_none_or(|window| window.window_id() != id) {
        return;
    }
    home.window = None;
    let stats = home.stats.clone();
    // Without an icon to come back from, Aaru would be lost.
    if !stats.read(cx).settings().tray || !tray::present() {
        cx.quit();
        return;
    }
    stats.update(cx, |stats, cx| stats.leave_window(cx));
}

async fn watch(cx: &mut AsyncApp) {
    let mut alone: Option<Instant> = None;
    let mut failed = false;
    let mut told: Option<Alert> = None;
    let mut next_alert = Instant::now() + ALERTS_EVERY;
    loop {
        cx.background_executor().timer(LOOK_EVERY).await;
        let (summary, wanted, window) = cx.update(|cx| {
            let home = cx.global::<Home>();
            let stats = home.stats.read(cx);
            let wanted = stats.settings().tray || home.started_hidden;
            (stats.summary(), wanted, home.window)
        });
        // Between two updates: Windows answers these calls with messages to our windows.
        #[cfg(windows)]
        if let Some(window) = window {
            tray::follow_window(window, summary.fighting, cx);
        }
        if alerts::AVAILABLE {
            follow_alerts(&mut told, &mut next_alert, cx);
        }
        let clicked = tray::follow(wanted.then_some(&summary));
        let asked = clicked.or(instance::asked());
        // Only what is new: the player may have closed the window on that message.
        let just_failed = summary.failed && !std::mem::replace(&mut failed, summary.failed);
        if window.is_some() || tray::present() {
            alone = None;
        }
        let lost = window.is_none() && alone.get_or_insert_with(Instant::now).elapsed() > LOST;
        match asked {
            Some(Asked::Quit) => cx.update(|cx| cx.quit()),
            Some(Asked::Open) => cx.update(show),
            None if (just_failed && window.is_none()) || lost => cx.update(show),
            None => {}
        }
    }
}

/// Tells one thing that is about to be lost, if any. `told`: not noted yet, so that it is tried
/// again if nobody could see it.
fn follow_alerts(told: &mut Option<Alert>, next: &mut Instant, cx: &mut AsyncApp) {
    let (looking, waiting) = cx.update(|cx| {
        let stats = cx.global::<Home>().stats.read(cx);
        (cx.active_window().is_some(), stats.waits_for_game())
    });
    let request = cx.update(|cx| cx.global::<Home>().stats.read(cx).access_alert());
    let asks = |alert: &Option<Alert>| alert.as_ref().is_some_and(|a| a.kind == access::ALERT);
    // Answered, or expired.
    let late = asks(told) && *told != request;
    if alerts::showing() && (looking || !waiting || late) {
        alerts::hide();
    }
    let clicked = alerts::clicked();
    let access_told = asks(told);
    if (alerts::seen() || clicked || looking)
        && !access_told
        && let Some(alert) = told.take()
    {
        accounts::note_alert(&alert);
    }
    // The window shows the request by itself.
    if clicked && access_told {
        cx.update(show);
    } else if clicked {
        cx.update(|cx| {
            let stats = cx.global::<Home>().stats.clone();
            stats.update(cx, |stats, cx| stats.open_reminders(cx));
            show(cx);
        });
    }
    // `told` stays, for each request to be told once.
    if request.is_some() && *told != request && waiting && !looking && !alerts::showing() {
        if let Some(request) = &request {
            alerts::show(request.clone());
        }
        *told = request;
        return;
    }
    if looking || alerts::showing() || Instant::now() < *next {
        return;
    }
    *told = cx.update(|cx| cx.global::<Home>().stats.read(cx).next_alert());
    if let Some(alert) = told {
        alerts::show(alert.clone());
    }
    let wait = told.as_ref().map_or(ALERTS_EVERY, |_| ALERTS_APART);
    *next = Instant::now() + wait;
}
