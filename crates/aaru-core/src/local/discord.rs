//! Sends the activity to the local Discord client, in its own thread so that a
//! closed or slow Discord never blocks the capture.

mod pipe;
#[cfg(all(test, unix))]
#[expect(
    clippy::unwrap_used,
    reason = "clippy does not see that these are tests"
)]
mod tests;

use std::sync::mpsc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use std::{io, thread};

use anyhow::{Context, Result, bail};
use discord_rich_presence::DiscordIpc;
use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use pipe::{Pipe, Stream};
use serde_json::Value;

use crate::map::tracker::Image;

/// The application's Client ID: public, not a secret.
pub const CLIENT_ID: &str = "1586598570860216403";

/// Discord allows at most 5 updates per 20 seconds.
const MIN_INTERVAL: Duration = Duration::from_secs(4);

/// The zone and subzone arrive back to back: wait for the second one.
const SETTLE: Duration = Duration::from_millis(500);

/// How often to look for Discord while it is closed, and whether it still is there
/// while connected.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// After a connection that failed: Discord is starting, or refuses the application.
const RETRY_AFTER: Duration = Duration::from_secs(15);

const CLOSE: u32 = 2;

const PING: u32 = 3;

const PONG: u8 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// First line.
    pub details: Option<String>,
    pub state: Option<String>,
    pub large: Option<Image>,
    /// In a corner of the large one.
    pub small: Option<Image>,
    /// Start of the play session, in Unix seconds.
    pub since: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Update {
    /// Not connected to Discord at all.
    #[default]
    Off,
    /// Connected, with nothing on the profile.
    Idle,
    Show(Status),
}

/// The connection to Discord.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Off,
    /// Discord is closed or does not answer: still trying.
    Searching,
    Connected,
}

/// Ends, with the activity cleared, when the sender is dropped. `on_link` receives
/// each change of the connection.
pub fn spawn(on_link: impl FnMut(Link) + Send + 'static) -> (Sender<Update>, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    (tx, thread::spawn(move || run(&rx, pipe::open, on_link)))
}

/// Checks that Discord responds, without showing anything on the profile.
pub fn check() -> Result<()> {
    let stream = pipe::open().context("is Discord open?")?;
    connect(stream)?.close().context("closing")
}

fn connect(stream: Stream) -> Result<Pipe> {
    let mut client = Pipe::new(stream)?;
    // `send_handshake()` ignores what the reply says: check it here.
    client.send(serde_json::json!({ "v": 1, "client_id": CLIENT_ID }), 0)?;
    let (opcode, reply) = answer(&mut client)?;
    if opcode == CLOSE || reply["evt"] == "ERROR" {
        bail!("refused by Discord: {}", reason(&reply));
    }
    Ok(client)
}

/// The next message, pings aside.
fn answer(client: &mut Pipe) -> Result<(u32, Value)> {
    loop {
        match client.recv()? {
            (PING, content) => client.send(content, PONG)?,
            message => return Ok(message),
        }
    }
}

fn reason(reply: &Value) -> &str {
    reply["message"]
        .as_str()
        .or(reply["data"]["message"].as_str())
        .unwrap_or("unknown reason")
}

/// Fails once Discord is closed.
fn still_there(client: &mut Pipe) -> Result<()> {
    client.fill()?;
    while client.has_message() {
        match client.recv()? {
            (CLOSE, content) => bail!("closed by Discord: {}", reason(&content)),
            (PING, content) => client.send(content, PONG)?,
            _ => {}
        }
    }
    Ok(())
}

/// Fails only when the connection is lost.
fn send(client: &mut Pipe, update: &Update) -> Result<()> {
    match update {
        Update::Show(status) => {
            let mut activity = Activity::new();
            if let Some(since) = status.since {
                activity = activity.timestamps(Timestamps::new().start(since));
            }
            if let Some(details) = &status.details {
                activity = activity.details(details.as_str());
            }
            if let Some(state) = &status.state {
                activity = activity.state(state.as_str());
            }
            if let Some(large) = &status.large {
                let mut assets = Assets::new()
                    .large_image(large.key.as_str())
                    .large_text(large.text.as_str());
                if let Some(small) = &status.small {
                    assets = assets
                        .small_image(small.key.as_str())
                        .small_text(small.text.as_str());
                }
                activity = activity.assets(assets);
            }
            client.set_activity(activity)?;
        }
        Update::Off | Update::Idle => client.clear_activity()?,
    }
    let (opcode, reply) = answer(client)?;
    if opcode == CLOSE {
        bail!("closed by Discord: {}", reason(&reply));
    }
    // The connection is fine, and the same activity would be refused again.
    if reply["evt"] == "ERROR" {
        println!("!! Activity refused by Discord: {}", reason(&reply));
    }
    Ok(())
}

/// Clears the activity and leaves.
fn leave(mut client: Pipe) {
    let _ = send(&mut client, &Update::Idle);
    let _ = client.close();
}

fn run(
    rx: &Receiver<Update>,
    open: impl Fn() -> io::Result<Stream>,
    mut on_link: impl FnMut(Link),
) {
    let mut client: Option<Pipe> = None;
    let mut wanted = Update::Off;
    // What the current connection shows: nothing at first.
    let mut sent = Update::Idle;
    let mut connect_at = Instant::now();
    let mut send_at = Instant::now();
    let mut warned = false;
    let mut link = Link::Off;
    let mut report = |now: Link| {
        if link != now {
            link = now;
            on_link(now);
        }
    };
    loop {
        let until = |at: Instant| at.saturating_duration_since(Instant::now());
        let wait = match &client {
            _ if wanted == Update::Off => Duration::from_secs(3600),
            None => until(connect_at),
            Some(_) if wanted == sent => LOOK_EVERY,
            Some(_) => until(send_at).min(LOOK_EVERY),
        };
        match rx.recv_timeout(wait) {
            Ok(update) => {
                let now = Instant::now();
                if wanted == Update::Off {
                    // Just turned on: no reason to wait for the next attempt.
                    connect_at = now;
                }
                wanted = update;
                send_at = send_at.max(now + SETTLE); // only send the latest position
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if wanted == Update::Off {
            if let Some(client) = client.take() {
                leave(client);
            }
            report(Link::Off);
            continue;
        }

        let now = Instant::now();
        let mut retry = LOOK_EVERY;
        let result = match &mut client {
            Some(client) => still_there(client).and_then(|()| {
                if wanted != sent && now >= send_at {
                    send(client, &wanted)?;
                    sent = wanted.clone();
                    send_at = Instant::now() + MIN_INTERVAL;
                }
                Ok(())
            }),
            None if now < connect_at => continue,
            None => open()
                .context("is Discord open?")
                .and_then(|stream| {
                    retry = RETRY_AFTER;
                    connect(stream)
                })
                .map(|connected| {
                    client = Some(connected);
                    sent = Update::Idle;
                    warned = false;
                }),
        };
        match result {
            Ok(()) => report(Link::Connected),
            Err(e) => {
                // Connection lost: Discord has already cleared the activity.
                client = None;
                connect_at = Instant::now() + retry;
                report(Link::Searching);
                if !warned {
                    println!("!! Discord is unreachable ({e:#}). Will keep trying.");
                    warned = true;
                }
            }
        }
    }
    if let Some(client) = client {
        leave(client);
    }
    report(Link::Off);
}
