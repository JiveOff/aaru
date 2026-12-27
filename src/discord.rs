//! Sends the activity to the local Discord client, in its own thread so that a
//! closed or slow Discord never blocks the capture.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json::Value;

use crate::tracker::Image;

/// The application's Client ID: public, not a secret.
pub const CLIENT_ID: &str = "1586598570860216403";

/// Discord allows at most 5 updates per 20 seconds.
const MIN_INTERVAL: Duration = Duration::from_secs(4);
/// The zone and subzone arrive back to back: wait for the second one.
const SETTLE: Duration = Duration::from_millis(500);
const RETRY_EVERY: Duration = Duration::from_secs(15);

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

/// `None` clears the activity.
pub type Update = Option<Status>;

/// Ends, with the activity cleared, when the sender is dropped.
pub fn spawn() -> (Sender<Update>, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    (tx, thread::spawn(move || run(&rx)))
}

/// Checks that Discord responds, without showing anything on the profile.
pub fn check() -> Result<()> {
    connect()?.close().context("closing")
}

fn connect() -> Result<DiscordIpcClient> {
    let mut client = DiscordIpcClient::new(CLIENT_ID);
    client.connect_ipc().context("is Discord open?")?;
    // `connect()` ignores the handshake reply: check it here.
    client.send(serde_json::json!({ "v": 1, "client_id": CLIENT_ID }), 0)?;
    accept(client.recv()?)?;
    Ok(client)
}

fn accept((opcode, reply): (u32, Value)) -> Result<()> {
    if opcode == 2 || reply["evt"] == "ERROR" {
        let message = reply["message"]
            .as_str()
            .or(reply["data"]["message"].as_str())
            .unwrap_or("raison inconnue");
        bail!("refused by Discord: {message}");
    }
    Ok(())
}

fn send(client: &mut DiscordIpcClient, update: &Update) -> Result<()> {
    match update {
        Some(status) => {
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
        None => client.clear_activity()?,
    }
    accept(client.recv()?)
}

fn run(rx: &Receiver<Update>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut wanted: Update = None;
    let mut sent: Update = None;
    let mut not_before = Instant::now();
    let mut warned = false;
    loop {
        let wait = if wanted == sent {
            Duration::from_secs(3600)
        } else {
            not_before.saturating_duration_since(Instant::now())
        };
        match rx.recv_timeout(wait) {
            Ok(update) => {
                wanted = update;
                not_before = not_before.max(Instant::now() + SETTLE);
                continue; // only keep the latest position
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if wanted == sent {
            continue;
        }

        let result = match client.take() {
            Some(client) => Ok(client),
            None => connect(),
        }
        .and_then(|mut client| send(&mut client, &wanted).map(|()| client));
        match result {
            Ok(connected) => {
                client = Some(connected);
                sent = wanted.clone();
                not_before = Instant::now() + MIN_INTERVAL;
                warned = false;
            }
            Err(e) => {
                // Connection lost: Discord has already cleared the activity.
                sent = None;
                not_before = Instant::now() + RETRY_EVERY;
                if !warned {
                    println!("!! Discord is unreachable ({e:#}). Will keep trying.");
                    warned = true;
                }
            }
        }
    }
    if let Some(mut client) = client {
        let _ = send(&mut client, &None);
        let _ = client.close();
    }
}
