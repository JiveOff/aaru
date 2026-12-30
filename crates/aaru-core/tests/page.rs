//! A real browser's requests against the page of the overlay.

#![expect(clippy::unwrap_used, reason = "only a test")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use aaru_core::fonts;
use aaru_core::local::page::{Page, Screen};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, WebSocket};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

const SCREEN: Screen = [1920, 1080];

fn start() -> Page {
    let images = |name: &str| (name == "avatars/1").then(|| b"\x89PNG...".to_vec());
    Page::start(0, images).unwrap()
}

fn ask(page: &Page, path: &str, host: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", page.port())).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

fn connect(page: &Page, query: &str, origin: Option<&str>) -> tungstenite::Result<Socket> {
    let address = format!("ws://127.0.0.1:{}/frames?{query}", page.port());
    let mut request = address.into_client_request().unwrap();
    if let Some(origin) = origin {
        let origin = HeaderValue::from_str(origin).unwrap();
        request.headers_mut().insert("Origin", origin);
    }
    tungstenite::connect(request).map(|(socket, _)| socket)
}

fn next(socket: &mut Socket) -> String {
    socket.read().unwrap().to_text().unwrap().to_owned()
}

/// Pages come and go on their own threads.
fn wait_for(page: &Page, screens: &[Screen]) {
    let started = Instant::now();
    while page.screens() != screens {
        assert!(started.elapsed() < Duration::from_secs(5), "{screens:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn serves_the_page_and_the_known_images() {
    let page = start();
    let host = format!("127.0.0.1:{}", page.port());
    let html = ask(&page, "/", &host);
    assert!(html.starts_with("HTTP/1.1 200"));
    assert!(html.contains("overlay.js"));
    assert!(ask(&page, "/overlay.js", &host).contains("WebSocket"));
    let image = ask(&page, "/images/avatars/1", &host);
    assert!(image.contains("image/png"));
    assert!(image.contains("Cross-Origin-Resource-Policy: same-origin"));
    // Its letters, the same as the window's.
    for (name, ..) in fonts::FILES {
        assert!(html.contains(&format!("fonts/{name}")));
        assert!(ask(&page, &format!("/fonts/{name}"), &host).contains("font/ttf"));
    }
    for path in [
        "/fonts/other.ttf",
        "/images/avatars/2",
        "/images/../settings.toml",
        "/other",
    ] {
        assert!(ask(&page, path, &host).starts_with("HTTP/1.1 404"));
    }
}

#[test]
fn other_web_sites_stay_out() {
    let page = start();
    let port = page.port();
    // A site whose name leads to this computer.
    for host in [format!("evil.example:{port}"), "127.0.0.1:1".into()] {
        assert!(ask(&page, "/", &host).starts_with("HTTP/1.1 403"));
    }
    let size = "w=1920&h=1080";
    for origin in ["https://evil.example", "null", "http://localhost:3000"] {
        let refused = connect(&page, size, Some(origin));
        assert!(matches!(refused, Err(Error::Http(answer)) if answer.status() == 403));
    }
    let own = format!("http://127.0.0.1:{port}");
    assert!(connect(&page, size, Some(&own)).is_ok());
    for size in ["", "w=0&h=1080", "w=1920&h=99999"] {
        assert!(connect(&page, size, Some(&own)).is_err());
    }
}

#[test]
fn each_page_gets_the_drawing_of_its_size() {
    let page = start();
    let mut first = connect(&page, "w=1920&h=1080", None).unwrap();
    wait_for(&page, &[SCREEN]);
    page.show(SCREEN, "one".into());
    page.show([100, 100], "not asked".into());
    assert_eq!(next(&mut first), "one");
    // The same again is not sent.
    page.show(SCREEN, "one".into());
    page.show(SCREEN, "two".into());
    assert_eq!(next(&mut first), "two");
    // Opened later, it does not wait for a change.
    let mut second = connect(&page, "w=1920&h=1080", None).unwrap();
    assert_eq!(next(&mut second), "two");
    drop((first, second));
    wait_for(&page, &[]);
}

#[test]
fn closing_it_frees_the_port() {
    let page = start();
    let port = page.port();
    let mut socket = connect(&page, "w=1920&h=1080", None).unwrap();
    drop(page);
    assert!(socket.read().unwrap().is_close());
    Page::start(port, |_| None).unwrap();
}
