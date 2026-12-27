//! Envoi de l'activité au client Discord local, dans son propre thread pour
//! qu'un Discord fermé ou lent ne bloque jamais la capture.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use discord_rich_presence::activity::{Activity, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json::Value;

use crate::tracker::Shown;

/// Application « Client ID » : public, ce n'est pas un secret.
pub const CLIENT_ID: &str = "1586598570860216403";

/// Discord limite les mises à jour à 5 par 20 secondes.
const MIN_INTERVAL: Duration = Duration::from_secs(4);
/// La zone et la sous-zone arrivent coup sur coup : on attend la seconde.
const SETTLE: Duration = Duration::from_millis(500);
const RETRY_EVERY: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub shown: Shown,
    /// Début de la session de jeu, en secondes Unix.
    pub since: i64,
}

/// `None` efface l'activité.
pub type Update = Option<Status>;

/// Se termine, activité effacée, quand l'émetteur est lâché.
pub fn spawn() -> (Sender<Update>, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    (tx, thread::spawn(move || run(&rx)))
}

/// Vérifie que Discord répond, sans rien afficher sur le profil.
pub fn check() -> Result<()> {
    connect()?.close().context("fermeture")
}

fn connect() -> Result<DiscordIpcClient> {
    let mut client = DiscordIpcClient::new(CLIENT_ID);
    client.connect_ipc().context("Discord est-il ouvert ?")?;
    // `connect()` ignore la réponse à la poignée de main : on la vérifie.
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
        bail!("refusé par Discord : {message}");
    }
    Ok(())
}

fn send(client: &mut DiscordIpcClient, update: &Update) -> Result<()> {
    match update {
        Some(status) => {
            let mut activity = Activity::new()
                .details(status.shown.details.as_str())
                .timestamps(Timestamps::new().start(status.since));
            if let Some(state) = &status.shown.state {
                activity = activity.state(state.as_str());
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
                continue; // ne garder que la dernière position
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
                // Connexion perdue : Discord a déjà effacé l'activité.
                sent = None;
                not_before = Instant::now() + RETRY_EVERY;
                if !warned {
                    println!("!! Discord injoignable ({e:#}). Nouvel essai régulier.");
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
