//! The thread that listens to the game.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aaru_core::capture::client::Newer;
use aaru_core::capture::decoder::{Decoded, Direction};
use aaru_core::capture::follow::Follower;
use aaru_core::capture::session::Event;
use aaru_core::capture::{client, report};
use aaru_core::local::discord::{self, Update};
use aaru_core::map::zones;
use aaru_core::protocol;
use anyhow::Result;
use chrono::{DateTime, Local};

use super::lock;
use super::model::{Model, Status};
use crate::presence::Card;
use crate::settings::Settings;
use crate::text::Text;
use crate::{accounts, ledger, settings, stages, teyvat, tools};

/// The game sends changes in bursts, and each save rewrites a whole file.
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

pub(super) enum Source {
    Game,
    Recording(Follower),
}

impl Source {
    fn run(
        self,
        stop: &AtomicBool,
        mut on_event: impl FnMut(DateTime<Local>, Event),
    ) -> Result<()> {
        match self {
            #[cfg(any(windows, target_os = "linux"))]
            Self::Game => {
                aaru_core::capture::live::run(stop, |event| on_event(Local::now(), event))
            }
            #[cfg(not(any(windows, target_os = "linux")))]
            Self::Game => anyhow::bail!("capturing only works on Windows and Linux"),
            Self::Recording(follower) => follower.run(stop, on_event),
        }
    }
}

/// Reads what was recorded before Aaru started, without the window nor Discord seeing it pass.
pub(super) fn catch_up(model: &mut Model, follower: &mut Follower) -> Result<()> {
    follower.catch_up(|at, event| {
        let look = matches!(event, Event::Tick);
        hear(None, model, at, event);
        if look {
            model.archive(at.timestamp_millis(), false);
        }
    })?;
    model.locate();
    Ok(())
}

pub(super) fn run(model: &Arc<Mutex<Model>>, stop: &AtomicBool, source: Source) -> Result<()> {
    let (updates, discord_thread) = {
        let model = model.clone();
        discord::spawn(move |link| {
            let mut model = lock(&model);
            report::note("Discord", format!("{link:?}"));
            model.link = link;
            model.touch();
        })
    };
    let mut sent = Update::Off;
    let mut saved = Instant::now();
    let asking = matches!(source, Source::Game).then_some(model);
    let result = source.run(stop, |at, event| {
        let closed = matches!(event, Event::Closed);
        let mut model = lock(model);
        hear(asking, &mut model, at, event);
        model.archive(at.timestamp_millis(), false);

        let wanted = match model.since {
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

/// `asking`: the same model, for what is asked in the background. `None` for a recording: it
/// asks nothing, and would ask again each time it is read.
fn hear(asking: Option<&Arc<Mutex<Model>>>, model: &mut Model, at: DateTime<Local>, event: Event) {
    match event {
        Event::Ready => model.set_status(Status::Waiting),
        Event::Opened => model.set_status(Status::Opened),
        Event::Packet { since, decoded } => {
            model.since = Some(since);
            for decoded in decoded {
                model.tools.packet(&decoded);
                read(asking, model, at.timestamp_millis(), decoded);
            }
            if let Some(shared) = asking {
                stages::look(shared, model);
            }
            if model.locate() {
                model.touch();
            }
            for what in model.tracker.take_unknown() {
                if asking.is_some()
                    && let Some(path) = settings::file("unknown.log")
                {
                    let _ = zones::log_unknown(&path, &what);
                }
            }
        }
        Event::Closed => {
            model.leave_game();
            model.set_status(Status::Waiting);
        }
        Event::Tick => {}
    }
}

fn read(asking: Option<&Arc<Mutex<Model>>>, model: &mut Model, at: i64, decoded: Decoded) {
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
            if let Some(shared) = asking {
                ledger::watch(shared, model, dir, id, &message);
            }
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
