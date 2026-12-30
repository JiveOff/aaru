//! The overlay as a web page, to add it to OBS: a small web server for this computer
//! only. The page asks for what to display at its own size, and gets it again whenever
//! it changes. It sends nothing else.
//!
//! No key: the address would show in OBS. Other web sites are kept out by the checks on
//! `Host` and `Origin`, which a page cannot fake.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use tungstenite::handshake::derive_accept_key;
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Error, Message, Utf8Bytes, WebSocket};

use crate::fonts;

const HTML: &str = include_str!("page/overlay.html");
const SCRIPT: &str = include_str!("page/overlay.js");
const MAX_CONNECTIONS: usize = 32;
/// Largest request accepted, in bytes.
const MAX_REQUEST: usize = 16 * 1024;
const MAX_RECEIVED: usize = 1024;
const MAX_SIDE: u16 = 8192;
const TIMEOUT: Duration = Duration::from_secs(5);
/// How often a page that receives nothing is checked for a goodbye.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// Width and height of a page, in pixels.
pub type Screen = [u16; 2];
/// Gives one of the game's images, such as "avatars/10000087".
pub type Images = fn(&str) -> Option<Vec<u8>>;

pub fn address(port: u16) -> String {
    format!("http://{}:{port}/", Ipv4Addr::LOCALHOST)
}

pub struct Page {
    address: SocketAddr,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    images: Images,
    state: Mutex<State>,
    news: Condvar,
}

#[derive(Default)]
struct State {
    stop: bool,
    connections: usize,
    views: HashMap<Screen, View>,
}

/// What the pages of one size show.
#[derive(Default)]
struct View {
    pages: usize,
    /// Goes up when `html` changes: a page that is late only gets the last one.
    version: u64,
    html: Utf8Bytes,
}

