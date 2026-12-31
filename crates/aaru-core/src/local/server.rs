//! WebSocket server for tools on this computer, see `docs/websocket.md`.
//!
//! Any web page can try to reach a local port, so every connection must give the
//! key. The user may do without it, but not for web pages. Clients only listen: what
//! they send is ignored.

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
use tungstenite::http::header::{ORIGIN, SEC_WEBSOCKET_PROTOCOL};
use tungstenite::http::{HeaderValue, StatusCode};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, Utf8Bytes, WebSocket};

use crate::capture::decoder::Decoded;
use crate::capture::recorder::Line;
use crate::local::protobuf;
use crate::protocol::{self, Command};

/// Goes up when an existing message is removed or changes meaning.
const API: u32 = 1;
/// Whether this build can give the game's packets at all. Otherwise only messages
/// made field by field go out.
pub const DEBUG: bool = cfg!(feature = "debug");
/// What a client may ask for, in the order of the documentation.
pub const EVENTS: [&str; 13] = [
    "state",
    "fight",
    "fight_end",
    "hit",
    "action",
    "reaction",
    "application",
    "buff",
    "exploration",
    "wish",
    "achievement",
    "item",
    "character",
];
/// What a client that asks for nothing gets: all there was at first.
const USUAL: [&str; 3] = ["state", "fight", "fight_end"];
const JSON: &str = "aaru.json";
const PROTOBUF: &str = "aaru.protobuf";
const MAX_CONNECTIONS: usize = 32;
/// Messages waiting for a client; beyond that, it is disconnected.
const MAX_WAITING: usize = 4096;
const MAX_RECEIVED: usize = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
/// How often a client that receives nothing is checked for a goodbye.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// Past fights that a client may ask for.
const MAX_PAST: usize = 100;

/// The `fight_end` of this many past fights, oldest first, each read when it is needed.
pub type Past = Box<dyn Fn(usize) -> Box<dyn Iterator<Item = String>> + Send + Sync>;

/// What gives access to the server: 128 random bits, in hexadecimal.
pub fn new_key() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Without a key if it is not needed.
pub fn address(port: u16, key: Option<&str>) -> String {
    let key = key.map(|key| format!("?key={key}")).unwrap_or_default();
    format!("ws://{}:{port}/{key}", Ipv4Addr::LOCALHOST)
}

