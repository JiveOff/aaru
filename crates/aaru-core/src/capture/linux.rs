//! Read-only capture on Linux: a packet socket, which receives a copy of what goes
//! through every network interface, VPN tunnels included, without the libpcap library.
//!
//! Opening it needs the right `cap_net_raw`, given to the file once with `setcap`. The
//! socket is all that this right is for: it is given up as soon as it is open.

use std::io::{ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use rustix::process::{DumpableBehavior, geteuid, set_dumpable_behavior};
use rustix::thread::{CapabilitySet, CapabilitySets, set_capabilities};
use socket2::{Domain, Protocol, SockFilter, Socket, Type};

use crate::capture::decoder::PORTS;

/// `ETH_P_ALL`: with a single protocol, the kernel leaves out what this computer sends.
const EVERYTHING: u16 = 3;
/// The account's data comes all at once at login. The kernel may give less.
const BUFFER: usize = 8 * 1024 * 1024;
const LARGEST: usize = 65_536;
const LOOK_AT_STOP: Duration = Duration::from_millis(200);

pub enum Captured {
    Started,
    /// Kind and bytes of the frame.
    Packet(&'static str, Vec<u8>),
}

/// Opened by `prepare`, waiting for `run`.
static READY: Mutex<Option<Result<Socket>>> = Mutex::new(None);

/// Opens the socket, then gives up the right to open others. Rights belong to a thread:
/// call this first in the program, before it has several.
pub fn prepare() {
    let socket = open();
    *READY.lock().unwrap_or_else(PoisonError::into_inner) = Some(socket);
    if !geteuid().is_root() {
        let none = CapabilitySets {
            effective: CapabilitySet::empty(),
            permitted: CapabilitySet::empty(),
            inheritable: CapabilitySet::empty(),
        };
        // Linux hides a program with rights from the others. The desktop has to see this
        // one, for its file dialogs and links.
        if set_capabilities(None, none).is_ok() {
            let _ = set_dumpable_behavior(DumpableBehavior::Dumpable);
        }
    }
}

/// Blocks until `stop` becomes true.
pub fn run(stop: &AtomicBool, mut on_event: impl FnMut(Captured)) -> Result<()> {
    let ready = READY.lock().unwrap_or_else(PoisonError::into_inner).take();
    let mut socket = ready.unwrap_or_else(open)?;
    on_event(Captured::Started);
    let mut packet = vec![0; LARGEST];
    while !stop.load(Ordering::Relaxed) {
        match socket.read(&mut packet) {
            Ok(size) => {
                if let Some(frame) = frame(&packet[..size]) {
                    on_event(Captured::Packet("ip", frame));
                }
            }
            Err(e) => match e.kind() {
                ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted => {}
                // An interface went away: the others go on.
                ErrorKind::NetworkDown => {}
                _ => return Err(e).context("the capture stopped"),
            },
        }
    }
    Ok(())
}

fn open() -> Result<Socket> {
    // Without the header of the interface: they all give bare IP packets.
    let protocol = Protocol::from(i32::from(EVERYTHING.to_be()));
    let socket = match Socket::new(Domain::PACKET, Type::DGRAM, Some(protocol)) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => bail!(missing_right()),
        socket => socket.context("opening the capture")?,
    };
    socket
        .attach_filter(&filter(PORTS))
        .context("filtering the capture")?;
    lock_filter(&socket).context("locking the filter")?;
    let _ = socket.set_recv_buffer_size(BUFFER);
    socket.set_read_timeout(Some(LOOK_AT_STOP))?;
    // Between its opening and its filter, the socket took everything.
    socket.set_nonblocking(true)?;
    let mut before = [0; 1];
    while (&socket).read(&mut before).is_ok() {}
    socket.set_nonblocking(false)?;
    Ok(socket)
}

/// From then on, the kernel refuses to change or remove the filter of this socket.
fn lock_filter(socket: &Socket) -> std::io::Result<()> {
    let on: libc::c_int = 1;
    // SAFETY: the socket is open, and `on` outlives the call, which is given its size.
    let done = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_LOCK_FILTER,
            (&raw const on).cast(),
            size_of_val(&on) as libc::socklen_t,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn missing_right() -> anyhow::Error {
    let program = std::env::current_exe();
    anyhow!(
        "Aaru may not read the network yet. In a terminal: {}",
        program
            .as_deref()
            .map_or_else(|_| "sudo setcap cap_net_raw=ep aaru".into(), command)
    )
}

/// What gives a program the right to capture.
fn command(program: &Path) -> String {
    let quoted = program.display().to_string().replace('\'', r"'\''");
    format!("sudo setcap cap_net_raw=ep '{quoted}'")
}

/// The decoder reads Ethernet frames: gives the packet an empty header of this kind.
/// `None` if it is not an IP packet.
fn frame(packet: &[u8]) -> Option<Vec<u8>> {
    let kind = match packet.first()? >> 4 {
        4 => [0x08, 0x00],
        6 => [0x86, 0xdd],
        _ => return None,
    };
    let mut frame = Vec::with_capacity(14 + packet.len());
    frame.extend([0; 12]);
    frame.extend(kind);
    frame.extend(packet);
    Some(frame)
}

/// The program run by the kernel to only copy the game's packets: UDP, from or to one of
/// these ports. Same as `udp and (port A or port B)` for libpcap, on bare IP packets.
fn filter([a, b]: [u16; 2]) -> [SockFilter; 25] {
    // Instructions of the "classic BPF" of Linux.
    const BYTE: u16 = 0x30;
    const HALF: u16 = 0x28;
    const HALF_AFTER_HEADER: u16 = 0x48;
    const HEADER_LENGTH: u16 = 0xb1;
    const AND: u16 = 0x54;
    const IF_EQUAL: u16 = 0x15;
    const IF_ANY_BIT: u16 = 0x45;
    const RETURN: u16 = 0x06;
    const V6: u8 = 14;
    const REFUSE: u8 = 23;
    const ACCEPT: u8 = 24;
    const UDP: u32 = 17;

    let (a, b) = (u32::from(a), u32::from(b));
    let step = |code, value| SockFilter::new(code, 0, 0, value);
    // From line `at`: to line `yes` or `no`. The kernel counts from the next line.
    let test = |at: u8, code, value, yes: u8, no: u8| {
        SockFilter::new(code, yes - at - 1, no - at - 1, value)
    };
    [
        step(BYTE, 0),
        step(AND, 0xf0),
        test(2, IF_EQUAL, 0x40, 3, V6),
        // IPv4: UDP, and not the rest of a packet sent in pieces, which has no port.
        step(BYTE, 9),
        test(4, IF_EQUAL, UDP, 5, REFUSE),
        step(HALF, 6),
        test(6, IF_ANY_BIT, 0x1fff, REFUSE, 7),
        step(HEADER_LENGTH, 0),
        step(HALF_AFTER_HEADER, 0),
        test(9, IF_EQUAL, a, ACCEPT, 10),
        test(10, IF_EQUAL, b, ACCEPT, 11),
        step(HALF_AFTER_HEADER, 2),
        test(12, IF_EQUAL, a, ACCEPT, 13),
        test(13, IF_EQUAL, b, ACCEPT, REFUSE),
        // IPv6.
        test(V6, IF_EQUAL, 0x60, 15, REFUSE),
        step(BYTE, 6),
        test(16, IF_EQUAL, UDP, 17, REFUSE),
        step(HALF, 40),
        test(18, IF_EQUAL, a, ACCEPT, 19),
        test(19, IF_EQUAL, b, ACCEPT, 20),
        step(HALF, 42),
        test(21, IF_EQUAL, a, ACCEPT, 22),
        test(22, IF_EQUAL, b, ACCEPT, REFUSE),
        step(RETURN, 0),
        step(RETURN, u32::MAX),
    ]
}

#[cfg(test)]
mod tests {
    use std::net::UdpSocket;
    use std::os::unix::net::UnixDatagram;

    use etherparse::PacketBuilder;

    use super::*;
    use crate::capture::decoder::{Direction, direction};

    fn udp(from: u16, to: u16) -> Vec<u8> {
        let mut bytes = Vec::new();
        PacketBuilder::ipv4([10, 0, 0, 1], [10, 0, 0, 2], 64)
            .udp(from, to)
            .write(&mut bytes, &[7; 30])
            .unwrap();
        bytes
    }

    fn udp_v6(from: u16, to: u16) -> Vec<u8> {
        let mut bytes = Vec::new();
        PacketBuilder::ipv6([1; 16], [2; 16], 64)
            .udp(from, to)
            .write(&mut bytes, &[7; 30])
            .unwrap();
        bytes
    }

    /// The kernel runs a filter on any kind of socket: this one needs no right.
    fn passes(packet: &[u8]) -> bool {
        let (sender, receiver) = UnixDatagram::pair().unwrap();
        let receiver = Socket::from(std::os::fd::OwnedFd::from(receiver));
        receiver.attach_filter(&filter(PORTS)).unwrap();
        receiver.set_nonblocking(true).unwrap();
        // A refused packet is an error for the sender of this kind of socket.
        let _ = sender.send(packet);
        (&receiver).read(&mut [0; LARGEST]).is_ok()
    }

    #[test]
    fn only_lets_the_game_through() {
        for port in PORTS {
            assert!(passes(&udp(port, 50000)));
            assert!(passes(&udp(50000, port)));
            assert!(passes(&udp_v6(port, 50000)));
            assert!(passes(&udp_v6(50000, port)));
        }
        assert!(!passes(&udp(443, 50000)));
        assert!(!passes(&udp_v6(50000, 22103)));
        assert!(!passes(&[]));
        assert!(!passes(&[0x45]));

        let mut tcp = udp(22101, 50000);
        tcp[9] = 6;
        assert!(!passes(&tcp));
        let mut rest = udp(22101, 50000);
        rest[7] = 1;
        assert!(!passes(&rest));
        // A longer header moves the ports.
        let mut options = udp(22101, 50000);
        options[0] = 0x46;
        options.splice(20..20, [0; 4]);
        assert!(passes(&options));
    }

    #[test]
    fn a_locked_filter_stays() {
        let (_sender, receiver) = UnixDatagram::pair().unwrap();
        let receiver = Socket::from(std::os::fd::OwnedFd::from(receiver));
        receiver.attach_filter(&filter(PORTS)).unwrap();
        lock_filter(&receiver).unwrap();
        assert!(receiver.detach_filter().is_err());
        assert!(receiver.attach_filter(&filter(PORTS)).is_err());
    }

    #[test]
    fn the_decoder_reads_what_the_socket_gives() {
        for packet in [udp(22101, 50000), udp_v6(22101, 50000)] {
            let frame = frame(&packet).unwrap();
            assert_eq!(direction(&frame), Some(Direction::Received));
        }
        assert!(frame(&[]).is_none());
        assert!(frame(&[0x10; 40]).is_none());
    }

    #[test]
    fn a_strange_folder_stays_in_the_command() {
        assert_eq!(
            command(Path::new("/home/a b/it's/aaru")),
            r"sudo setcap cap_net_raw=ep '/home/a b/it'\''s/aaru'"
        );
    }

    /// Needs the right to capture: `cargo test --lib capture -- --ignored` as root.
    #[test]
    #[ignore = "needs the right to capture"]
    fn captures_and_stops_on_a_silent_network() {
        let stop = AtomicBool::new(false);
        let mut seen = 0;
        std::thread::scope(|scope| {
            run(&stop, |event| match event {
                Captured::Started => {
                    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
                    socket.send_to(&[1; 40], ("127.0.0.1", 22101)).unwrap();
                    socket.send_to(&[1; 40], ("127.0.0.1", 22103)).unwrap();
                    scope.spawn(|| {
                        std::thread::sleep(Duration::from_secs(1));
                        stop.store(true, Ordering::Relaxed);
                    });
                }
                Captured::Packet(_, frame) => {
                    assert_eq!(direction(&frame), Some(Direction::Sent));
                    seen += 1;
                }
            })
            .unwrap();
        });
        assert!(seen > 0);
    }
}
