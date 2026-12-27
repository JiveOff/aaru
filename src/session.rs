//! When a play session starts and ends, from the packets and the game's process.

use std::time::{Duration, Instant};

use crate::decoder::Decoded;

/// The game sends packets constantly, even when idle. A single
/// "disconnected" is not enough: leaving the teapot sends one.
const GAME_CLOSED_AFTER: Duration = Duration::from_secs(30);
/// One unreadable packet does not mean that the whole session is.
const LOST_AFTER: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The game's process is there, without traffic yet.
    Opened,
    Closed,
}

/// The game's process.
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

#[derive(Default)]
pub struct Session {
    /// Last packet and session start, while the game is connected.
    current: Option<(Instant, i64)>,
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
    /// game closes. Also leaves out key errors, unless they last.
    pub fn packet(&mut self, now: Instant, unix: i64, decoded: &mut Vec<Decoded>) -> Option<i64> {
        let login = |d: &Decoded| matches!(d, Decoded::Connection("handshake_requested"));
        if decoded.iter().any(login) {
            self.before_login = false;
        }
        if self.game == Game::Closed || self.before_login {
            return None;
        }
        decoded.retain(|decoded| match decoded {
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
        let since = self.current.map_or(unix, |(_, since)| since);
        self.current = Some((now, since));
        Some(since)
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

        let silent = self
            .current
            .is_some_and(|(seen, _)| now.duration_since(seen) >= GAME_CLOSED_AFTER);
        if !silent {
            return Vec::new();
        }
        self.disconnect();
        if self.game == Game::Open {
            vec![Change::Closed, Change::Opened]
        } else {
            vec![Change::Closed]
        }
    }

    fn disconnect(&mut self) {
        self.current = None;
        self.unreadable = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::Direction;

    const LOGIN: Decoded = Decoded::Connection("handshake_requested");

    fn command() -> Decoded {
        Decoded::Command {
            dir: Direction::Received,
            id: 1,
            header_len: 0,
            message: Vec::new(),
        }
    }

    fn error() -> Decoded {
        Decoded::KeyError(String::new())
    }

    /// Session start, and whether the event is still there.
    fn packet(
        session: &mut Session,
        now: Instant,
        unix: i64,
        event: Decoded,
    ) -> (Option<i64>, bool) {
        let mut decoded = vec![event];
        let since = session.packet(now, unix, &mut decoded);
        (since, !decoded.is_empty())
    }

    #[test]
    fn follows_the_process() {
        let (mut session, now) = (Session::default(), Instant::now());
        assert_eq!(session.check(now, Some(false)), []);
        assert_eq!(session.check(now, Some(true)), [Change::Opened]);
        assert_eq!(session.check(now, Some(true)), []);
        assert_eq!(packet(&mut session, now, 10, LOGIN).0, Some(10));
        assert_eq!(packet(&mut session, now, 20, command()).0, Some(10));
        // One failed look at the processes changes nothing.
        assert_eq!(session.check(now, None), []);
        assert_eq!(session.check(now, Some(false)), [Change::Closed]);
    }

    /// The game closed and opened again while the application stays open.
    #[test]
    fn leftovers_of_the_previous_game_are_ignored() {
        let (mut session, now) = (Session::default(), Instant::now());
        session.check(now, Some(true));
        packet(&mut session, now, 10, LOGIN);
        session.check(now, Some(false));
        // The server has not noticed yet.
        assert_eq!(packet(&mut session, now, 20, command()).0, None);
        assert_eq!(session.check(now, Some(true)), [Change::Opened]);
        assert_eq!(packet(&mut session, now, 30, error()).0, None);
        assert_eq!(packet(&mut session, now, 30, command()).0, None);
        assert_eq!(packet(&mut session, now, 30, Decoded::LoginMissed).0, None);
        assert_eq!(packet(&mut session, now, 40, LOGIN).0, Some(40));
        assert_eq!(packet(&mut session, now, 50, command()).0, Some(40));
    }

    #[test]
    fn a_game_open_from_the_start_is_not_waited_for() {
        let (mut session, now) = (Session::default(), Instant::now());
        session.check(now, Some(true));
        let missed = packet(&mut session, now, 10, Decoded::LoginMissed);
        assert_eq!(missed, (Some(10), true));
    }

    #[test]
    fn silence_closes_the_session_but_not_the_game() {
        let (mut session, now) = (Session::default(), Instant::now());
        session.check(now, Some(true));
        packet(&mut session, now, 10, LOGIN);
        let later = now + GAME_CLOSED_AFTER;
        let changes = session.check(later, Some(true));
        assert_eq!(changes, [Change::Closed, Change::Opened]);
        assert_eq!(packet(&mut session, later, 50, command()).0, Some(50));
    }

    #[test]
    fn packets_are_enough_under_an_unknown_name() {
        let (mut session, now) = (Session::default(), Instant::now());
        session.check(now, Some(false));
        assert_eq!(packet(&mut session, now, 10, command()).0, Some(10));
        assert_eq!(session.check(now, Some(false)), []);
        let changes = session.check(now + GAME_CLOSED_AFTER, Some(false));
        assert_eq!(changes, [Change::Closed]);
    }

    #[test]
    fn only_lasting_key_errors_are_reported() {
        let (mut session, start) = (Session::default(), Instant::now());
        let mut reported = |after: u64, event| {
            let now = start + Duration::from_secs(after);
            packet(&mut session, now, 0, event).1
        };
        assert!(!reported(0, error()));
        assert!(!reported(14, error()));
        // Readable after all: start over.
        assert!(reported(14, command()));
        assert!(!reported(20, error()));
        assert!(!reported(34, error()));
        assert!(reported(35, error()));
        assert!(reported(36, LOGIN));
        assert!(!reported(37, error()));
    }
}
