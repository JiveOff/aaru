//! What a tester of the Linux version can send: which system this is, and how far Aaru
//! gets. Written to a readable text file, and never sent. Only counts and states: no
//! packet, name, address, UID or key. An error message may name the program's folder.

use std::fmt::{Display, Write};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs};

use crate::decoder::Decoder;
use crate::wish_log::wine;

const WRITE_EVERY: Duration = Duration::from_secs(5);
const TITLE: &str = "Aaru on Linux: test report\n\
    Counts and states only, nothing about your account. You can read it before sending it.\n\n";

struct Report {
    path: PathBuf,
    /// In the order they were first noted.
    lines: Vec<(&'static str, String)>,
    changed: bool,
    written: Option<Instant>,
}

static REPORT: Mutex<Option<Report>> = Mutex::new(None);

/// Starts a new report in this file. Without it, nothing is noted.
pub fn start(path: PathBuf, version: &str) {
    let report = Report {
        path,
        lines: Vec::new(),
        changed: true,
        written: None,
    };
    *REPORT.lock().unwrap_or_else(PoisonError::into_inner) = Some(report);
    note("Aaru", version);
    note("System", system());
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease");
    note("Kernel", kernel.unwrap_or_default().trim());
    let set = |name| env::var(name).unwrap_or_else(|_| "?".into());
    let (desktop, session) = (set("XDG_CURRENT_DESKTOP"), set("XDG_SESSION_TYPE"));
    note("Desktop", format!("{desktop}, {session}"));
}

/// The latest value counts.
pub fn note(name: &'static str, value: impl Display) {
    with(|report| {
        let value = value.to_string();
        match report.lines.iter_mut().find(|(known, _)| *known == name) {
            Some((_, known)) if *known == value => return,
            Some((_, known)) => *known = value,
            None => report.lines.push((name, value)),
        }
        report.changed = true;
    });
}

/// Every state gone through, such as "Waiting, Opened".
pub fn follow(name: &'static str, state: &str) {
    with(|report| {
        match report.lines.iter_mut().find(|(known, _)| *known == name) {
            Some((_, states)) if states.ends_with(state) => return,
            // Hours of going back and forth say nothing more.
            Some((_, states)) if states.len() > 400 => return,
            Some((_, states)) => {
                let _ = write!(states, ", {state}");
            }
            None => report.lines.push((name, state.to_owned())),
        }
        report.changed = true;
    });
}

/// Called about once a second by the capture.
pub(crate) fn capture(decoder: &Decoder, game: Option<bool>) {
    if game == Some(true) {
        note("Game seen among the programs", "yes");
        // Looking for it reads many folders: once is enough.
        let looked = with(|report| report.lines.iter().any(|(name, _)| *name == WISHES));
        if looked == Some(false) {
            let found = wine::installed().is_some();
            note(WISHES, if found { "yes" } else { "no" });
        }
    }
    let stats = &decoder.stats;
    let ignored: u64 = stats.ignored.values().sum();
    note("Game packets received", stats.packets);
    note("Messages read", stats.commands);
    note("Unreadable for lack of a key", stats.key_errors);
    note("Unreadable packets", ignored);
    note("Crashes while reading", stats.decoder_panics);
    let warnings = decoder.warnings();
    if !warnings.is_empty() {
        let lines = warnings.iter().map(|(text, n)| format!("\n  {n} x {text}"));
        note("Warnings", lines.collect::<String>());
    }
    save(false);
}

const WISHES: &str = "Game folder found, for the wishes";

/// Writes what changed, now or when the last time is far enough.
pub fn save(now: bool) {
    with(|report| {
        let recent = report.written.is_some_and(|at| at.elapsed() < WRITE_EVERY);
        if !report.changed || (recent && !now) {
            return;
        }
        report.changed = false;
        report.written = Some(Instant::now());
        let lines = report.lines.iter();
        let lines: String = lines.map(|(name, v)| format!("{name}: {v}\n")).collect();
        // It holds the name of the user.
        let home = env::var("HOME").unwrap_or_default();
        let lines = match home.as_str() {
            "" | "/" => lines,
            home => lines.replace(home, "~"),
        };
        if let Some(folder) = report.path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        let _ = fs::write(&report.path, format!("{TITLE}{lines}"));
    });
}

fn with<T>(change: impl FnOnce(&mut Report) -> T) -> Option<T> {
    let mut report = REPORT.lock().unwrap_or_else(PoisonError::into_inner);
    report.as_mut().map(change)
}

fn system() -> String {
    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="));
    name.unwrap_or("?").trim_matches('"').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::Health;

    #[test]
    fn tells_how_far_aaru_gets() {
        note("Before", "lost");
        let path = env::temp_dir().join(format!("aaru-report-{}.txt", std::process::id()));
        start(path.clone(), "1.2.3");
        for state in ["Waiting", "Opened", "Opened", "Playing"] {
            follow("Went through", state);
        }
        note("Discord", "closed");
        note(
            "Error",
            format!("cannot open {}/games", env::var("HOME").unwrap()),
        );
        note("Discord", "connected");
        capture(&Decoder::new(Health::default()).unwrap(), Some(false));
        save(true);

        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        for line in [
            "Aaru: 1.2.3",
            "Went through: Waiting, Opened, Playing",
            "Discord: connected",
            "Error: cannot open ~/games",
            "Game packets received: 0",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
        assert!(!text.contains("lost") && !text.contains("Game seen"));
    }
}
