//! Aaru: combat statistics and Discord presence.
//!
//! `aaru`                          with administrator rights, BEFORE the game;
//! `aaru --hidden`                 the same, only in the notification area;
//! `aaru --replay <capture.jsonl>` shows a recorded capture.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod assets;
#[cfg(target_os = "linux")]
mod desktop;
mod engine;
mod goals;
mod home;
mod instance;
mod overlay;
mod presence;
mod restart;
mod settings;
mod startup;
mod text;
mod theme;
mod tools;
mod tray;
mod view;
mod wishes;

use std::sync::Arc;

use aaru_core::achievements::Texts;
use aaru_core::names::Names;
use aaru_core::zones::Zones;
use anyhow::{Result, bail};
use gpui_kit::*;

use crate::engine::Engine;
use crate::settings::Settings;
use crate::startup::HIDDEN;
use crate::view::Stats;

fn main() -> Result<()> {
    // Rights are given up here, before there are other threads.
    #[cfg(target_os = "linux")]
    aaru_core::capture::prepare();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    let asked_hidden = args.contains(&HIDDEN);
    args.retain(|arg| *arg != HIDDEN);
    restart::prepare();
    settings::adopt_old_folder()?;
    // Before anything is written. A recording changes nothing: several can be open.
    if args.is_empty() && !instance::claim() {
        return Ok(());
    }
    if let Ok(program) = restart::program() {
        #[cfg(target_os = "linux")]
        desktop::follow_move(program);
        std::thread::spawn(|| startup::follow_move(program));
    }
    // The first questions need the window.
    let hidden = asked_hidden && !accounts::first_launch();
    let settings = Settings::load();
    aaru_core::report::start(&view::build());
    let engine = Arc::new(match args.as_slice() {
        [] => Engine::live(&settings)?,
        ["--replay", path] => Engine::replay(path, &settings)?,
        _ => bail!("usage: aaru [--hidden] [--replay <capture.jsonl>]"),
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
                instance::release();
                tray::remove();
                quitting.shutdown();
                restart::start_if_wanted(&quitting);
                async {}
            })
            .detach();
            let stats = cx.new(|cx| Stats::new(engine, names, zones, texts, settings, cx));
            home::start(stats, hidden, cx);
        });
    Ok(())
}
