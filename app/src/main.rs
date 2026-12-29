//! Aaru: combat statistics and Discord presence.
//!
//! `aaru`                          with administrator rights, BEFORE the game;
//! `aaru --replay <capture.jsonl>` shows a recorded capture.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod assets;
#[cfg(target_os = "linux")]
mod desktop;
mod engine;
mod goals;
mod overlay;
mod pictures;
mod presence;
mod restart;
mod settings;
mod text;
mod theme;
mod tools;
mod view;
mod wishes;

use std::sync::Arc;

use aaru_core::achievements::Texts;
use aaru_core::names::Names;
use aaru_core::zones::Zones;
use anyhow::{Result, bail};
use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::engine::Engine;
use crate::settings::Settings;
use crate::view::Stats;

const USUAL: Size<Pixels> = size(px(1440.), px(900.));
const SMALLEST: Size<Pixels> = size(px(1200.), px(620.));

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

/// By default, glibc keeps the memory of large images instead of giving it back to the
/// system, once a few have been freed. Must run before there are other threads.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn give_memory_back() {
    const LARGE: libc::c_int = 256 * 1024;
    // SAFETY: only changes a setting of the allocator.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, LARGE);
    }
}

fn main() -> Result<()> {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    give_memory_back();
    // Rights are given up here, before there are other threads.
    #[cfg(target_os = "linux")]
    aaru_core::capture::prepare();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    restart::prepare();
    #[cfg(target_os = "linux")]
    if let Ok(program) = restart::program() {
        desktop::follow_move(program);
    }
    settings::adopt_old_folder()?;
    let settings = Settings::load();
    aaru_core::report::start(&view::build());
    let engine = Arc::new(match args.as_slice() {
        [] => Engine::live(&settings)?,
        ["--replay", path] => Engine::replay(path, &settings)?,
        _ => bail!("usage: aaru [--replay <capture.jsonl>]"),
    });
    let names = Names::load(settings.language)?;
    let zones = Zones::project(settings.language)?;
    let texts = Texts::load(settings.language)?;

    overlay::application(&settings)
        .with_assets(assets::Files)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply(cx);

            let quitting = engine.clone();
            cx.on_app_quit(move |_| {
                quitting.shutdown();
                restart::start_if_wanted(&quitting);
                async {}
            })
            .detach();
            // The overlay does not go on alone.
            cx.on_window_closed(|cx, _| {
                let windows = cx.windows();
                let mut windows = windows.iter();
                if windows.all(|window| window.downcast::<overlay::Overlay>().is_some()) {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, window_size(cx), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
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
                    size(px(1440.), px(900.)),
                ))),
                focus: false,
                ..options
            };
            let window = gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_window_title("Aaru");
                cx.new(|cx| Stats::new(engine, names, zones, texts, settings, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(e) = window.await {
                    eprintln!("cannot open the window: {e:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    Ok(())
}
