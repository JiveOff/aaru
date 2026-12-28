//! WebSocket server for tools on this computer, see `docs/websocket.md`.
//!
//! Any web page can try to reach a local port, so every connection must give the
//! key. Clients only listen: what they send is ignored.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use chrono::Local;
use serde_json::json;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tungstenite::http::{HeaderValue, StatusCode};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, Utf8Bytes, WebSocket};

use crate::decoder::Decoded;
use crate::protobuf;
use crate::protocol::{self, Command};
use crate::recorder::Line;

/// Goes up when an existing message is removed or changes meaning.
const API: u32 = 1;
/// Whether this build can give the game's packets at all. Otherwise only messages
/// made field by field go out.
pub const DEBUG: bool = cfg!(feature = "debug");
/// Subprotocols a client may ask for when it connects.
const JSON: &str = "aaru.json";
const PROTOBUF: &str = "aaru.protobuf";
const MAX_CONNECTIONS: usize = 32;
/// Messages waiting for a client; beyond that, it is disconnected.
const MAX_WAITING: usize = 4096;
/// Largest message accepted from a client, in bytes.
const MAX_RECEIVED: usize = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
/// How often a client that receives nothing is checked for a goodbye.
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// What gives access to the server: 128 random bits, in hexadecimal.
pub fn new_key() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn address(port: u16, key: &str) -> String {
    format!("ws://{}:{port}/?key={key}", Ipv4Addr::LOCALHOST)
}

pub struct Server {
    address: SocketAddr,
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

struct Shared {
    key: String,
    /// Whether clients may ask for the game's packets.
    packets: bool,
    stop: AtomicBool,
    connections: AtomicUsize,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    clients: Vec<Client>,
    /// Last message of each type, for clients that arrive later.
    last: BTreeMap<&'static str, Utf8Bytes>,
}

struct Client {
    packets: bool,
    protobuf: bool,
    waiting: SyncSender<Message>,
}

impl Server {
    /// Port 0 takes any free one. Only this computer can connect.
    pub fn start(port: u16, key: &str, packets: bool) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .with_context(|| format!("cannot open port {port}"))?;
        let shared = Arc::new(Shared {
            key: key.to_owned(),
            packets: packets && DEBUG,
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            state: Mutex::default(),
        });
        let address = listener.local_addr()?;
        let thread = {
            let shared = shared.clone();
            thread::spawn(move || accept(&listener, &shared))
        };
        Ok(Self {
            address,
            shared,
            thread: Mutex::new(Some(thread)),
        })
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// Sends a message to everyone, and to those who connect later until the next
    /// one of this type. Nothing is sent if it has not changed.
    pub fn publish(&self, kind: &'static str, message: String) {
        let message = Utf8Bytes::from(message);
        let mut state = self.shared.state();
        if state.last.get(kind) != Some(&message) {
            state.last.insert(kind, message.clone());
            let text = Message::Text(message.clone());
            state.send(&text, |client| !client.protobuf);
            if state.clients.iter().any(|client| client.protobuf)
                && let Some(binary) = binary(&message)
            {
                state.send(&binary, |client| client.protobuf);
            }
        }
    }

    /// Sends a line about a packet to those who asked for them.
    fn packet(&self, line: impl FnOnce() -> Option<String>) {
        let mut state = self.shared.state();
        if state.clients.iter().any(|c| c.packets)
            && let Some(line) = line()
        {
            state.send(&Message::text(line), |client| client.packets);
        }
    }

