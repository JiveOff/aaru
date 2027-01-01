//! Server for tools on this computer: a WebSocket for what happens, see
//! `docs/websocket.md`, and HTTP for what is asked, see `docs/http.md`.
//!
//! Any web page can try to reach a local port, so every connection must give a key: the one of
//! the settings, or the one that a tool got from the player, see `access`. The user may do
//! without the first, but not for web pages. Clients only read: what
//! they send over the WebSocket is ignored.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use chrono::Local;
use serde_json::{Value, json};
use tungstenite::handshake::derive_accept_key;
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Error, Message, Utf8Bytes, WebSocket};

use crate::capture::decoder::Decoded;
use crate::capture::recorder::Line;
use crate::local::access::{self, Access, Answer, Refusal, Source, identity};
use crate::local::http::{self, Request};
use crate::local::protobuf;
use crate::protocol::{self, Command};

/// Goes up when an existing message is removed or changes meaning.
const API: u32 = 1;
/// Whether this build can give the game's packets at all. Otherwise only messages
/// made field by field go out.
pub const DEBUG: bool = cfg!(feature = "debug");
/// What a client may ask for, in the order of the documentation.
pub const EVENTS: [&str; 14] = [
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
    "gear",
];
/// What a client that asks for nothing gets: all there was at first.
const USUAL: [&str; 3] = ["state", "fight", "fight_end"];
/// Where a tool asks for a key of its own.
const ACCESS: &str = "/access";
/// Where a tool checks that this is the Aaru it knows.
const IDENTITY: &str = "/identity";
const JSON: &str = "aaru.json";
const PROTOBUF: &str = "aaru.protobuf";
const MAX_CONNECTIONS: usize = 32;
/// Messages waiting for a client; beyond that, it is disconnected.
const MAX_WAITING: usize = 4096;
const MAX_RECEIVED: usize = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
/// How often a client that receives nothing is checked for a goodbye.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// Fights or wishes in a list.
const USUAL_LIST: usize = 50;
const MAX_LIST: usize = 500;

/// What a tool asks over HTTP, that is not in the last messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The last fights, newest first, from before this one if there is one.
    Fights {
        limit: usize,
        before: Option<i64>,
    },
    /// The whole fight that started then.
    Fight(i64),
    /// The last wishes, newest first, from before this one if there is one.
    Wishes {
        limit: usize,
        before: Option<i64>,
    },
    Characters,
    Items,
    Achievements,
    Exploration,
}

/// The answer, in JSON. `None` if it is not there.
pub type Library = Box<dyn Fn(Ask) -> Option<String> + Send + Sync>;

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

/// To ask for this path over HTTP, such as `/fights?limit=10`.
pub fn http_address(port: u16, key: Option<&str>, path: &str) -> String {
    let joint = if path.contains('?') { '&' } else { '?' };
    let key = key.map(|key| format!("{joint}key={key}"));
    let key = key.unwrap_or_default();
    format!("http://{}:{port}{path}{key}", Ipv4Addr::LOCALHOST)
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
    library: Library,
    access: Arc<Access>,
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
    /// The hash of its key, if it asked for its own.
    app: Option<String>,
    events: Vec<&'static str>,
    packets: bool,
    protobuf: bool,
    waiting: SyncSender<Message>,
}

