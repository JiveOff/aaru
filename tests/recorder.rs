//! Trames synthétiques au format du jeu : aucune donnée de vraie session.

use aaru_core::decoder::load_keys;
use aaru_core::health::Health;
use aaru_core::recorder::Recorder;
use base64::prelude::*;
use chrono::Local;
use etherparse::PacketBuilder;
use serde_json::Value;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;

const HEAD: [u8; 2] = [0x18, 0x07];
const MESSAGE: [u8; 4] = [0x08, 0x01, 0x10, 0x2a];

fn frame(src: u16, dst: u16, payload: &[u8]) -> Vec<u8> {
    let builder = PacketBuilder::ethernet2([1; 6], [2; 6])
        .ipv4([10, 0, 0, 1], [10, 0, 0, 2], 64)
        .udp(src, dst);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, payload).unwrap();
    bytes
}

fn command(id: u16, key: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x45, 0x67];
    bytes.extend(id.to_be_bytes());
    bytes.extend((HEAD.len() as u16).to_be_bytes());
    bytes.extend((MESSAGE.len() as u32).to_be_bytes());
    bytes.extend(HEAD);
    bytes.extend(MESSAGE);
    bytes.extend([0x89, 0xab]);
    for (i, b) in bytes.iter_mut().enumerate() {
        *b ^= key[i % key.len()];
    }
    bytes
}

/// Segment KCP « push », avec les deux champs de 4 octets propres au jeu.
fn segment(sn: u32, content: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend(1234u32.to_le_bytes()); // conv
    bytes.extend([0; 4]); // ajout du jeu
    bytes.extend([81, 0]); // cmd = push, frg
    bytes.extend(1024u16.to_le_bytes()); // wnd
    bytes.extend(0u32.to_le_bytes()); // ts
    bytes.extend(sn.to_le_bytes());
    bytes.extend(0u32.to_le_bytes()); // una
    bytes.extend((content.len() as u32).to_le_bytes());
    bytes.extend([0; 4]); // ajout du jeu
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
        recorder.marker(Local::now(), "frontière").unwrap();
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
        received, // PktMon voit la même trame à plusieurs niveaux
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
    assert_eq!(lines[0]["message"], "No dispatch key found");
    assert_eq!(lines.last().unwrap()["stats"]["key_errors"], 1);
}

#[test]
fn bad_frames_do_not_stop_the_recording() {
    let lines = record(vec![
        vec![0; 5],                // pas une trame
        frame(1, 2, &[0; 40]),     // mauvais ports
        frame(22101, 50000, &[1]), // trop court : fait paniquer le décodeur
    ]);
    let summary = lines.last().unwrap();
    let stats = &summary["stats"];
    assert_eq!(stats["ignored"]["ethernet"], 2);
    assert_eq!(stats["decoder_panics"], 1);
    assert_eq!(summary["markers"], 1);
}
