//! Affiche sur Discord la zone actuelle dans Genshin Impact.
//!
//! `presence`                          à lancer en administrateur, AVANT le jeu ;
//! `presence --replay <capture.jsonl>` montre ce qui aurait été affiché ;
//! `presence --check-discord`          vérifie la connexion à Discord.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::prelude::*;
use rust_rp::decoder::Direction;
use rust_rp::discord;
use rust_rp::tracker::{Shown, Tracker};
use rust_rp::zones::Zones;
use serde::Deserialize;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => live(),
        ["--replay", path] => replay(path),
        ["--check-discord"] => {
            discord::check()?;
            println!("Discord répond et accepte l'application.");
            Ok(())
        }
        _ => bail!("usage : presence [--replay <capture.jsonl> | --check-discord]"),
    }
}

fn project_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(name)
}

fn tracker() -> Result<Tracker> {
    Ok(Tracker::new(Zones::load(&project_file("data/zones.toml"))?))
}

fn describe(shown: &Shown) -> String {
    match &shown.state {
        Some(state) => format!("{} | {state}", shown.details),
        None => shown.details.clone(),
    }
}

fn replay(path: &str) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum Line {
        Command {
            time: String,
            dir: Direction,
            command_id: u16,
            data: String,
        },
        Marker {
            label: String,
        },
        #[serde(other)]
        Other,
    }

    let mut tracker = tracker()?;
    let mut last = None;
    for line in BufReader::new(File::open(path).with_context(|| path.to_owned())?).lines() {
        match serde_json::from_str(&line?)? {
            Line::Command {
                time,
                dir,
                command_id,
                data,
            } => {
                tracker.command(dir, command_id, &BASE64_STANDARD.decode(data)?);
                let shown = tracker.shown();
                if shown != last {
                    let text = shown.as_ref().map_or("(rien)".to_owned(), describe);
                    println!("{} {text}", time.get(11..19).unwrap_or(&time));
                    last = shown;
                }
                for what in tracker.take_unknown() {
                    println!("   inconnu : {what}");
                }
            }
            Line::Marker { label } => println!("            -- marqueur {label}"),
            Line::Other => {}
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn live() -> Result<()> {
    bail!("la capture ne fonctionne que sous Windows ; --replay fonctionne partout");
}

#[cfg(windows)]
fn live() -> Result<()> {
    use std::io;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::thread;
    use std::time::{Duration, Instant};

    use chrono::Local;
    use rust_rp::capture::{self, Captured};
    use rust_rp::decoder::{Decoded, Decoder};
    use rust_rp::discord::Status;
    use rust_rp::health::Health;

    /// Le jeu envoie des paquets en continu, même immobile. Un simple
    /// « disconnected » ne suffit pas : il y en a un en quittant la théière.
    const GAME_CLOSED_AFTER: Duration = Duration::from_secs(30);

    enum Event {
        Capture(Captured),
        Ended(Result<()>),
    }

    let health = Health::default();
    health.install();
    let mut decoder = Decoder::new(health)?;
    let mut tracker = tracker()?;

    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let capture = {
        let stop = stop.clone();
        thread::spawn(move || {
            let result = capture::run(&stop, |event| {
                let _ = tx.send(Event::Capture(event));
            });
            let _ = tx.send(Event::Ended(result));
        })
    };
    thread::spawn(move || {
        for line in io::stdin().lines() {
            if line.is_ok_and(|l| l.trim().eq_ignore_ascii_case("q")) {
                stop.store(true, Ordering::Relaxed);
                return;
            }
        }
    });
    let (discord, discord_thread) = discord::spawn();

    let mut last = None;
    // Dernier paquet et début de session, tant que le jeu tourne.
    let mut session: Option<(Instant, i64)> = None;
    let mut key_warned = false;
    let result = loop {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(Event::Capture(Captured::Started)) => {
                println!("Prêt : lance le jeu maintenant. q + Entrée = arrêter.");
            }
            Ok(Event::Capture(Captured::Packet(kind, bytes))) => {
                let since = session.map_or_else(|| Local::now().timestamp(), |s| s.1);
                session = Some((Instant::now(), since));
                for decoded in decoder.packet(kind, bytes) {
                    match decoded {
                        Decoded::Command {
                            dir, id, message, ..
                        } => tracker.command(dir, id, &message),
                        Decoded::KeyError(e) if !key_warned => {
                            key_warned = true;
                            println!("!! Déchiffrement impossible ({e}).");
                            println!("   Ferme le jeu et relance-le en laissant ceci ouvert.");
                        }
                        Decoded::KeyError(_) | Decoded::Connection(_) => {}
                    }
                }
                let shown = tracker.shown();
                if shown != last {
                    if let Some(shown) = &shown {
                        println!("{} {}", Local::now().format("%H:%M:%S"), describe(shown));
                    }
                    let _ = discord.send(shown.clone().map(|shown| Status { shown, since }));
                    last = shown;
                }
                for what in tracker.take_unknown() {
                    log_unknown(&what);
                }
            }
            Ok(Event::Ended(result)) => break result,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break Ok(()),
        }
        if session.is_some_and(|(seen, _)| seen.elapsed() >= GAME_CLOSED_AFTER) {
            println!("{} Jeu fermé.", Local::now().format("%H:%M:%S"));
            session = None;
            last = None;
            key_warned = false;
            tracker.reset();
            let _ = discord.send(None);
        }
    };

    drop(discord);
    let _ = discord_thread.join();
    let _ = capture.join();
    result
}

/// Pour compléter `data/zones.toml` plus tard.
#[cfg(windows)]
fn log_unknown(what: &str) {
    use std::fs::OpenOptions;
    use std::io::Write;

    println!("   inconnu : {what} (noté dans inconnus.log)");
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(project_file("inconnus.log"));
    let line = format!(
        "{} {what}",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
    );
    if let Err(e) = file.and_then(|mut f| writeln!(f, "{line}")) {
        println!("   inconnus.log : {e}");
    }
}