impl Page {
    /// Port 0 takes any free one.
    pub fn start(port: u16, images: Images) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .with_context(|| format!("cannot open port {port}"))?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared {
            images,
            state: Mutex::default(),
            news: Condvar::new(),
        });
        let thread = {
            let shared = shared.clone();
            thread::spawn(move || accept(&listener, &shared))
        };
        Ok(Self {
            address,
            shared,
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// Sizes of the pages that are open.
    pub fn screens(&self) -> Vec<Screen> {
        self.shared.state().views.keys().copied().collect()
    }

    /// What the pages of this size show from now on.
    pub fn show(&self, screen: Screen, html: String) {
        let mut state = self.shared.state();
        if let Some(view) = state.views.get_mut(&screen)
            && view.html.as_str() != html
        {
            view.html = html.into();
            view.version += 1;
            self.shared.news.notify_all();
        }
    }
}

/// Disconnects the pages and frees the port.
impl Drop for Page {
    fn drop(&mut self) {
        self.shared.state().stop = true;
        self.shared.news.notify_all();
        // Wakes up the thread, which waits for a connection.
        if let Some(thread) = self.thread.take()
            && TcpStream::connect(self.address).is_ok()
        {
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        {
            let mut state = shared.state();
            if state.stop {
                break;
            }
            if stream.is_ok() && state.connections >= MAX_CONNECTIONS {
                continue;
            }
            state.connections += usize::from(stream.is_ok());
        }
        let Ok(stream) = stream else {
            // Out of handles, for example: do not spin.
            thread::sleep(LOOK_EVERY);
            continue;
        };
        let shared = shared.clone();
        thread::spawn(move || {
            // An error only means that this page is gone.
            let _ = answer(stream, &shared);
            shared.state().connections -= 1;
        });
    }
}

/// The parts of a request that matter here.
struct Request {
    path: String,
    query: String,
    headers: HashMap<String, String>,
}

impl Request {
    fn read(stream: &mut TcpStream) -> Result<Self> {
        let started = Instant::now();
        let mut bytes = Vec::new();
        let mut part = [0; 2048];
        while !bytes.windows(4).any(|end| end == b"\r\n\r\n") {
            let read = stream.read(&mut part)?;
            if read == 0 || bytes.len() + read > MAX_REQUEST || started.elapsed() > TIMEOUT {
                bail!("no request");
            }
            bytes.extend(&part[..read]);
        }
        let text = String::from_utf8(bytes)?;
        let mut lines = text.split("\r\n");
        let first = lines.next().unwrap_or_default();
        let Some(("GET", rest)) = first.split_once(' ') else {
            bail!("not a GET");
        };
        let target = rest.split(' ').next().unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let headers = lines.filter_map(|line| line.split_once(':'));
        let headers = headers.map(|(name, value)| (name.to_ascii_lowercase(), value.trim().into()));
        Ok(Self {
            path: path.into(),
            query: query.into(),
            headers: headers.collect(),
        })
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    /// Asked by its own name: a web site can make its own name lead here.
    fn host(&self, port: u16) -> Option<&str> {
        let known = |host: &&str| {
            let (name, asked) = host.split_once(':').unwrap_or((host, "80"));
            matches!(name, "127.0.0.1" | "localhost") && asked.parse() == Ok(port)
        };
        self.header("host").filter(known)
    }

    fn screen(&self) -> Option<Screen> {
        let side = |name| {
            let mut pairs = self
                .query
                .split('&')
                .filter_map(|pair| pair.split_once('='));
            let (_, value) = pairs.find(|(n, _)| *n == name)?;
            let side: u16 = value.parse().ok()?;
            (1..=MAX_SIDE).contains(&side).then_some(side)
        };
        Some([side("w")?, side("h")?])
    }
}

fn answer(mut stream: TcpStream, shared: &Shared) -> Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_nodelay(true)?;
    let port = stream.local_addr()?.port();
    let request = Request::read(&mut stream)?;
    let Some(host) = request.host(port) else {
        return send(&mut stream, "403 Forbidden", "", b"");
    };
    match request.path.as_str() {
        "/" => {
            // `'self'` leaves WebSockets out in older browsers.
            let headers = format!(
                "Content-Type: text/html; charset=utf-8\r\n\
                 Cache-Control: no-store\r\n\
                 Content-Security-Policy: default-src 'none'; script-src 'self'; \
                 style-src 'unsafe-inline'; img-src 'self'; font-src 'self'; connect-src ws://{host}; \
                 base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n"
            );
            send(&mut stream, "200 OK", &headers, HTML.as_bytes())
        }
        "/overlay.js" => {
            let headers = "Content-Type: text/javascript; charset=utf-8\r\n\
                           Cache-Control: no-store\r\n";
            send(&mut stream, "200 OK", headers, SCRIPT.as_bytes())
        }
        "/frames" => {
            let own = format!("http://{host}");
            let origin = request.header("origin");
            let key = request.header("sec-websocket-key");
            match (key, request.screen()) {
                (Some(key), Some(screen)) if origin.is_none_or(|origin| origin == own) => {
                    let accepted = derive_accept_key(key.as_bytes());
                    let headers = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\n\
                         Upgrade: websocket\r\nSec-WebSocket-Accept: {accepted}\r\n\r\n"
                    );
                    stream.write_all(headers.as_bytes())?;
                    frames(stream, shared, screen)
                }
                _ => send(&mut stream, "403 Forbidden", "", b""),
            }
        }
        path if let Some(font) = path.strip_prefix("/fonts/").and_then(fonts::file) => {
            let headers = "Content-Type: font/ttf\r\nCache-Control: max-age=86400\r\n";
            send(&mut stream, "200 OK", headers, font)
        }
        path => {
            let name = path.strip_prefix("/images/");
            match name.and_then(shared.images) {
                Some(image) => {
                    let headers = format!(
                        "Content-Type: {}\r\nCache-Control: max-age=86400\r\n",
                        kind(&image)
                    );
                    send(&mut stream, "200 OK", &headers, &image)
                }
                None => send(&mut stream, "404 Not Found", "", b""),
            }
        }
    }
}

/// Of an image, from its first bytes.
fn kind(image: &[u8]) -> &'static str {
    if image.starts_with(b"\x89PNG") {
        "image/png"
    } else {
        "image/webp"
    }
}

fn send(stream: &mut TcpStream, status: &str, headers: &str, body: &[u8]) -> Result<()> {
    let length = body.len();
    let head = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\nX-Content-Type-Options: nosniff\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    Ok(stream.write_all(body)?)
}

fn frames(stream: TcpStream, shared: &Shared, screen: Screen) -> Result<()> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_RECEIVED))
        .max_frame_size(Some(MAX_RECEIVED));
    let mut socket = WebSocket::from_raw_socket(stream, Role::Server, Some(config));
    shared.state().views.entry(screen).or_default().pages += 1;
    let result = follow(&mut socket, shared, screen);
    let mut state = shared.state();
    if let Some(view) = state.views.get_mut(&screen) {
        view.pages -= 1;
        if view.pages == 0 {
            state.views.remove(&screen);
        }
    }
    result
}

fn follow(socket: &mut WebSocket<TcpStream>, shared: &Shared, screen: Screen) -> Result<()> {
    let mut seen = 0;
    loop {
        let html = {
            let nothing_new = |state: &mut State| {
                !state.stop && state.views.get(&screen).is_some_and(|v| v.version == seen)
            };
            let waited = shared
                .news
                .wait_timeout_while(shared.state(), LOOK_EVERY, nothing_new);
            let (state, _) = waited.unwrap_or_else(PoisonError::into_inner);
            if state.stop {
                drop(state);
                socket.close(None)?;
                return Ok(socket.flush()?);
            }
            let view = state.views.get(&screen).filter(|v| v.version != seen);
            view.map(|view| {
                seen = view.version;
                view.html.clone()
            })
        };
        if let Some(html) = html {
            socket.send(Message::Text(html))?;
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
