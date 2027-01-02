//! Aaru: combat statistics and Discord presence.
//!
//! `aaru`                          with administrator rights, BEFORE the game;
//! `aaru --hidden`                 the same, only in the notification area;
//! `aaru --replay <capture.jsonl>` shows a recorded capture;
//! `aaru --install`                offers to install this Aaru;
//! `aaru --uninstall`              offers to remove it, once installed.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// For `folders::links`, and goes with it.
#![cfg_attr(windows, feature(junction_point))]

mod accounts;
mod alerts;
mod arrival;
mod assets;
#[cfg(target_os = "linux")]
mod desktop;
mod engine;
mod folders;
mod glide;
mod goals;
mod home;
mod instance;
mod ledger;
mod listing;
mod overlay;
mod packager;
mod pictures;
mod presence;
mod restart;
mod settings;
mod setup;
mod stages;
mod startup;
mod text;
mod teyvat;
mod theme;
mod tools;
mod tray;
mod view;
mod wishes;

use std::sync::Arc;

use aaru_core::account::achievements::Texts;
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use anyhow::{Result, bail};
use gpui_kit::*;

use crate::engine::Engine;
use crate::settings::Settings;
use crate::setup::INSTALL;
use crate::startup::HIDDEN;
use crate::view::Stats;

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
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    let asked_hidden = args.contains(&HIDDEN);
    args.retain(|arg| *arg != HIDDEN);
    restart::prepare();
    folders::choose()?;
    if let Some(task) = setup::task(&args).filter(|_| !asked_hidden) {
        view::setup::run(task, &Settings::load());
        return Ok(());
    }
    // Already installed, or not to be.
    args.retain(|arg| *arg != INSTALL);
    // Before anything is written. A recording changes nothing: several can be open.
    if args.is_empty()
        && !(instance::claim()
            && folders::take_over(instance::is_claimed(), setup::another_stays_open)?)
    {
        return Ok(());
    }
    // Before any image is looked for.
    setup::follow_images();
    if let Ok(program) = restart::program() {
        #[cfg(target_os = "linux")]
        desktop::follow_move(program);
        std::thread::spawn(|| {
            setup::follow_update();
            startup::follow_move(program);
        });
    }
    // The first questions need the window.
    let hidden = asked_hidden && !accounts::first_launch();
    let mut settings = Settings::load();
    if args.is_empty()
        && let Err(e) = settings.make_tools_key()
    {
        eprintln!("the key of the tools was not kept: {e:#}");
    }
    aaru_core::capture::report::start(&view::build());
    let engine = Arc::new(match args.as_slice() {
        [] => Engine::live(&settings)?,
        ["--replay", path] => Engine::replay(path, &settings)?,
        _ => bail!("usage: aaru [--hidden] [--replay <capture.jsonl>]"),
    });
    let names = Names::load(settings.language)?;
    let zones = Zones::project(settings.language)?;
    let texts = Texts::load(settings.language)?;
    let quests = aaru_core::account::quests::Texts::load(settings.language)?;

    overlay::application(&settings)
        .with_assets(assets::Files)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply(cx);

            let quitting = engine.clone();
            cx.on_app_quit(move |_| {
                instance::release();
                tray::remove();
                alerts::hide();
                quitting.shutdown();
                restart::start_if_wanted(&quitting);
                async {}
            })
            .detach();
            let stats = cx.new(|cx| Stats::new(engine, names, zones, texts, quests, settings, cx));
            home::start(stats, hidden, cx);
        });
    Ok(())
}
