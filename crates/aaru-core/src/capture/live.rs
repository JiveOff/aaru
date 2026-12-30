//! Live capture loop, shared by `presence` and the application.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use chrono::Local;

use crate::capture::decoder::{self, Decoded, Decoder, Direction};
use crate::capture::game;
use crate::capture::health::Health;
use crate::capture::report;
use crate::capture::session::{Change, Session};
use crate::capture::{self, Captured};

const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Packets that can wait for the decoder; the next ones are dropped. The game takes
/// minutes to send that many: only a flood fills it, and it must not fill the memory.
const MAX_WAITING: usize = 16_384;

pub enum Event {
    /// The capture is running: the game can be started.
    Ready,
    /// The game is open but not connected: it was just opened, or the player went
    /// back to the login screen. The server may still send packets.
    Opened,
    Packet {
        /// Start of the play session, in Unix seconds.
        since: i64,
        decoded: Vec<Decoded>,
    },
    /// The game closed, or its session is over: `Opened` follows if it is still open.
    Closed,
    /// About once a second without packets.
    Tick,
}

/// Blocks until `stop` becomes true. Requires administrator rights.
pub fn run(stop: &AtomicBool, mut on_event: impl FnMut(Event)) -> Result<()> {
    let health = Health::default();
    health.install();
    let mut decoder = Decoder::new(health)?;
    let dropped = AtomicU64::new(0);
    let dropped = &dropped;

    thread::scope(|scope| {
        let (tx, rx) = mpsc::sync_channel(MAX_WAITING);
        let capture = scope.spawn(move || {
            capture::run(stop, |event| {
                if let Err(TrySendError::Full(_)) = tx.try_send(event) {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
            })
        });

        let mut session = Session::default();
        // Since the last look at the game's process; `None`: not ready yet.
        let mut looked: Option<Instant> = None;
        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(Captured::Started) => {
                    on_event(Event::Ready);
                    looked = Some(look(&mut session, &mut on_event));
                }
                Ok(Captured::Packet(kind, bytes)) => {
                    let sent = decoder::direction(&bytes) == Some(Direction::Sent);
                    let mut decoded = decoder.packet(kind, bytes);
                    let unix = Local::now().timestamp();
                    let since = session.packet(Instant::now(), unix, sent, &mut decoded);
                    if let Some(since) = since {
                        on_event(Event::Packet { since, decoded });
                    }
                }
                Err(RecvTimeoutError::Timeout) => on_event(Event::Tick),
                // The capture is over: stop requested, or an error.
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if looked.is_some_and(|at| at.elapsed() >= LOOK_EVERY) {
                report::capture(&decoder, dropped.load(Ordering::Relaxed));
                looked = Some(look(&mut session, &mut on_event));
            }
        }
        capture
            .join()
            .unwrap_or_else(|_| Err(anyhow!("the capture crashed")))
    })
}

/// Reports what changed since the last look at the game, and when this one was.
fn look(session: &mut Session, on_event: &mut impl FnMut(Event)) -> Instant {
    let now = Instant::now();
    let open = game::is_open();
    report::game(open);
    for change in session.check(now, open) {
        on_event(match change {
            Change::Opened => {
                #[cfg(target_os = "linux")]
                crate::wishes::wish_log::wine::remember();
                Event::Opened
            }
            Change::Closed => Event::Closed,
        });
    }
    now
}
