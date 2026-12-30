//! What helps to understand a problem: which system this is, and how far Aaru gets. The
//! user copies it from the settings or the loading screen into an issue, which is public.
//! So only counts and states: no packet, name, address, UID or key, and paths without the
//! user's name.
//! Nothing is written to disk nor sent.

use std::env;
use std::fmt::{Display, Write};
use std::sync::{Mutex, PoisonError};

use crate::capture::decoder::Decoder;

/// In the order they were first noted.
struct Report(Vec<(&'static str, String)>);

static REPORT: Mutex<Report> = Mutex::new(Report(Vec::new()));

/// What is known from the start.
pub fn start(version: &str) {
    note("Aaru", version);
    note("System", system());
}

/// The latest value counts.
pub fn note(name: &'static str, value: impl Display) {
    let mut report = REPORT.lock().unwrap_or_else(PoisonError::into_inner);
    report.note(name, value.to_string());
}

/// Every state gone through, such as "Waiting, Opened".
pub fn follow(name: &'static str, state: &str) {
    let mut report = REPORT.lock().unwrap_or_else(PoisonError::into_inner);
    report.follow(name, state);
}

/// Called about once a second by the capture.
#[cfg_attr(not(any(windows, target_os = "linux")), expect(dead_code))]
pub(crate) fn game(open: Option<bool>) {
    if open == Some(true) {
        note("Game seen among the programs", "yes");
    }
}

/// `dropped`: packets left out because too many were waiting. Called about once a second by
/// the capture.
#[cfg_attr(not(any(windows, target_os = "linux")), expect(dead_code))]
pub(crate) fn capture(decoder: &Decoder, dropped: u64) {
    let stats = &decoder.stats;
    let ignored: u64 = stats.ignored.values().sum();
    note("Game packets received", stats.packets);
    if dropped > 0 {
        note("Game packets left out", dropped);
    }
    note("Messages read", stats.commands);
    note("Unreadable for lack of a key", stats.key_errors);
    note("Unreadable packets", ignored);
    note("Crashes while reading", stats.decoder_panics);
    let warnings = decoder.warnings();
    if !warnings.is_empty() {
        let lines = warnings.iter().map(|(text, n)| format!("\n  {n} x {text}"));
        note("Warnings", lines.collect::<String>());
    }
}

/// Everything noted, to be read by a person.
pub fn text() -> String {
    let report = REPORT.lock().unwrap_or_else(PoisonError::into_inner);
    let home = env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    without_user(&report.text(), &home.unwrap_or_default())
}

impl Report {
    fn note(&mut self, name: &'static str, value: String) {
        match self.0.iter_mut().find(|(known, _)| *known == name) {
            Some((_, known)) => *known = value,
            None => self.0.push((name, value)),
        }
    }

    fn follow(&mut self, name: &'static str, state: &str) {
        match self.0.iter_mut().find(|(known, _)| *known == name) {
            Some((_, states)) if states.ends_with(state) => {}
            // Hours of going back and forth say nothing more.
            Some((_, states)) if states.len() > 400 => {}
            Some((_, states)) => {
                let _ = write!(states, ", {state}");
            }
            None => self.0.push((name, state.to_owned())),
        }
    }

    fn text(&self) -> String {
        let lines = self.0.iter();
        lines.map(|(name, v)| format!("{name}: {v}\n")).collect()
    }
}

/// The name of the user is in the path of their folder, and sometimes in others, such as
/// `/run/media/<name>/`.
fn without_user(text: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return text.to_owned();
    }
    let mut text = text.replace(home, "~");
    let user = home.rsplit(['/', '\\']).next().unwrap_or_default();
    for separator in ['/', '\\'] {
        text = text.replace(
            &format!("{separator}{user}{separator}"),
            &format!("{separator}<user>{separator}"),
        );
    }
    text
}

#[cfg(target_os = "linux")]
fn system() -> String {
    use std::fs;

    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="));
    let name = name.unwrap_or("Linux").trim_matches('"');
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let set = |name| env::var(name).unwrap_or_else(|_| "?".into());
    let (desktop, session) = (set("XDG_CURRENT_DESKTOP"), set("XDG_SESSION_TYPE"));
    format!("{name}, kernel {}, {desktop}, {session}", kernel.trim())
}

#[cfg(windows)]
fn system() -> String {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `version` outlives the call and holds its own size, as it requires.
    unsafe { RtlGetVersion(&mut version) };
    let build = version.dwBuildNumber;
    // Windows 11 still says that it is version 10.
    let name = if build >= 22000 {
        11
    } else {
        version.dwMajorVersion
    };
    format!("Windows {name}, build {build}")
}

#[cfg(not(any(windows, target_os = "linux")))]
fn system() -> String {
    env::consts::OS.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_how_far_aaru_gets() {
        let mut report = Report(Vec::new());
        report.note("Aaru", "1.2.3".into());
        for state in ["Waiting", "Opened", "Opened", "Playing"] {
            report.follow("Went through", state);
        }
        report.note("Discord", "Off".into());
        report.note("Messages read", "5".into());
        report.note("Discord", "Connected".into());
        assert_eq!(
            report.text(),
            "Aaru: 1.2.3\nWent through: Waiting, Opened, Playing\nDiscord: Connected\n\
             Messages read: 5\n"
        );
    }

    #[test]
    fn hides_the_name_of_the_user() {
        let linux = "setcap '/home/lumine/a/aaru' /run/media/lumine/disk";
        assert_eq!(
            without_user(linux, "/home/lumine"),
            "setcap '~/a/aaru' /run/media/<user>/disk"
        );
        let windows = r"C:\Users\lumine\a.toml D:\lumine\b";
        assert_eq!(
            without_user(windows, r"C:\Users\lumine"),
            r"~\a.toml D:\<user>\b"
        );
        assert_eq!(without_user("/a", "/"), "/a");
    }

    #[test]
    fn names_the_system() {
        assert!(!system().is_empty());
    }
}
