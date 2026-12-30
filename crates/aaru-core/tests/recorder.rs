//! Synthetic frames in the game's format: no data from a real session.

#![expect(clippy::unwrap_used, reason = "only a test")]

use aaru_core::capture::decoder::load_keys;
use aaru_core::capture::health::Health;
use aaru_core::capture::recorder::Recorder;
use base64::prelude::*;
use chrono::Local;
use etherparse::PacketBuilder;
use serde_json::Value;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;

const HEAD: [u8; 2] = [0x18, 0x07];
const MESSAGE: [u8; 4] = [0x08, 0x01, 0x10, 0x2a];

/// A made-up message, then the same one compressed as the game's server does. First
/// message of `small_messages.ontv.gz` in https://github.com/tawan475/irminsul (MIT).
const PLAIN: &str = "SibhRuJG50bkRulG8EbtRuhG8UbqRutG90aFR/tG/Ub/RpFH8kaXRwkAAAAAaAAAACi7AUBdDQA8CkZQj63iBFo4\
    8RHzEfMR9BH9EfYRgxL4EYESgxKFEvwR/RH+EY0SgBKhEqQSlRKEEoUSsBKHEp8SiRK8EosSpxItAHC/RRDJj42A\
    sO7UvDAgDngjGjKlLagtqS2oLaktry23LawtvS2uLa8txi29Lcwtzy20LcUtxy23LbgtzS26LdEt6i29LQ==";
const COMPRESSED: &str = "O4KHwSVc0b+8BzHkdk8gdxAsY42pIV43sR0v3p/UHkKtzXUGH//9wc+m8CSQYLmS15zAnCI+i9pXYm0CetZu/GMN\
    Lu3LwsV5TB4sA05jHF1mWrUu5MZpAbg+xT4ZT04gZTQxN3u11T77bwEOFKM4K4VOLKDaZT/LrzjkNAyMiQ8iepoK\
    NVyssjuc19RecDFWlBXX81ryTlbqdqqDjQseq6I0weWr60xRHRa1GR14uDhs95mAJJWpkA==";

fn frame(src: u16, dst: u16, payload: &[u8]) -> Vec<u8> {
    let builder = PacketBuilder::ethernet2([1; 6], [2; 6])
        .ipv4([10, 0, 0, 1], [10, 0, 0, 2], 64)
        .udp(src, dst);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, payload).unwrap();
    bytes
}

fn command(id: u16, key: &[u8]) -> Vec<u8> {
    command_with(id, &HEAD, &MESSAGE, key)
}

fn command_with(id: u16, head: &[u8], message: &[u8], key: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x45, 0x67];
    bytes.extend(id.to_be_bytes());
    bytes.extend((head.len() as u16).to_be_bytes());
    bytes.extend((message.len() as u32).to_be_bytes());
    bytes.extend(head);
    bytes.extend(message);
    bytes.extend([0x89, 0xab]);
    for (i, b) in bytes.iter_mut().enumerate() {
        *b ^= key[i % key.len()];
    }
    bytes
}

/// KCP "push" segment, with the two 4-byte fields specific to the game.
fn segment(sn: u32, content: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend(1234u32.to_le_bytes()); // conv
    bytes.extend([0; 4]); // added by the game
    bytes.extend([81, 0]); // cmd = push, frg
    bytes.extend(1024u16.to_le_bytes()); // wnd
    bytes.extend(0u32.to_le_bytes()); // ts
    bytes.extend(sn.to_le_bytes());
    bytes.extend(0u32.to_le_bytes()); // una
    bytes.extend((content.len() as u32).to_le_bytes());
    bytes.extend([0; 4]); // added by the game
    bytes.extend(content);
    bytes
}

fn record(frames: Vec<Vec<u8>>) -> Vec<Value> {
    let health = Health::default();
    let subscriber =
        tracing_subscriber::registry().with(health.clone().with_filter(LevelFilter::WARN));
    let mut out = Vec::new();
    tracing::subscriber::with_default(subscriber, || {
        let mut recorder = Recorder::new(&mut out, health).unwrap();
        for bytes in frames {
            recorder.packet(Local::now(), "ethernet", bytes).unwrap();
        }
        recorder.marker(Local::now(), "border").unwrap();
        recorder.finish(Local::now()).unwrap();
    });
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn any_key() -> Vec<u8> {
    load_keys().unwrap().into_values().next().unwrap()
}

#[test]
fn decrypts_and_strips_header_in_both_directions() {
    let key = any_key();
    let received = frame(22101, 50000, &segment(0, &command(111, &key)));
    let lines = record(vec![
        received.clone(),
        received, // PktMon sees the same frame at several layers
        frame(50000, 22101, &segment(0, &command(222, &key))),
    ]);

    let commands: Vec<_> = lines.iter().filter(|l| l["type"] == "command").collect();
    assert_eq!(commands.len(), 2, "{lines:#?}");
    for (line, (id, dir)) in commands.iter().zip([(111, "received"), (222, "sent")]) {
        assert_eq!(line["command_id"], id);
        assert_eq!(line["dir"], dir);
        assert_eq!(line["header_len"], 2);
        assert_eq!(line["size"], 4);
        let data = BASE64_STANDARD.decode(line["data"].as_str().unwrap());
        assert_eq!(data.unwrap(), MESSAGE);
    }
    let summary = lines.last().unwrap();
    assert_eq!(summary["stats"]["key_errors"], 0);
    assert_eq!(summary["markers"], 1);
}

#[test]
fn unknown_key_is_reported() {
    let lines = record(vec![frame(22102, 50000, &segment(0, &command(1, &[0; 4])))]);
    assert_eq!(lines[0]["type"], "key_error", "{lines:#?}");
    let message = lines[0]["message"].as_str().unwrap();
    assert!(message.starts_with("no dispatch key"), "{message}");
    assert_eq!(lines.last().unwrap()["stats"]["key_errors"], 1);
}

#[test]
fn compressed_messages_are_recorded_decompressed() {
    let plain = BASE64_STANDARD.decode(PLAIN).unwrap();
    let sent = BASE64_STANDARD.decode(COMPRESSED).unwrap();
    // Field 8 of the header: the length once decompressed, 193.
    let content = command_with(1, &[0x40, 0xc1, 0x01], &sent, &any_key());
    let lines = record(vec![frame(22101, 50000, &segment(0, &content))]);
    assert_eq!(lines[0]["size"], plain.len(), "{lines:#?}");
    assert_eq!(lines[0]["data"], PLAIN);
}

#[test]
fn a_login_without_a_session_key_keeps_failing() {
    let mut frames = vec![frame(22101, 50000, &segment(0, &command(1, &any_key())))];
    let unreadable = command(2, &[0x55; 4]);
    frames.extend((1..4).map(|sn| frame(22101, 50000, &segment(sn, &unreadable))));
    let lines = record(frames);
    assert_eq!(lines[0]["type"], "command", "{lines:#?}");
    // One for each packet: `Session` waits for the errors to last.
    assert_eq!(lines.last().unwrap()["stats"]["key_errors"], 3);
}

#[test]
fn bad_frames_do_not_stop_the_recording() {
    let lines = record(vec![
        vec![0; 5],                // not a frame
        frame(1, 2, &[0; 40]),     // wrong ports
        frame(22101, 50000, &[1]), // too short
    ]);
    let summary = lines.last().unwrap();
    let stats = &summary["stats"];
    assert_eq!(stats["ignored"]["ethernet"], 2);
    assert_eq!(stats["decoder_panics"], 0);
    assert_eq!(summary["markers"], 1);
}
