use super::*;
use crate::capture::decoder::Direction;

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

const CUT: Decoded = Decoded::Connection("disconnected");

/// From the game: session start, and whether the event is still there.
fn packet(session: &mut Session, now: Instant, unix: i64, event: Decoded) -> (Option<i64>, bool) {
    let mut decoded = vec![event];
    let since = session.packet(now, unix, true, &mut decoded);
    (since, !decoded.is_empty())
}

/// The same, from the server.
fn received(session: &mut Session, now: Instant, unix: i64, event: Decoded) -> (Option<i64>, bool) {
    let mut decoded = vec![event];
    let since = session.packet(now, unix, false, &mut decoded);
    (since, !decoded.is_empty())
}

fn after(start: Instant, seconds: u64) -> Instant {
    start + Duration::from_secs(seconds)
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
    let later = now + LEFT_AFTER;
    let changes = session.check(later, Some(true));
    assert_eq!(changes, [Change::Closed, Change::Opened]);
    assert_eq!(session.check(later, Some(true)), []);
    assert_eq!(packet(&mut session, later, 50, command()).0, Some(50));
}

/// As in the captures: the game goes silent, the server keeps sending for 30 s,
/// then disconnects.
#[test]
fn going_back_to_the_login_screen() {
    let (mut session, now) = (Session::default(), Instant::now());
    session.check(now, Some(true));
    packet(&mut session, now, 10, LOGIN);
    let mut changes = Vec::new();
    for second in 1..30 {
        let at = after(now, second);
        assert_eq!(received(&mut session, at, 20, command()).0, Some(10));
        for change in session.check(at, Some(true)) {
            changes.push((second, change));
        }
    }
    assert_eq!(changes, [(10, Change::Opened)]);
    // What the server still sends cannot be called unreadable.
    assert!(!received(&mut session, after(now, 29), 20, error()).1);
    received(&mut session, after(now, 30), 40, CUT);
    let changes = session.check(after(now, 30), Some(true));
    assert_eq!(changes, [Change::Closed, Change::Opened]);

    let late = after(now, 31);
    assert_eq!(received(&mut session, late, 41, command()).0, None);
    assert_eq!(received(&mut session, late, 41, CUT).0, None);
    assert_eq!(packet(&mut session, late, 41, CUT).0, None);
    assert_eq!(packet(&mut session, late, 50, LOGIN).0, Some(50));
}

#[test]
fn a_game_that_froze_goes_on_with_its_session() {
    let (mut session, now) = (Session::default(), Instant::now());
    session.check(now, Some(true));
    packet(&mut session, now, 10, LOGIN);
    let at = after(now, 12);
    assert_eq!(session.check(at, Some(true)), [Change::Opened]);
    assert_eq!(packet(&mut session, at, 22, command()).0, Some(10));
    assert_eq!(session.check(after(at, 9), Some(true)), []);
    let at = after(at, 10);
    assert_eq!(session.check(at, Some(true)), [Change::Opened]);
}

#[test]
fn a_disconnection_counts_unless_the_game_connects_again() {
    let (mut session, now) = (Session::default(), Instant::now());
    session.check(now, Some(true));
    packet(&mut session, now, 10, LOGIN);
    // Leaving the teapot.
    received(&mut session, now, 20, CUT);
    assert_eq!(packet(&mut session, now, 20, LOGIN).0, Some(10));
    assert_eq!(session.check(after(now, 5), Some(true)), []);

    let at = after(now, 5);
    packet(&mut session, at, 25, CUT);
    assert_eq!(session.check(after(at, 2), Some(true)), []);
    let changes = session.check(after(at, 3), Some(true));
    assert_eq!(changes, [Change::Closed, Change::Opened]);
}

#[test]
fn packets_are_enough_under_an_unknown_name() {
    let (mut session, now) = (Session::default(), Instant::now());
    session.check(now, Some(false));
    assert_eq!(packet(&mut session, now, 10, command()).0, Some(10));
    assert_eq!(session.check(now, Some(false)), []);
    let changes = session.check(now + LEFT_AFTER, Some(false));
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
