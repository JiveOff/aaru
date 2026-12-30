//! A game already connected when the capture starts. Synthetic frames only.

#![expect(clippy::unwrap_used, reason = "only a test")]

use std::thread;
use std::time::Duration;

use aaru_core::capture::decoder::{Decoded, Decoder, Direction, load_keys};
use aaru_core::capture::health::Health;
use etherparse::PacketBuilder;

const SERVER: u16 = 22101;
const GAME: u16 = 50000;

fn frame(from: u16, payload: &[u8]) -> Vec<u8> {
    let to = if from == SERVER { GAME } else { SERVER };
    let builder = PacketBuilder::ethernet2([1; 6], [2; 6])
        .ipv4([10, 0, 0, 1], [10, 0, 0, 2], 64)
        .udp(from, to);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, payload).unwrap();
    bytes
}

/// KCP "push" segment carrying a command, as in `crates/aaru-core/tests/recorder.rs`.
fn segment(from: u16, conversation: u32, sn: u32) -> Vec<u8> {
    acknowledging(from, conversation, sn, 0)
}

/// The same, from a side that has everything the other one sent before `una`.
fn acknowledging(from: u16, conversation: u32, sn: u32, una: u32) -> Vec<u8> {
    let key = load_keys().unwrap().into_values().max().unwrap();
    let mut command = vec![0x45, 0x67, 0, 111, 0, 0, 0, 0, 0, 2, 0x08, 0x01, 0x89, 0xab];
    for (i, b) in command.iter_mut().enumerate() {
        *b ^= key[i % key.len()];
    }
    let mut bytes = Vec::new();
    bytes.extend(conversation.to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend([81, 0]);
    bytes.extend(1024u16.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(sn.to_le_bytes());
    bytes.extend(una.to_le_bytes());
    bytes.extend((command.len() as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(command);
    frame(from, &bytes)
}

fn handshake() -> Vec<u8> {
    let mut payload = vec![0; 20];
    payload[3] = 0xff;
    frame(GAME, &payload)
}

fn kinds(decoder: &mut Decoder, bytes: Vec<u8>) -> Vec<&'static str> {
    let decoded = decoder.packet("ethernet", bytes);
    let kind = |decoded: &Decoded| match decoded {
        Decoded::Command { .. } => "command",
        Decoded::Connection(event) => event,
        Decoded::KeyError(_) => "key_error",
        Decoded::LoginMissed => "login_missed",
        Decoded::Incomplete(true) => "incomplete",
        Decoded::Incomplete(false) => "whole",
    };
    decoded.iter().map(kind).collect()
}

#[test]
fn a_session_joined_midway_is_reported_until_the_next_login() {
    let mut decoder = Decoder::new(Health::default()).unwrap();
    // Far into the session, then close to its start: nothing can be read.
    assert_eq!(
        kinds(&mut decoder, segment(GAME, 1, 5000)),
        ["login_missed"]
    );
    assert_eq!(kinds(&mut decoder, segment(GAME, 1, 7)), ["login_missed"]);

    assert_eq!(kinds(&mut decoder, handshake()), ["handshake_requested"]);
    // Out of order, but the login was seen: just wait.
    assert!(kinds(&mut decoder, segment(GAME, 2, 1)).is_empty());
    assert_eq!(
        kinds(&mut decoder, segment(GAME, 2, 0)),
        ["command", "command"]
    );
}

#[test]
fn a_login_seen_without_its_handshake_is_fine() {
    let mut decoder = Decoder::new(Health::default()).unwrap();
    assert_eq!(kinds(&mut decoder, segment(GAME, 1, 0)), ["command"]);
    assert!(kinds(&mut decoder, segment(GAME, 1, 2)).is_empty());
}

#[test]
fn a_server_still_sending_to_a_closed_game_is_not_a_missed_login() {
    let mut decoder = Decoder::new(Health::default()).unwrap();
    assert!(kinds(&mut decoder, segment(SERVER, 1, 5000)).is_empty());
    assert!(kinds(&mut decoder, segment(SERVER, 1, 5001)).is_empty());
    assert_eq!(
        kinds(&mut decoder, segment(GAME, 1, 3000)),
        ["login_missed"]
    );
}

#[test]
fn a_packet_the_capture_missed_does_not_stop_the_reading() {
    let mut decoder = Decoder::new(Health::default()).unwrap();
    kinds(&mut decoder, handshake());
    assert_eq!(kinds(&mut decoder, segment(SERVER, 2, 0)), ["command"]);
    // The server's second one never came.
    assert!(kinds(&mut decoder, segment(SERVER, 2, 2)).is_empty());
    assert_eq!(
        kinds(&mut decoder, acknowledging(GAME, 2, 0, 3)),
        ["command"]
    );
    thread::sleep(Duration::from_millis(2_100));
    let decoded = decoder.packet("ethernet", acknowledging(GAME, 2, 1, 3));
    let dirs = decoded.iter().map(|decoded| match decoded {
        Decoded::Command { dir, .. } => *dir,
        _ => panic!("only commands"),
    });
    let dirs: Vec<_> = dirs.collect();
    assert_eq!(dirs, [Direction::Sent, Direction::Received]);
    assert_eq!(kinds(&mut decoder, segment(SERVER, 2, 3)), ["command"]);
}
