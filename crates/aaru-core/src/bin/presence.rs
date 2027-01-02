//! Shows the current Genshin Impact zone on Discord.
//!
//! `presence`                          run as administrator, BEFORE the game;
//! `presence --replay <capture.jsonl>` shows what would have been displayed;
//! `presence --check-discord`          checks the connection to Discord.

use aaru_core::capture::replay::{self, Entry};
use aaru_core::local::discord;
use aaru_core::map::tracker::{Shown, Tracker};
use aaru_core::map::zones::{self, Zones};
use aaru_core::protocol;
use anyhow::{Result, bail};
use std::path::Path;

const LOG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../unknown.log");

fn main() -> Result<()> {
    protocol::load_project()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => live(),
        ["--replay", path] => replay(path),
        ["--check-discord"] => {
            discord::check()?;
            println!("Discord is responding and accepts the application.");
            Ok(())
        }
        _ => bail!("usage: presence [--replay <capture.jsonl> | --check-discord]"),
    }
}

fn tracker() -> Result<Tracker> {
    Ok(Tracker::new(Zones::project(aaru_core::lang::Lang::French)?))
}

fn describe(shown: &Shown) -> String {
    match &shown.state {
        Some(state) => format!("{} | {state}", shown.details),
        None => shown.details.clone(),
    }
}

fn replay(path: &str) -> Result<()> {
    let mut tracker = tracker()?;
    let mut last = None;
    replay::read(path, |entry| match entry {
        Entry::Command {
            time,
            dir,
            command_id,
            data,
            ..
        } => {
            tracker.command(dir, command_id, &data);
            let shown = tracker.shown();
            if shown != last {
                let text = shown.as_ref().map_or("(nothing)".to_owned(), describe);
                println!("{} {text}", time.format("%H:%M:%S"));
                last = shown;
            }
            for what in tracker.take_unknown() {
                println!("   unknown: {what}");
            }
        }
        Entry::Marker { label } => println!("            -- marker {label}"),
        _ => {}
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn live() -> Result<()> {
    bail!("capturing only works on Windows and Linux; --replay works everywhere");
}

#[cfg(any(windows, target_os = "linux"))]
fn live() -> Result<()> {
    use std::io;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use aaru_core::capture::decoder::Decoded;
    use aaru_core::capture::live::{self, Event};
    use aaru_core::local::discord::{Link, Status, Update};
    use chrono::Local;

    let mut tracker = tracker()?;
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = stop.clone();
        thread::spawn(move || {
            for line in io::stdin().lines() {
                if line.is_ok_and(|l| l.trim().eq_ignore_ascii_case("q")) {
                    stop.store(true, Ordering::Relaxed);
                    return;
                }
            }
        });
    }
    let (discord, discord_thread) = discord::spawn(|link| {
        if link == Link::Connected {
            println!("Connected to Discord.");
        }
    });
    let _ = discord.send(Update::Idle);

    let mut last = None;
    let mut key_warned = false;
    let result = live::run(&stop, |event| match event {
        Event::Ready => println!("Ready: start the game now. q + Enter = stop."),
        Event::Opened => println!("The game is open: log in."),
        Event::Packet { since, decoded } => {
            for decoded in decoded {
                match decoded {
                    Decoded::Command {
                        dir, id, message, ..
                    } => tracker.command(dir, id, &message),
                    Decoded::KeyError(e) if !key_warned => {
                        key_warned = true;
                        println!("!! Cannot decrypt ({e}).");
                        println!("   Close the game and start it again, keeping this open.");
                    }
                    Decoded::LoginMissed if !key_warned => {
                        key_warned = true;
                        println!("!! The game was already connected.");
                        println!("   Close the game and start it again, keeping this open.");
                    }
                    Decoded::Incomplete(true) => {
                        tracker.reset();
                        println!("!! A part of the game's data was missed.");
                        println!("   Go back to the login screen and log in again.");
                    }
                    Decoded::KeyError(_)
                    | Decoded::LoginMissed
                    | Decoded::Incomplete(false)
                    | Decoded::Connection(_) => {}
                }
            }
            let shown = tracker.shown();
            if shown != last {
                if let Some(shown) = &shown {
                    println!("{} {}", Local::now().format("%H:%M:%S"), describe(shown));
                }
                let _ = discord.send(shown.clone().map_or(Update::Idle, |shown| {
                    Update::Show(Status {
                        details: Some(shown.details),
                        state: shown.state,
                        large: shown.image,
                        small: None,
                        since: Some(since),
                    })
                }));
                last = shown;
            }
            for what in tracker.take_unknown() {
                println!("   unknown: {what} (logged to unknown.log)");
                if let Err(e) = zones::log_unknown(Path::new(LOG), &what) {
                    println!("   unknown.log: {e}");
                }
            }
        }
        Event::Closed => {
            println!("{} Game closed.", Local::now().format("%H:%M:%S"));
            last = None;
            key_warned = false;
            tracker.reset();
            let _ = discord.send(Update::Idle);
        }
        Event::Tick => {}
    });

    drop(discord);
    let _ = discord_thread.join();
    result
}
