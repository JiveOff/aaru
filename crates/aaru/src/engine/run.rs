//! The thread that listens to the game.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
#[cfg(any(windows, target_os = "linux"))]
use std::time::Duration;
#[cfg(any(windows, target_os = "linux"))]
use std::time::Instant;

use aaru_core::capture::client::Newer;
#[cfg(any(windows, target_os = "linux"))]
use aaru_core::capture::decoder::{Decoded, Direction};
use aaru_core::capture::{client, report};
use aaru_core::protocol;
use anyhow::Result;

use super::lock;
use super::model::{Model, Status};
use crate::settings::Settings;
use crate::{accounts, ledger, settings, stages, teyvat, tools};

/// The game sends changes in bursts, and each save rewrites a whole file.
#[cfg(any(windows, target_os = "linux"))]
const SAVE_EVERY: Duration = Duration::from_secs(5);

pub(super) fn load_protocol() -> Result<()> {
    settings::file("protocol.toml").map_or(Ok(()), |path| protocol::load(&path))
}

pub(super) fn serve(model: &Arc<Mutex<Model>>, stop: &Arc<AtomicBool>, settings: &Settings) {
    tools::open(model);
    tools::apply(model, &settings.tools);
    tools::spawn(model.clone(), stop.clone());
    teyvat::hide(model, &settings.hidden_rarities);
    teyvat::apply(model, &settings.teyvat);
    teyvat::spawn(model.clone(), stop.clone());
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(super) fn run(_: &Arc<Mutex<Model>>, _: &AtomicBool) -> Result<()> {
    anyhow::bail!("capturing only works on Windows and Linux")
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) fn run(model: &Arc<Mutex<Model>>, stop: &AtomicBool) -> Result<()> {
    use aaru_core::capture::live::{self, Event};
    use aaru_core::local::discord::{self, Update};
    use aaru_core::map::zones;
    use chrono::Local;

    use crate::presence::Card;
    use crate::text::Text;

    let (updates, discord_thread) = {
        let model = model.clone();
        discord::spawn(move |link| {
            let mut model = lock(&model);
            report::note("Discord", format!("{link:?}"));
            model.link = link;
            model.touch();
        })
    };
    let mut session = None;
    let mut sent = Update::Off;
    let mut saved = Instant::now();
    let shared = model;
    let result = live::run(stop, |event| {
        let closed = matches!(event, Event::Closed);
        let mut model = lock(model);
        match event {
            Event::Ready => model.set_status(Status::Waiting),
            Event::Opened => model.set_status(Status::Opened),
            Event::Packet { since, decoded } => {
                session = Some(since);
                model.since = session;
                let at = Local::now().timestamp_millis();
                for decoded in decoded {
                    model.tools.packet(&decoded);
                    read(shared, &mut model, at, decoded);
                }
                stages::look(shared, &mut model);
                if model.locate() {
                    model.touch();
                }
                for what in model.tracker.take_unknown() {
                    if let Some(path) = settings::file("unknown.log") {
                        let _ = zones::log_unknown(&path, &what);
                    }
                }
            }
            Event::Closed => {
                session = None;
                model.leave_game();
                model.set_status(Status::Waiting);
            }
            Event::Tick => {}
        }
        model.archive(Local::now().timestamp_millis(), false);

        let wanted = match session {
            _ if !model.discord => Update::Off,
            Some(since) if model.place.is_some() => {
                let card = Card::new(&model, Text::of(model.lang));
                Update::Show(card.status(model.presence.time.then_some(since)))
            }
            _ => Update::Idle,
        };
        if wanted != sent {
            let _ = updates.send(wanted.clone());
            sent = wanted;
        }

        if closed || saved.elapsed() >= SAVE_EVERY {
            saved = Instant::now();
            let files = model.take_unsaved();
            drop(model);
            accounts::write(files);
        }
    });
    let files = {
        let mut model = lock(model);
        model.archive(0, true);
        model.trail.cut();
        model.sessions.cut();
        model.take_unsaved()
    };
    accounts::write(files);
    drop(updates);
    let _ = discord_thread.join();
    result
}

/// `shared`: the same model, for what goes on in the background.
#[cfg(any(windows, target_os = "linux"))]
fn read(shared: &Arc<Mutex<Model>>, model: &mut Model, at: i64, decoded: Decoded) {
    match decoded {
        Decoded::Command {
            dir, id, message, ..
        } => {
            // On the login screen, the server still sends.
            if dir == Direction::Sent || model.status != Status::Opened {
                model.set_playing();
            }
            if dir == Direction::Sent {
                model.read_version(&message);
                model.play(at / 1000);
            }
            if !model.incomplete {
                model.tracker.command(dir, id, &message);
            }
            model.combat.endgame = model.tracker.endgame();
            model.combat.stage = model.tracker.stage();
            model.command(at, dir, id, &message);
            ledger::watch(shared, model, dir, id, &message);
        }
        Decoded::KeyError(e) => {
            if client::is_unknown(&e) {
                model.set_newer(Some(Newer::Unreadable));
            }
            model.set_status(Status::KeyLost);
        }
        Decoded::LoginMissed => model.set_status(Status::LoginMissed),
        Decoded::Incomplete(incomplete) => model.set_incomplete(incomplete),
        Decoded::Connection("handshake_requested") => {
            model.version_read = false;
            if model.status != Status::Playing {
                model.set_status(Status::Connecting);
            }
        }
        Decoded::Connection(_) => {}
    }
}
