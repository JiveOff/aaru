//! Capture PktMon en lecture seule. Exige un terminal administrateur.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use pktmon::filter::{PktMonFilter, TransportProtocol};
use pktmon::{Capture, PacketPayload};

use crate::decoder::PORTS;

pub enum Captured {
    Started,
    /// Type annoncé par PktMon et octets de la trame.
    Packet(&'static str, Vec<u8>),
}

/// Bloque jusqu'à ce que `stop` passe à vrai.
pub fn run(stop: &AtomicBool, mut on_event: impl FnMut(Captured)) -> Result<()> {
    let mut capture =
        Capture::new().context("PktMon inaccessible : le terminal est-il administrateur ?")?;
    for port in PORTS {
        capture
            .add_filter(PktMonFilter {
                name: format!("Genshin UDP {port}"),
                transport_protocol: Some(TransportProtocol::UDP),
                port: port.into(),
                ..PktMonFilter::default()
            })
            .context("ajout du filtre PktMon")?;
    }
    capture.start().context("démarrage de la capture PktMon")?;
    on_event(Captured::Started);

    while !stop.load(Ordering::Relaxed) {
        match capture.next_packet_timeout(Duration::from_millis(200)) {
            Ok(packet) => {
                let (kind, bytes) = split(packet.payload);
                on_event(Captured::Packet(kind, bytes));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(anyhow!("PktMon a coupé la capture"));
            }
        }
    }
    capture.stop().context("arrêt de la capture PktMon")?;
    capture.unload().context("déchargement de PktMon")
}

fn split(payload: PacketPayload) -> (&'static str, Vec<u8>) {
    match payload {
        PacketPayload::Ethernet(b) => ("ethernet", b),
        PacketPayload::WiFi(b) => ("wifi", b),
        PacketPayload::IP(b) => ("ip", b),
        PacketPayload::UDP(b) => ("udp", b),
        PacketPayload::Unknown(b) => ("unknown", b),
        other => ("other", other.to_vec().clone()),
    }
}