pub struct Server {
    address: SocketAddr,
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

struct Shared {
    key: String,
    /// Lets in what runs on this computer without the key.
    keyless: bool,
    packets: bool,
    stop: AtomicBool,
    connections: AtomicUsize,
    past: Past,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    clients: Vec<Client>,
    /// Number of the next client.
    next: u64,
    /// Last message of each type that tells how things are, for clients that arrive later.
    last: BTreeMap<&'static str, Utf8Bytes>,
}

struct Client {
    number: u64,
    events: Vec<&'static str>,
    packets: bool,
    protobuf: bool,
    waiting: SyncSender<Message>,
}

impl Server {
    /// Port 0 takes any free one. Only this computer can connect. With `keyless`,
    /// the key is only for web pages and for packets.
    pub fn start(port: u16, key: &str, keyless: bool, packets: bool, past: Past) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .with_context(|| format!("cannot open port {port}"))?;
        let shared = Arc::new(Shared {
            key: key.to_owned(),
            keyless,
            packets: packets && DEBUG,
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            past,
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

    pub fn clients(&self) -> usize {
        self.shared.state().clients.len()
    }

    /// Tells how things are: to those who want to know, and to those who connect
    /// later until the next message of this type. True if it has changed: otherwise,
    /// nothing is sent.
    pub fn publish(&self, kind: &'static str, message: String) -> bool {
        let message = Utf8Bytes::from(message);
        let mut state = self.shared.state();
        let new = state.last.get(kind) != Some(&message);
        if new {
            state.last.insert(kind, message.clone());
            state.event(kind, &message);
        }
        new
    }

    /// Tells what has just happened. Those who connect later will not know.
    pub fn tell(&self, kind: &'static str, message: String) {
        self.shared.state().event(kind, &message.into());
    }

    fn packet(&self, line: impl FnOnce() -> Option<String>) {
        let mut state = self.shared.state();
        if state.clients.iter().any(|c| c.packets)
            && let Some(line) = line()
        {
            state.send(&Message::text(line), |client| client.packets);
        }
    }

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
    fn event(&mut self, kind: &str, message: &Utf8Bytes) {
        let wanted = |client: &Client| client.events.contains(&kind);
        self.send(&Message::Text(message.clone()), |client| {
            !client.protobuf && wanted(client)
        });
        if self.clients.iter().any(|c| c.protobuf && wanted(c))
            && let Some(binary) = binary(message)
        {
            self.send(&binary, |client| client.protobuf && wanted(client));
        }
    }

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

/// The events in `events=hit,wish`. Unknown ones may be for another version of Aaru.
fn events(asked: Option<&str>) -> Vec<&'static str> {
    let Some(asked) = asked else {
        return USUAL.into();
    };
    // Some clients escape the comma.
    let asked = asked.to_ascii_lowercase().replace("%2c", ",");
    let asked: Vec<&str> = asked.split(',').map(str::trim).collect();
    let known = EVENTS.into_iter();
    known.filter(|event| asked.contains(event)).collect()
}

/// Whether a connection comes from this computer: a program, or a page of a local
/// server. A browser always says which page is asking, and a page cannot lie about it.
/// "null" does not count: it is a local file in Chrome, but also what a web site gets
/// with a sandboxed frame.
fn is_local(origin: Option<&HeaderValue>) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let origin = origin.to_str().unwrap_or_default();
    let Some((scheme, host)) = origin.split_once("://") else {
        return false;
    };
    let name = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next(),
        None => host.split(':').next(),
    };
    match scheme {
        "file" => host.is_empty(),
        "http" | "https" => matches!(name, Some("localhost" | "127.0.0.1" | "::1")),
        _ => false,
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
    let mut events = Vec::new();
    let mut fights = 0;
    #[allow(clippy::result_large_err)] // The type tungstenite wants.
    let check = |request: &Request, mut response: Response| {
        let query = request.uri().query().unwrap_or_default();
        let value = |name| {
            let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
            pairs.find(|(n, _)| *n == name).map(|(_, value)| value)
        };
        let has_key = value("key") == Some(&shared.key);
        if !has_key && !(shared.keyless && is_local(request.headers().get(ORIGIN))) {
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
        events = self::events(value("events"));
        if events.contains(&"fight_end") {
            let asked = value("fights").and_then(|n| n.parse().ok());
            fights = asked.unwrap_or(0).min(MAX_PAST);
        }
        // Packets are only for our own tools, which read JSON.
        packets = shared.packets && has_key && !protobuf && value("packets") == Some("1");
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
        "events": events,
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
    let number = {
        let mut state = shared.state();
        if shared.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        for (kind, message) in &state.last {
            // Already one of the past fights.
            if !events.contains(kind) || fights > 0 && *kind == "fight_end" {
                continue;
            }
            let Some(message) = format(message) else {
                continue;
            };
            let _ = waiting.try_send(message);
        }
        state.next += 1;
        let number = state.next;
        state.clients.push(Client {
            number,
            events,
            packets,
            protobuf,
            waiting,
        });
        number
    };
    let served =
        past(&mut socket, shared, fights, format).and_then(|()| serve(&mut socket, &messages));
    // Otherwise it would count until the next message meant for it.
    shared.state().clients.retain(|c| c.number != number);
    served
}

/// What happens meanwhile waits for its turn.
fn past(
    socket: &mut WebSocket<TcpStream>,
    shared: &Shared,
    fights: usize,
    format: impl Fn(&Utf8Bytes) -> Option<Message>,
) -> Result<()> {
    if fights == 0 {
        return Ok(());
    }
    for fight in (shared.past)(fights) {
        if shared.stop.load(Ordering::Relaxed) {
            break;
        }
        if let Some(message) = format(&fight.into()) {
            socket.send(message)?;
        }
    }
    Ok(())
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
