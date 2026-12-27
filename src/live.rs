//! Live capture loop, shared by `presence` and the application.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use chrono::Local;

use crate::capture::{self, Captured};
use crate::decoder::{Decoded, Decoder};
use crate::health::Health;

/// The game sends packets constantly, even when idle. A single
/// "disconnected" is not enough: leaving the teapot sends one.
const GAME_CLOSED_AFTER: Duration = Duration::from_secs(30);

pub enum Event {
    /// The capture is running: the game can be started.
    Ready,
    Packet {
        /// Start of the play session, in Unix seconds.
        since: i64,
        decoded: Vec<Decoded>,
    },
    Closed,
    /// About once a second without packets.
    Tick,
}

/// Blocks until `stop` becomes true. Requires administrator rights.
pub fn run(stop: &AtomicBool, mut on_event: impl FnMut(Event)) -> Result<()> {
    let health = Health::default();
    health.install();
    let mut decoder = Decoder::new(health)?;

    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let capture = scope.spawn(move || {
            capture::run(stop, |event| {
                let _ = tx.send(event);
            })
        });

        // Last packet and session start, while the game is running.
        let mut session: Option<(Instant, i64)> = None;
        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(Captured::Started) => on_event(Event::Ready),
                Ok(Captured::Packet(kind, bytes)) => {
                    let since = session.map_or_else(|| Local::now().timestamp(), |s| s.1);
                    session = Some((Instant::now(), since));
                    let decoded = decoder.packet(kind, bytes);
                    on_event(Event::Packet { since, decoded });
                }
                Err(RecvTimeoutError::Timeout) => on_event(Event::Tick),
                // The capture is over: stop requested, or an error.
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if session.is_some_and(|(seen, _)| seen.elapsed() >= GAME_CLOSED_AFTER) {
                session = None;
                on_event(Event::Closed);
            }
        }
        capture
            .join()
            .unwrap_or_else(|_| Err(anyhow!("the capture crashed")))
    })
}
