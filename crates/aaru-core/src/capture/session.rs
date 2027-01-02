//! When a play session starts and ends, from the packets and the game's process.

#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use crate::capture::decoder::Decoded;

/// The game sends packets constantly, even when idle: never more than 5 s apart in
/// the captures. Beyond this, the player is most likely back on the login screen.
const QUIET_AFTER: Duration = Duration::from_secs(10);

/// When the server gives up on a game that says nothing.
const LEFT_AFTER: Duration = Duration::from_secs(30);

/// Leaving the teapot also disconnects, but connects again within 0.2 s.
const CUT_AFTER: Duration = Duration::from_secs(3);

/// One unreadable packet does not mean that the whole session is.
const LOST_AFTER: Duration = Duration::from_secs(15);

/// What a capture, or a recording being made, says of the game.
pub enum Event {
    /// The capture is running: the game can be started.
    Ready,
    /// The game is open but not connected: it was just opened, or the player went
    /// back to the login screen. The server may still send packets.
    Opened,
    Packet {
        /// Start of the play session, in Unix seconds.
        since: i64,
        decoded: Vec<Decoded>,
    },
    /// The game closed, or its session is over: `Opened` follows if it is still open.
    Closed,
    /// About once a second without packets.
    Tick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The game's process is there, but the game is not playing: it says nothing.
    Opened,
    Closed,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Game {
    #[default]
    Unknown,
    /// Never seen. The game may still run under an unknown name: only packets
    /// count then.
    NotFound,
    Open,
    Closed,
}

struct Current {
    /// Start, in Unix seconds.
    since: i64,
    /// Last packet from the game. Those of the server prove nothing: it keeps
    /// sending for 30 s after the player left.
    heard: Instant,
    /// The silence was reported.
    quiet: bool,
    /// A "disconnected" that the game has not followed up on.
    cut: Option<Instant>,
}

#[derive(Default)]
pub struct Session {
    /// While the game is connected.
    current: Option<Current>,
    game: Game,
    /// The game was seen opening and has not logged in yet: what still arrives
    /// is meant for the previous one.
    before_login: bool,
    /// First key error since something was last decrypted.
    unreadable: Option<Instant>,
}

impl Session {
    /// Start of the session this packet belongs to, in Unix seconds. `None`
    /// when it is a leftover: the server keeps sending for a while after the
    /// player leaves. Also leaves out key errors, unless they last.
    ///
    /// `sent`: whether the packet comes from the game.
    pub fn packet(
        &mut self,
        now: Instant,
        unix: i64,
        sent: bool,
        decoded: &mut Vec<Decoded>,
    ) -> Option<i64> {
        let login = |d: &Decoded| matches!(d, Decoded::Connection("handshake_requested"));
        if decoded.iter().any(login) {
            self.before_login = false;
        }
        if self.game == Game::Closed || self.before_login {
            return None;
        }

        let cut = decoded
            .iter()
            .any(|d| matches!(d, Decoded::Connection("disconnected")));
        let playing = sent && !cut;
        if self.current.is_none() && !playing {
            return None;
        }
        let current = self.current.get_or_insert(Current {
            since: unix,
            heard: now,
            quiet: false,
            cut: None,
        });
        if playing {
            current.heard = now;
            current.quiet = false;
            current.cut = None;
        } else if cut {
            current.cut.get_or_insert(now);
        }

        let quiet = current.quiet;
        decoded.retain(|decoded| match decoded {
            Decoded::KeyError(_) if quiet => false,
            Decoded::KeyError(_) => {
                let first = *self.unreadable.get_or_insert(now);
                now.duration_since(first) >= LOST_AFTER
            }
            decoded => {
                if login(decoded) || matches!(decoded, Decoded::Command { .. }) {
                    self.unreadable = None;
                }
                true
            }
        });
        Some(current.since)
    }

    /// `open`: whether the process exists, if known. To be called regularly.
    pub fn check(&mut self, now: Instant, open: Option<bool>) -> Vec<Change> {
        match (open, self.game) {
            (Some(true), Game::Open) => {}
            (Some(true), before) => {
                self.game = Game::Open;
                self.before_login = before != Game::Unknown;
                self.disconnect();
                return vec![Change::Opened];
            }
            (Some(false), Game::Open) => {
                self.game = Game::Closed;
                self.disconnect();
                return vec![Change::Closed];
            }
            (Some(false), Game::Unknown) => self.game = Game::NotFound,
            _ => {}
        }

        let Some(current) = &mut self.current else {
            return Vec::new();
        };
        let silence = now.duration_since(current.heard);
        let cut = current
            .cut
            .is_some_and(|at| now.duration_since(at) >= CUT_AFTER);
        if cut || silence >= LEFT_AFTER {
            self.disconnect();
            return if self.game == Game::Open {
                vec![Change::Closed, Change::Opened]
            } else {
                vec![Change::Closed]
            };
        }
        if silence >= QUIET_AFTER && !current.quiet && self.game == Game::Open {
            current.quiet = true;
            return vec![Change::Opened];
        }
        Vec::new()
    }

    fn disconnect(&mut self) {
        self.current = None;
        self.unreadable = None;
    }
}
