//! Read-only PktMon capture. Requires an administrator terminal.

use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use pktmon::filter::{PktMonFilter, TransportProtocol};
use pktmon::{Capture, PacketPayload};
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::w;

use crate::capture::decoder::PORTS;

pub enum Captured {
    Started,
    /// Type reported by PktMon and the bytes of the frame.
    Packet(&'static str, Vec<u8>),
}

/// Blocks until `stop` becomes true.
pub fn run(stop: &AtomicBool, mut on_event: impl FnMut(Captured)) -> Result<()> {
    load_pktmon();
    let mut capture =
        Capture::new().context("PktMon is unavailable: is this running as administrator?")?;
    for port in PORTS {
        capture
            .add_filter(PktMonFilter {
                name: format!("Genshin UDP {port}"),
                transport_protocol: Some(TransportProtocol::UDP),
                port: port.into(),
                ..PktMonFilter::default()
            })
            .context("adding the PktMon filter")?;
    }
    capture.start().context("starting the PktMon capture")?;
    on_event(Captured::Started);

    while !stop.load(Ordering::Relaxed) {
        match capture.next_packet_timeout(Duration::from_millis(200)) {
            Ok(packet) => {
                let (kind, bytes) = split(packet.payload);
                on_event(Captured::Packet(kind, bytes));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(anyhow!("PktMon stopped the capture"));
            }
        }
    }
    capture.stop().context("stopping the PktMon capture")?;
    capture.unload().context("unloading PktMon")
}

/// From the folder of Windows only. The `pktmon` crate asks for it by its name alone, and
/// then gets the one already loaded.
fn load_pktmon() {
    // SAFETY: a plain system call, with a constant name. If it fails, so does the capture,
    // which says why.
    unsafe {
        LoadLibraryExW(
            w!("PktMonApi.dll"),
            ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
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
