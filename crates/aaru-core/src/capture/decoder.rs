//! Network frames -> decrypted game commands.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use anyhow::Result;
use auto_artifactarium::{ConnectionPacket, GameCommand, GamePacket, GameSniffer, PacketDirection};
use base64::prelude::*;
use etherparse::{SlicedPacket, TransportSlice};
use serde::{Deserialize, Serialize};

use crate::capture::health::Health;

pub const PORTS: [u16; 2] = [22101, 22102];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Sent,
    Received,
}

pub enum Decoded {
    Command {
        dir: Direction,
        id: u16,
        header_len: u16,
        /// Without the `PacketHead` header.
        message: Vec<u8>,
    },
    Connection(&'static str),
    KeyError(String),
    /// The game sent data, but its login was not seen: it cannot be decrypted. The
    /// library says nothing about it, as it waits for the first segments.
    LoginMissed,
    /// The server's largest messages can no longer be read, because the capture missed a part
    /// of what came before: teams, places and many others are among them. `false`: a new
    /// connection can be read again. Only said when it changes.
    Incomplete(bool),
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub packets: u64,
    pub commands: u64,
    pub key_errors: u64,
    pub decoder_panics: u64,
    /// Frames received but unreadable, by the type PktMon reports.
    pub ignored: BTreeMap<String, u64>,
}

pub struct Decoder {
    sniffer: GameSniffer,
    health: Health,
    /// A login was seen, so silence only means that data is on its way.
    followed: bool,
    /// Last key error, while nothing could be decrypted since.
    stuck: Option<String>,
    /// What [`Decoded::Incomplete`] last said.
    incomplete: bool,
    pub stats: Stats,
}

impl Decoder {
    pub fn new(health: Health) -> Result<Self> {
        Ok(Self {
            sniffer: GameSniffer::new().set_initial_keys(load_keys()?),
            health,
            followed: false,
            stuck: None,
            incomplete: false,
            stats: Stats::default(),
        })
    }

    pub fn packet(&mut self, kind: &str, bytes: Vec<u8>) -> Vec<Decoded> {
        self.stats.packets += 1;
        let Some(dir) = direction(&bytes) else {
            *self.stats.ignored.entry(kind.to_owned()).or_default() += 1;
            return Vec::new();
        };

        let mut out = Vec::new();
        let mut segment = false;
        // The decoder indexes without checking sizes: a truncated frame must not
        // interrupt the capture.
        match catch_unwind(AssertUnwindSafe(|| self.sniffer.receive_packet(bytes))) {
            Ok(Some(GamePacket::Commands(commands))) => {
                self.stats.commands += commands.len() as u64;
                if !commands.is_empty() {
                    self.followed = true;
                    self.stuck = None;
                }
                segment = true;
                out.extend(commands.into_iter().map(|c| command(dir, c)));
            }
            Ok(Some(GamePacket::Connection(event))) => match event {
                ConnectionPacket::HandshakeRequested => {
                    self.followed = true;
                    self.stuck = None;
                    out.push(Decoded::Connection("handshake_requested"));
                }
                ConnectionPacket::HandshakeEstablished => {
                    out.push(Decoded::Connection("handshake_established"));
                }
                ConnectionPacket::Disconnected => out.push(Decoded::Connection("disconnected")),
                ConnectionPacket::SegmentData(..) => segment = true,
            },
            Ok(None) => {}
            Err(_) => self.stats.decoder_panics += 1,
        }
        let late = self.sniffer.take_late();
        self.stats.commands += late.len() as u64;
        out.extend(late.into_iter().map(|(dir, c)| match dir {
            PacketDirection::Sent => command(Direction::Sent, c),
            PacketDirection::Received => command(Direction::Received, c),
        }));
        let incomplete = self.sniffer.stream_lost();
        if incomplete != self.incomplete {
            self.incomplete = incomplete;
            out.push(Decoded::Incomplete(incomplete));
        }

        if let Some(message) = self.health.take_key_errors().pop() {
            self.stuck = Some(message);
        }
        if segment && let Some(message) = &self.stuck {
            self.stats.key_errors += 1;
            out.push(Decoded::KeyError(message.clone()));
        }
        // Only the game proves that it is running: the server keeps sending for a
        // while after it closes.
        if segment && dir == Direction::Sent && !self.followed {
            out.push(Decoded::LoginMissed);
        }
        out
    }

    pub fn warnings(&self) -> BTreeMap<String, u64> {
        self.health.counts()
    }
}

fn command(dir: Direction, command: GameCommand) -> Decoded {
    Decoded::Command {
        dir,
        id: command.command_id,
        header_len: command.header_len,
        message: command.proto_data,
    }
}

/// `GamePacket::Commands` does not give the direction: read it from the UDP ports.
pub(crate) fn direction(frame: &[u8]) -> Option<Direction> {
    let packet = SlicedPacket::from_ethernet(frame).ok()?;
    let Some(TransportSlice::Udp(udp)) = packet.transport else {
        return None;
    };
    if PORTS.contains(&udp.source_port()) {
        Some(Direction::Received)
    } else if PORTS.contains(&udp.destination_port()) {
        Some(Direction::Sent)
    } else {
        None
    }
}

pub fn load_keys() -> Result<HashMap<u16, Vec<u8>>> {
    let keys: HashMap<u16, String> =
        serde_json::from_str(include_str!("../../../../keys/gi.json"))?;
    keys.into_iter()
        .map(|(version, key)| Ok((version, BASE64_STANDARD.decode(key)?)))
        .collect()
}
