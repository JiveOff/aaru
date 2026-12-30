//! When the player played, from one login to the return to the login screen. Kept on this
//! computer only.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// In seconds, like everything here. The game is never this quiet while playing: beyond, it
/// was closed, or the computer slept.
const QUIET: i64 = 30;
/// Back sooner than this, it is the same session: the connection or the game had failed.
const BREAK: i64 = 5 * 60;
/// What a crash can lose.
const SAVE_EVERY: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Played {
    /// In Unix seconds.
    pub from: i64,
    pub to: i64,
    /// Time in between without the game.
    #[serde(default)]
    pub away: i64,
}

impl Played {
    pub fn seconds(&self) -> i64 {
        (self.to - self.from - self.away).max(0)
    }
}

/// Those of one account, oldest first.
#[derive(Default)]
pub struct Sessions {
    list: Vec<Played>,
    /// Not in the file yet.
    changed: bool,
    due: bool,
    /// End of the last session in the file.
    saved: i64,
    /// The file is there but could not be read: it must not be replaced.
    unread: bool,
}

/// Empty without a file. A damaged one is set aside rather than overwritten.
fn read(path: &Path) -> io::Result<Vec<Played>> {
    let json = match fs::read(path) {
        Ok(json) => json,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    if let Ok(list) = serde_json::from_slice(&json) {
        return Ok(list);
    }
    fs::rename(path, path.with_extension("damaged.json"))?;
    Ok(Vec::new())
}

impl Sessions {
    pub fn load(path: &Path) -> Self {
        let list = read(path);
        Self {
            unread: list.is_err(),
            list: list.unwrap_or_default(),
            ..Self::default()
        }
    }

    pub fn list(&self) -> &[Played] {
        &self.list
    }

    /// The game is being played. Returns whether there is something new to show.
    pub fn follow(&mut self, now: i64) -> bool {
        let new = Played {
            from: now,
            to: now,
            away: 0,
        };
        match self.list.last_mut() {
            Some(last) if (last.to - now).abs() < BREAK => {
                // The clock was set back a little.
                if now <= last.to {
                    return false;
                }
                let gap = now - last.to;
                if gap > QUIET {
                    last.away += gap;
                }
                last.to = now;
            }
            _ => {
                self.list.push(new);
                self.due = true;
            }
        }
        self.changed = true;
        self.due |= now - self.saved >= SAVE_EVERY;
        self.due
    }

    /// The game is no longer played: the end must be saved.
    pub fn cut(&mut self) {
        self.due |= self.changed;
    }

    /// Writes the file once in a while, and after `cut`.
    pub fn save(&mut self, path: &Path) -> Result<()> {
        if !self.due {
            return Ok(());
        }
        // Even if it fails: it is tried again a minute later.
        (self.due, self.changed) = (false, false);
        self.saved = self.list.last().map_or(0, |last| last.to);
        if self.unread {
            self.changed = true;
            let mut before = read(path)?;
            before.append(&mut self.list);
            self.list = before;
            (self.unread, self.changed) = (false, false);
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Renamed once complete: nothing else could give these sessions back.
        let partial = path.with_extension("tmp");
        let mut file = File::create(&partial)?;
        file.write_all(&serde_json::to_vec(&self.list)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&partial, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(sessions: &mut Sessions, from: i64, to: i64) {
        for now in (from..=to).step_by(5) {
            sessions.follow(now);
        }
    }

    #[test]
    fn a_short_break_is_the_same_session_but_does_not_count() {
        let mut sessions = Sessions::default();
        play(&mut sessions, 1_000, 2_000);
        play(&mut sessions, 2_200, 3_000);
        play(&mut sessions, 3_300, 4_000);
        let [first, second] = sessions.list() else {
            panic!("{:?}", sessions.list());
        };
        assert_eq!(
            (first.from, first.to, first.seconds()),
            (1_000, 3_000, 1_800)
        );
        assert_eq!((second.from, second.seconds()), (3_300, 700));
    }

    #[test]
    fn a_clock_set_back_never_shortens_a_session() {
        let mut sessions = Sessions::default();
        play(&mut sessions, 10_000, 11_000);
        play(&mut sessions, 10_900, 11_100);
        assert_eq!(sessions.list().len(), 1);
        assert_eq!(sessions.list()[0].seconds(), 1_100);
        play(&mut sessions, 5_000, 5_100);
        assert_eq!(sessions.list()[1].seconds(), 100);
    }

    #[test]
    fn the_file_is_written_once_a_minute_and_at_the_end() {
        let path = std::env::temp_dir().join(format!("aaru-sessions-{}.json", std::process::id()));
        let saved = || Sessions::load(&path).list().to_vec();
        let mut sessions = Sessions::default();
        sessions.follow(1_000);
        sessions.save(&path).unwrap();
        assert_eq!(saved(), sessions.list());
        assert!(!sessions.follow(1_020));
        sessions.save(&path).unwrap();
        assert_eq!(saved()[0].to, 1_000);
        sessions.cut();
        sessions.save(&path).unwrap();
        assert_eq!(saved()[0].to, 1_020);

        let mut again = Sessions::load(&path);
        again.follow(1_100);
        again.save(&path).unwrap();
        assert_eq!(saved()[0].seconds(), 20);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let folder = std::env::temp_dir().join(format!("aaru-damaged-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("sessions.json");
        fs::write(&path, "[{\"from\":1").unwrap();
        let mut sessions = Sessions::load(&path);
        sessions.follow(1_000);
        sessions.save(&path).unwrap();
        assert_eq!(Sessions::load(&path).list().len(), 1);
        let aside = fs::read_to_string(folder.join("sessions.damaged.json")).unwrap();
        assert_eq!(aside, "[{\"from\":1");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_replaced() {
        let folder = std::env::temp_dir().join(format!("aaru-unread-{}", std::process::id()));
        let path = folder.join("sessions.json");
        // A folder fails to be read on every system, as a locked file does.
        fs::create_dir_all(&path).unwrap();
        let mut sessions = Sessions::load(&path);
        sessions.follow(1_000);
        assert!(sessions.save(&path).is_err());
        assert!(path.is_dir());

        fs::remove_dir(&path).unwrap();
        fs::write(&path, r#"[{"from":100,"to":200}]"#).unwrap();
        sessions.cut();
        sessions.save(&path).unwrap();
        let from: Vec<i64> = Sessions::load(&path)
            .list()
            .iter()
            .map(|p| p.from)
            .collect();
        assert_eq!(from, [100, 1_000]);
        fs::remove_dir_all(&folder).unwrap();
    }
}
