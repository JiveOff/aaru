//! Writes decrypted commands as JSON lines.

use std::collections::BTreeMap;
use std::io::Write;

use anyhow::{Context, Result};
use base64::prelude::*;
use chrono::{DateTime, Local, SecondsFormat};
use serde::Serialize;

use crate::capture::decoder::{self, Decoded, Decoder, Direction};
use crate::capture::health::Health;

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Line<'a> {
    Command {
        time: String,
        dir: Direction,
        command_id: u16,
        header_len: u16,
        /// Message size, without the header.
        size: usize,
        data: String,
        /// The message is left out, see `server::Packets`.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        withheld: bool,
    },
    Marker {
        time: String,
        n: u32,
        label: &'a str,
    },
    Connection {
        time: String,
        event: &'a str,
    },
    KeyError {
        time: String,
        message: &'a str,
    },
    LoginMissed {
        time: String,
    },
    /// Whether a part of the session is missing.
    Incomplete {
        time: String,
        incomplete: bool,
    },
    Summary {
        time: String,
        stats: &'a decoder::Stats,
        markers: u32,
        warnings: BTreeMap<String, u64>,
    },
}

impl<'a> Line<'a> {
    pub(crate) fn new(at: DateTime<Local>, decoded: &'a Decoded) -> Self {
        let time = stamp(at);
        match decoded {
            Decoded::Command {
                dir,
                id,
                header_len,
                message,
            } => Self::Command {
                time,
                dir: *dir,
                command_id: *id,
                header_len: *header_len,
                size: message.len(),
                data: BASE64_STANDARD.encode(message),
                withheld: false,
            },
            Decoded::Connection(event) => Self::Connection { time, event },
            Decoded::KeyError(message) => Self::KeyError { time, message },
            Decoded::LoginMissed => Self::LoginMissed { time },
            Decoded::Incomplete(incomplete) => Self::Incomplete {
                time,
                incomplete: *incomplete,
            },
        }
    }
}

pub struct Recorder<W: Write> {
    decoder: Decoder,
    out: W,
    markers: u32,
}

impl<W: Write> Recorder<W> {
    pub fn new(out: W, health: Health) -> Result<Self> {
        Ok(Self {
            decoder: Decoder::new(health)?,
            out,
            markers: 0,
        })
    }

    pub fn stats(&self) -> &decoder::Stats {
        &self.decoder.stats
    }

    pub fn packet(&mut self, at: DateTime<Local>, kind: &str, bytes: Vec<u8>) -> Result<()> {
        for decoded in self.decoder.packet(kind, bytes) {
            // Repeated for every packet, and a capture has a summary.
            if !matches!(decoded, Decoded::LoginMissed) {
                self.write(&Line::new(at, &decoded))?;
            }
        }
        Ok(())
    }

    pub fn marker(&mut self, at: DateTime<Local>, label: &str) -> Result<u32> {
        self.markers += 1;
        let n = self.markers;
        let time = stamp(at);
        self.write(&Line::Marker { time, n, label })?;
        self.flush()?;
        Ok(n)
    }

    pub fn finish(&mut self, at: DateTime<Local>) -> Result<()> {
        let line = Line::Summary {
            time: stamp(at),
            stats: &self.decoder.stats,
            markers: self.markers,
            warnings: self.decoder.warnings(),
        };
        write_line(&mut self.out, &line)?;
        self.flush()
    }

    pub fn flush(&mut self) -> Result<()> {
        self.out.flush().context("writing the capture")
    }

    fn write(&mut self, line: &Line) -> Result<()> {
        write_line(&mut self.out, line)
    }
}

fn write_line(out: &mut impl Write, line: &Line) -> Result<()> {
    serde_json::to_writer(&mut *out, line).context("writing the capture")?;
    out.write_all(b"\n").context("writing the capture")
}

fn stamp(at: DateTime<Local>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, false)
}
