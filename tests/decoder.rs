//! A game already connected when the capture starts. Synthetic frames only.

use aaru_core::decoder::{Decoded, Decoder, load_keys};
use aaru_core::health::Health;
use etherparse::PacketBuilder;

fn frame(payload: &[u8]) -> Vec<u8> {
    let builder = PacketBuilder::ethernet2([1; 6], [2; 6])
        .ipv4([10, 0, 0, 1], [10, 0, 0, 2], 64)
        .udp(22101, 50000);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, payload).unwrap();
    bytes
}

/// KCP "push" segment carrying a command, as in `tests/recorder.rs`.
fn segment(conversation: u32, sn: u32) -> Vec<u8> {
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
    bytes.extend(0u32.to_le_bytes());
    bytes.extend((command.len() as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(command);
    frame(&bytes)
}

fn handshake() -> Vec<u8> {
    let mut payload = vec![0; 20];
    payload[3] = 0xff;
    frame(&payload)
}

fn kinds(decoder: &mut Decoder, bytes: Vec<u8>) -> Vec<&'static str> {
    let decoded = decoder.packet("ethernet", bytes);
    let kind = |decoded: &Decoded| match decoded {
        Decoded::Command { .. } => "command",
        Decoded::Connection(event) => event,
        Decoded::KeyError(_) => "key_error",
        Decoded::LoginMissed => "login_missed",
    };
    decoded.iter().map(kind).collect()
}

#[test]
fn a_session_joined_midway_is_reported_until_the_next_login() {
    let mut decoder = Decoder::new(Health::default()).unwrap();
    // Far into the session, then close to its start: nothing can be read.
    assert_eq!(kinds(&mut decoder, segment(1, 5000)), ["login_missed"]);
    assert_eq!(kinds(&mut decoder, segment(1, 7)), ["login_missed"]);

    assert_eq!(kinds(&mut decoder, handshake()), ["handshake_requested"]);
    // Out of order, but the login was seen: just wait.
    assert!(kinds(&mut decoder, segment(2, 1)).is_empty());
    assert_eq!(kinds(&mut decoder, segment(2, 0)), ["command", "command"]);
}

#[test]
fn a_login_seen_without_its_handshake_is_fine() {
    let mut decoder = Decoder::new(Health::default()).unwrap();
    assert_eq!(kinds(&mut decoder, segment(1, 0)), ["command"]);
    assert!(kinds(&mut decoder, segment(1, 2)).is_empty());
}
