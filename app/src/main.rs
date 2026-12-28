//! Aaru: combat statistics and Discord presence.
//!
//! `aaru`                          with administrator rights, BEFORE the game;
//! `aaru --replay <capture.jsonl>` shows a recorded capture.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod assets;
mod engine;
mod goals;
mod overlay;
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

fn main() -> Result<()> {
    // Rights are given up here, before there are other threads.
    #[cfg(target_os = "linux")]
    aaru_core::capture::prepare();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    restart::prepare();
    settings::adopt_old_folder()?;
    let settings = Settings::load();
    #[cfg(target_os = "linux")]
    if let Some(path) = settings::file("report.txt") {
        aaru_core::report::start(path, &view::build());
    }
    let engine = Arc::new(match args.as_slice() {
        [] => Engine::live(&settings)?,
        ["--replay", path] => Engine::replay(path, &settings)?,
        _ => bail!("usage: aaru [--replay <capture.jsonl>]"),
    });
    let names = Names::load(settings.language)?;
    let zones = Zones::project(settings.language)?;
    let texts = Texts::load(settings.language)?;

    gpui_kit::application()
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
            // The overlay never closes by itself: this is the main window.
            cx.on_window_closed(|cx, _| cx.quit()).detach();

            let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1200.), px(620.))),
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