    /// Disconnects everyone and frees the port.
    pub fn stop(&self) {
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(thread) = thread {
            self.shared.stop.store(true, Ordering::Relaxed);
            self.shared.state().clients.clear();
            // Wakes up the thread, which waits for a connection.
            if TcpStream::connect(self.address).is_ok() {
                let _ = thread.join();
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    /// A client that left, or does not keep up, is dropped.
    fn send(&mut self, message: &Message, to: impl Fn(&Client) -> bool) {
        self.clients
            .retain(|client| !to(client) || client.waiting.try_send(message.clone()).is_ok());
    }
}

/// `None` for a message that `docs/aaru.proto` does not describe.
fn binary(message: &str) -> Option<Message> {
    // Lenient: a forgotten field is better than no message.
    match protobuf::encode(message, false) {
        Ok(bytes) => Some(Message::binary(bytes)),
        Err(e) => {
            tracing::warn!("message not sent in protobuf: {e:#}");
            None
        }
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(stream) = stream else {
            // Out of handles, for example: do not spin.
            thread::sleep(LOOK_EVERY);
            continue;
        };
        if shared.connections.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            continue;
        }
        shared.connections.fetch_add(1, Ordering::Relaxed);
        let shared = shared.clone();
        thread::spawn(move || {
            // An error only means that this client is gone.
            let _ = client(stream, &shared);
            shared.connections.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

fn client(stream: TcpStream, shared: &Shared) -> Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_nodelay(true)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_RECEIVED))
        .max_frame_size(Some(MAX_RECEIVED));
    let mut packets = false;
    let mut protobuf = false;
    #[allow(clippy::result_large_err)] // The type tungstenite wants.
    let check = |request: &Request, mut response: Response| {
        let query = request.uri().query().unwrap_or_default();
        let value = |name| {
            let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
            pairs.find(|(n, _)| *n == name).map(|(_, value)| value)
        };
        if value("key") != Some(&shared.key) {
            let mut refusal = ErrorResponse::new(Some("wrong key".into()));
            *refusal.status_mut() = StatusCode::UNAUTHORIZED;
            return Err(refusal);
        }
        let asked = request.headers().get_all(SEC_WEBSOCKET_PROTOCOL).iter();
        let mut asked = asked
            .filter_map(|names| names.to_str().ok())
            .flat_map(|names| names.split(',').map(str::trim));
        if let Some(format) =
            asked.find_map(|name| [JSON, PROTOBUF].into_iter().find(|f| *f == name))
        {
            protobuf = format == PROTOBUF;
            let format = HeaderValue::from_static(format);
            response
                .headers_mut()
                .insert(SEC_WEBSOCKET_PROTOCOL, format);
        }
        // Packets are only for our own tools, which read JSON.
        packets = shared.packets && !protobuf && value("packets") == Some("1");
        Ok(response)
    };
    let mut socket = tungstenite::accept_hdr_with_config(stream, check, Some(config))
        .map_err(|e| anyhow!("{e}"))?;
    let (major, minor) = protocol::current().game;
    let hello = json!({
        "type": "hello",
        "app": "Aaru",
        "app_version": env!("CARGO_PKG_VERSION"),
        "api": API,
        "game_version": format!("{major}.{minor}"),
        "packets": packets,
    });
    let format = |message: &Utf8Bytes| {
        if protobuf {
            binary(message)
        } else {
            Some(Message::Text(message.clone()))
        }
    };
    if let Some(hello) = format(&hello.to_string().into()) {
        socket.send(hello)?;
    }

    let (waiting, messages) = mpsc::sync_channel(MAX_WAITING);
    {
        let mut state = shared.state();
        if shared.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        for message in state.last.values().filter_map(format) {
            let _ = waiting.try_send(message);
        }
        state.clients.push(Client {
            packets,
            protobuf,
            waiting,
        });
    }
    serve(&mut socket, &messages)
}

fn serve(socket: &mut WebSocket<TcpStream>, messages: &Receiver<Message>) -> Result<()> {
    loop {
        match messages.recv_timeout(LOOK_EVERY) {
            Ok(message) => socket.send(message)?,
            Err(RecvTimeoutError::Timeout) => {}
            // The server stops, or this client was too slow.
            Err(RecvTimeoutError::Disconnected) => {
                socket.close(None)?;
                return Ok(socket.flush()?);
            }
        }
        // Answers pings and goodbyes, without waiting for them.
        socket.get_ref().set_nonblocking(true)?;
        loop {
            match socket.read() {
                Ok(_) => {}
                Err(Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.into()),
            }
        }
        socket.get_ref().set_nonblocking(false)?;
    }
}

/// The game's packets, for debugging: same lines as the captures of `record`,
/// without what gives access to the account.
#[derive(Default)]
pub struct Packets {
    /// The login, which carries the session's keys, is over.
    logged_in: bool,
}

impl Packets {
    /// Call for everything decoded, even without a server: this follows logins.
    pub fn send(&mut self, server: Option<&Server>, decoded: &Decoded) {
        if !DEBUG {
            return;
        }
        let withheld = self.withheld(decoded);
        if let Some(server) = server {
            server.packet(|| line(decoded, withheld));
        }
    }

    fn withheld(&mut self, decoded: &Decoded) -> bool {
        match decoded {
            Decoded::Connection("handshake_requested") => {
                self.logged_in = false;
                false
            }
            Decoded::Command { id, message, .. } => {
                // The characters come once the server has let the player in. In a batch,
                // the rest of the login may come with them.
                let p = protocol::current();
                let batch = p.identify(*id) == Some(Command::Union);
                let login = !self.logged_in;
                let mut inside = p.open(*id, message).into_iter();
                self.logged_in |= inside.any(|(id, _)| p.identify(id) == Some(Command::Avatars));
                !self.logged_in || (batch && login) || opens_web_page(message)
            }
            _ => false,
        }
    }
}

/// The key of the wish history, or of another of the game's web pages.
fn opens_web_page(message: &[u8]) -> bool {
    ["authkey", "auth_appid", "webview_gacha", "hk4e_"]
        .iter()
        .any(|word| message.windows(word.len()).any(|w| w == word.as_bytes()))
}

fn line(decoded: &Decoded, hide: bool) -> Option<String> {
    let mut line = Line::new(Local::now(), decoded);
    if let Line::Command { data, withheld, .. } = &mut line
        && hide
    {
        data.clear();
        *withheld = true;
    }
    serde_json::to_string(&line).ok()
}
