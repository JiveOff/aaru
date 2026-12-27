//! When a play session starts and ends, from the packets and the game's process.

use std::time::{Duration, Instant};

/// The game sends packets constantly, even when idle. A single
/// "disconnected" is not enough: leaving the teapot sends one.
const GAME_CLOSED_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The game's process is there, without traffic yet.
    Opened,
    Closed,
}

#[derive(Default)]
pub struct Session {
    /// Last packet and session start, while the game is connected.
    current: Option<(Instant, i64)>,
    /// The process as last seen. `None` until it is seen once, and for good if
    /// the game runs under an unknown name: only packets count then.
    open: Option<bool>,
}

impl Session {
    /// Start of the session this packet belongs to, in Unix seconds. `None`
    /// when the game has closed: the server keeps sending for a moment.
    pub fn packet(&mut self, now: Instant, unix: i64) -> Option<i64> {
        if self.open == Some(false) {
            return None;
        }
        let since = self.current.map_or(unix, |(_, since)| since);
        self.current = Some((now, since));
        Some(since)
    }

    /// `open`: whether the process exists, if known. To be called regularly.
    pub fn check(&mut self, now: Instant, open: Option<bool>) -> Vec<Change> {
        let was_open = self.open == Some(true);
        match open {
            Some(true) => self.open = Some(true),
            Some(false) if was_open => {
                self.open = Some(false);
                self.current = None;
                return vec![Change::Closed];
            }
            _ => {}
        }

        let mut changes = Vec::new();
        let silent = self
            .current
            .is_some_and(|(seen, _)| now.duration_since(seen) >= GAME_CLOSED_AFTER);
        if silent {
            self.current = None;
            changes.push(Change::Closed);
        }
        let open = self.open == Some(true);
        if open && self.current.is_none() && (silent || !was_open) {
            changes.push(Change::Opened);
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_process() {
        let (mut session, now) = (Session::default(), Instant::now());
        assert_eq!(session.check(now, Some(false)), []);
        assert_eq!(session.check(now, Some(true)), [Change::Opened]);
        assert_eq!(session.check(now, Some(true)), []);
        assert_eq!(session.packet(now, 10), Some(10));
        assert_eq!(session.packet(now, 20), Some(10));
        // One failed look at the processes changes nothing.
        assert_eq!(session.check(now, None), []);
        assert_eq!(session.check(now, Some(false)), [Change::Closed]);
        // The server has not noticed yet.
        assert_eq!(session.packet(now, 30), None);
        assert_eq!(session.check(now, Some(false)), []);
        assert_eq!(session.check(now, Some(true)), [Change::Opened]);
        assert_eq!(session.packet(now, 40), Some(40));
    }

    #[test]
    fn silence_closes_the_session_but_not_the_game() {
        let (mut session, now) = (Session::default(), Instant::now());
        session.check(now, Some(true));
        session.packet(now, 10);
        let later = now + GAME_CLOSED_AFTER;
        let changes = session.check(later, Some(true));
        assert_eq!(changes, [Change::Closed, Change::Opened]);
        assert_eq!(session.packet(later, 50), Some(50));
    }

    #[test]
    fn packets_are_enough_under_an_unknown_name() {
        let (mut session, now) = (Session::default(), Instant::now());
        session.check(now, Some(false));
        assert_eq!(session.packet(now, 10), Some(10));
        assert_eq!(session.check(now, Some(false)), []);
        let changes = session.check(now + GAME_CLOSED_AFTER, Some(false));
        assert_eq!(changes, [Change::Closed]);
    }
}
