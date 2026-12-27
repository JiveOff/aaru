//! Boucle de capture en direct, commune à `presence` et à l'application.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use chrono::Local;

use crate::capture::{self, Captured};
use crate::decoder::{Decoded, Decoder};
use crate::health::Health;

/// Le jeu envoie des paquets en continu, même immobile. Un simple
/// « disconnected » ne suffit pas : il y en a un en quittant la théière.
const GAME_CLOSED_AFTER: Duration = Duration::from_secs(30);

pub enum Event {
    /// La capture tourne : le jeu peut être lancé.
    Ready,
    Packet {
        /// Début de la session de jeu, en secondes Unix.
        since: i64,
        decoded: Vec<Decoded>,
    },
    Closed,
    /// Environ une fois par seconde sans paquet.
    Tick,
}

/// Bloque jusqu'à ce que `stop` passe à vrai. Exige les droits administrateur.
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

        // Dernier paquet et début de session, tant que le jeu tourne.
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
                // La capture est finie : arrêt demandé, ou erreur.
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
