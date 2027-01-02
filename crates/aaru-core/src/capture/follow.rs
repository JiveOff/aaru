//! Reads a capture while `record` is still writing it: what it holds so far, then the rest
//! as it comes. Aaru can then be closed and opened again without the game.

#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use chrono::{DateTime, Local, TimeDelta};

use crate::capture::decoder::{Decoded, Direction};
use crate::capture::replay::Entry;
use crate::capture::session::{Change, Event, Session};

const READ_EVERY: Duration = Duration::from_millis(50);
const LOOK_EVERY: TimeDelta = TimeDelta::seconds(1);

pub struct Follower {
    reader: BufReader<File>,
    /// The line being read: `record` may have written only its start.
    line: Vec<u8>,
    session: Session,
    /// When the recording starts, and what stands for it on the session's clock.
    start: Option<(DateTime<Local>, Instant)>,
    looked: Option<DateTime<Local>>,
}

impl Follower {
    pub fn open(path: &str) -> Result<Self> {
        let file = File::open(path).with_context(|| path.to_owned())?;
        Ok(Self {
            reader: BufReader::new(file),
            line: Vec::new(),
            session: Session::default(),
            start: None,
            looked: None,
        })
    }

    /// Everything written since the last time, with the time when it was recorded.
    pub fn catch_up(&mut self, mut on_event: impl FnMut(DateTime<Local>, Event)) -> Result<()> {
        while self.next_line()? {
            let entry = serde_json::from_slice(&self.line).context("reading the capture")?;
            self.line.clear();
            self.entry(entry, &mut on_event);
        }
        Ok(())
    }

    /// Blocks until `stop` becomes true.
    pub fn run(
        mut self,
        stop: &AtomicBool,
        mut on_event: impl FnMut(DateTime<Local>, Event),
    ) -> Result<()> {
        while !stop.load(Ordering::Relaxed) {
            self.catch_up(&mut on_event)?;
            self.look(Local::now(), &mut on_event);
            thread::sleep(READ_EVERY);
        }
        Ok(())
    }

    fn next_line(&mut self) -> Result<bool> {
        self.reader.read_until(b'\n', &mut self.line)?;
        Ok(self.line.ends_with(b"\n"))
    }

    fn entry(&mut self, entry: Entry, on_event: &mut impl FnMut(DateTime<Local>, Event)) {
        let Some((time, sent, decoded)) = decoded(entry) else {
            return;
        };
        self.look(time, on_event);
        let mut decoded = vec![decoded];
        let now = self.clock(time);
        let since = self
            .session
            .packet(now, time.timestamp(), sent, &mut decoded);
        if let Some(since) = since {
            on_event(time, Event::Packet { since, decoded });
        }
    }

    /// The process of the game does not count: what is read may be long past.
    fn look(&mut self, at: DateTime<Local>, on_event: &mut impl FnMut(DateTime<Local>, Event)) {
        if self.looked.is_some_and(|looked| at - looked < LOOK_EVERY) {
            return;
        }
        self.looked = Some(at);
        let now = self.clock(at);
        for change in self.session.check(now, None) {
            on_event(
                at,
                match change {
                    Change::Opened => Event::Opened,
                    Change::Closed => Event::Closed,
                },
            );
        }
        on_event(at, Event::Tick);
    }

    fn clock(&mut self, at: DateTime<Local>) -> Instant {
        let (first, start) = *self.start.get_or_insert_with(|| (at, Instant::now()));
        start + (at - first).to_std().unwrap_or_default()
    }
}

/// When it was recorded, and whether it comes from the game.
fn decoded(entry: Entry) -> Option<(DateTime<Local>, bool, Decoded)> {
    Some(match entry {
        Entry::Command {
            time,
            dir,
            command_id: id,
            header_len,
            data: message,
        } => {
            let command = Decoded::Command {
                dir,
                id,
                header_len,
                message,
            };
            (time, dir == Direction::Sent, command)
        }
        Entry::Connection { time, event } => {
            let event = match event.as_str() {
                "handshake_requested" => "handshake_requested",
                "handshake_established" => "handshake_established",
                "disconnected" => "disconnected",
                _ => return None,
            };
            let sent = event == "handshake_requested";
            (time, sent, Decoded::Connection(event))
        }
        // Not said in the recording. Nothing else shows that an unreadable game is running.
        Entry::KeyError { time, message } => (time, true, Decoded::KeyError(message)),
        Entry::Incomplete { time, incomplete } => (time, false, Decoded::Incomplete(incomplete)),
        Entry::Marker { .. } | Entry::Other => return None,
    })
}