impl Server {
    /// Port 0 takes any free one. Only this computer can connect. With `keyless`,
    /// the key is only for web pages and for packets.
    pub fn start(
        port: u16,
        key: &str,
        keyless: bool,
        packets: bool,
        library: Library,
        access: Arc<Access>,
    ) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .with_context(|| format!("cannot open port {port}"))?;
        let shared = Arc::new(Shared {
            key: key.to_owned(),
            keyless,
            packets: packets && DEBUG,
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            library,
            access,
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

    /// What it answers over HTTP to this path, such as `/fights?limit=10`.
    pub fn ask(&self, path: &str) -> Option<String> {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        found(&self.shared, path, query)
    }

    pub fn clients(&self) -> usize {
        self.shared.state().clients.len()
    }

    /// Whether the tool with this hash is connected to the WebSocket.
    pub fn is_connected(&self, app: &str) -> bool {
        let state = self.shared.state();
        state.clients.iter().any(|c| c.app.as_deref() == Some(app))
    }

    /// After `Access::revoke`.
    pub fn disconnect(&self, app: &str) {
        let mut state = self.shared.state();
        state.clients.retain(|c| c.app.as_deref() != Some(app));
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
fn is_local(origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return true;
    };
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

fn client(mut stream: TcpStream, shared: &Shared) -> Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_nodelay(true)?;
    let port = stream.local_addr()?.port();
    let request = Request::read(&mut stream, TIMEOUT)?;
    let upgrade = request.header("upgrade");
    if upgrade.is_some_and(|to| to.eq_ignore_ascii_case("websocket")) {
        listen(stream, shared, &request)
    } else {
        answer(&mut stream, shared, &request, port)
    }
}

/// A question over HTTP.
fn answer(stream: &mut TcpStream, shared: &Shared, request: &Request, port: u16) -> Result<()> {
    let origin = request.header("origin");
    // Lets the page read the answer, even a refusal: without the key, it says nothing.
    let mut headers = String::from("Cache-Control: no-store\r\nVary: Origin\r\n");
    if let Some(origin) = origin {
        headers += &format!("Access-Control-Allow-Origin: {origin}\r\n");
    }
    let asks_access = request.path == ACCESS;
    let methods = if asks_access { "GET, POST" } else { "GET" };
    match request.method.as_str() {
        "GET" => {}
        "POST" if asks_access => {}
        // Asked by a browser before a request with the key in a header.
        "OPTIONS" => {
            headers += &format!(
                "Access-Control-Allow-Methods: {methods}\r\n\
                 Access-Control-Allow-Headers: Authorization, Content-Type\r\n"
            );
            return http::send(stream, "204 No Content", &headers, b"");
        }
        _ => {
            headers += &format!("Allow: {methods}, OPTIONS\r\n");
            return http::send(stream, "405 Method Not Allowed", &headers, b"");
        }
    }
    headers += "Content-Type: application/json; charset=utf-8\r\n";
    let bearer = request.header("authorization");
    let bearer = bearer.and_then(|value| value.strip_prefix("Bearer "));
    if asks_access {
        let (status, body) = if request.host(port).is_none() {
            ("400 Bad Request", error("wrong host"))
        } else if request.method == "POST" {
            let ends = (stream.peer_addr()?, stream.local_addr()?);
            ask_access(shared, request, || access::program(ends.0, ends.1))
        } else {
            follow_access(shared, bearer, origin)
        };
        return http::send(stream, status, &headers, body.as_bytes());
    }
    if request.path == IDENTITY {
        let (status, body) = if request.host(port).is_none() {
            ("400 Bad Request", error("wrong host"))
        } else {
            prove_identity(shared, request, origin)
        };
        return http::send(stream, status, &headers, body.as_bytes());
    }
    let key = bearer.or(request.value("key"));
    let has_key = key == Some(&shared.key)
        || key.is_some_and(|key| shared.access.admits(key, origin).is_some());
    // A browser gives no origin for a page's requests to its own site, whose name can
    // lead here, nor for a mere link or image.
    let from_here = request.host(port).is_some()
        && is_local(origin)
        && (origin.is_some() || request.header("sec-fetch-site") != Some("cross-site"));
    let (status, body) = if has_key || shared.keyless && from_here {
        let body = found(shared, &request.path, &request.query);
        body.map_or_else(|| ("404 Not Found", error("not found")), |b| ("200 OK", b))
    } else {
        ("401 Unauthorized", error("wrong key"))
    };
    http::send(stream, status, &headers, body.as_bytes())
}

/// A tool presents itself.
fn ask_access(
    shared: &Shared,
    request: &Request,
    program: impl FnOnce() -> Option<String>,
) -> (&'static str, String) {
    // A page can send other types without the browser asking first whether it may.
    let kind = request.header("content-type").unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim();
    if !kind.eq_ignore_ascii_case("application/json") {
        return (
            "415 Unsupported Media Type",
            error("application/json expected"),
        );
    }
    let Ok(body) = serde_json::from_slice::<Value>(&request.body) else {
        return ("400 Bad Request", error("not JSON"));
    };
    let Some(source) = Source::new(request.header("origin"), program) else {
        return ("403 Forbidden", error("unknown origin"));
    };
    let text = |name: &str| body[name].as_str().unwrap_or_default();
    match shared.access.ask(text("name"), text("description"), source) {
        Ok(asked) => {
            let answer = json!({
                "request": asked.request,
                "code": asked.code,
                "expires_in": access::EXPIRES.as_secs(),
            });
            ("202 Accepted", answer.to_string())
        }
        Err(Refusal::NoName) => ("400 Bad Request", error("no name")),
        Err(Refusal::Blocked) => ("403 Forbidden", error("blocked")),
        Err(Refusal::TooMany(wait)) => {
            let answer = json!({ "error": "too many requests", "retry_after": wait.as_secs() + 1 });
            ("429 Too Many Requests", answer.to_string())
        }
        Err(Refusal::Failed) => ("500 Internal Server Error", error("failed")),
    }
}

fn follow_access(
    shared: &Shared,
    token: Option<&str>,
    origin: Option<&str>,
) -> (&'static str, String) {
    let answer = token.and_then(|token| shared.access.follow(token, origin));
    let answer = match answer {
        Some(Answer::Pending) => json!({ "status": "pending" }),
        Some(Answer::Allowed { key, identity }) => {
            let mut answer = json!({ "status": "allowed", "key": key });
            if !identity.is_empty() {
                answer["identity"] = json!(identity);
            }
            answer
        }
        Some(Answer::Denied) => json!({ "status": "denied" }),
        None => return ("404 Not Found", error("not found")),
    };
    ("200 OK", answer.to_string())
}

/// Without a key: the tool must not give its own before it knows who answers.
fn prove_identity(
    shared: &Shared,
    request: &Request,
    origin: Option<&str>,
) -> (&'static str, String) {
    let identity = request.value("id").unwrap_or_default();
    let challenge = request.value("challenge").unwrap_or_default();
    if !identity::is_challenge(challenge) {
        return ("400 Bad Request", error("wrong challenge"));
    }
    match shared.access.prove(identity, challenge, origin) {
        Some(signature) => {
            let answer = json!({ "identity": identity, "signature": signature });
            ("200 OK", answer.to_string())
        }
        None => ("404 Not Found", error("not found")),
    }
}

fn error(what: &str) -> String {
    json!({ "error": what }).to_string()
}

fn found(shared: &Shared, path: &str, query: &str) -> Option<String> {
    let last = |kind| Some(shared.state().last.get(kind)?.to_string());
    let limit = http::value(query, "limit").and_then(|n| n.parse().ok());
    let limit = limit.unwrap_or(USUAL_LIST).min(MAX_LIST);
    let before = http::value(query, "before").and_then(|n| n.parse().ok());
    match path {
        "/" => Some(about().to_string()),
        "/state" => last("state"),
        "/fight" => last("fight"),
        "/fights" => (shared.library)(Ask::Fights { limit, before }),
        "/wishes" => (shared.library)(Ask::Wishes { limit, before }),
        "/characters" => (shared.library)(Ask::Characters),
        "/items" => (shared.library)(Ask::Items),
        "/achievements" => (shared.library)(Ask::Achievements),
        "/exploration" => (shared.library)(Ask::Exploration),
        path => {
            let started = path.strip_prefix("/fights/")?.parse().ok()?;
            (shared.library)(Ask::Fight(started))
        }
    }
}

fn about() -> Value {
    let (major, minor) = protocol::current().game;
    json!({
        "app": "Aaru",
        "app_version": env!("CARGO_PKG_VERSION"),
        "api": API,
        "game_version": format!("{major}.{minor}"),
    })
}

/// A connection to the WebSocket, until it ends.
fn listen(mut stream: TcpStream, shared: &Shared, request: &Request) -> Result<()> {
    let origin = request.header("origin");
    let has_key = request.value("key") == Some(&shared.key);
    let app = request
        .value("key")
        .filter(|_| !has_key)
        .and_then(|key| shared.access.admits(key, origin));
    if !has_key && app.is_none() && !(shared.keyless && is_local(origin)) {
        return http::send(&mut stream, "401 Unauthorized", "", b"wrong key");
    }
    let Some(key) = request.header("sec-websocket-key") else {
        return http::send(&mut stream, "400 Bad Request", "", b"");
    };
    let asked = request.header("sec-websocket-protocol").unwrap_or_default();
    let known = |name: &str| [JSON, PROTOBUF].into_iter().find(|f| *f == name.trim());
    let format = asked.split(',').find_map(known);
    let protobuf = format == Some(PROTOBUF);
    let events = self::events(request.value("events"));
    // Packets are only for our own tools, which read JSON.
    let packets = shared.packets && has_key && !protobuf && request.value("packets") == Some("1");
    let accepted = derive_accept_key(key.as_bytes());
    let mut head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Accept: {accepted}\r\n"
    );
    if let Some(format) = format {
        head += &format!("Sec-WebSocket-Protocol: {format}\r\n");
    }
    stream.write_all((head + "\r\n").as_bytes())?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_RECEIVED))
        .max_frame_size(Some(MAX_RECEIVED));
    let mut socket = WebSocket::from_raw_socket(stream, Role::Server, Some(config));

    let mut hello = about();
    hello["type"] = json!("hello");
    hello["packets"] = json!(packets);
    hello["events"] = json!(events);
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
        // Taken back meanwhile.
        if app.as_ref().is_some_and(|app| !shared.access.has(app)) {
            return Ok(());
        }
        for (kind, message) in &state.last {
            if !events.contains(kind) {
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
            app,
            events,
            packets,
            protobuf,
            waiting,
        });
        number
    };
    let served = serve(&mut socket, &messages);
    // Otherwise it would count until the next message meant for it.
    shared.state().clients.retain(|c| c.number != number);
    served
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
