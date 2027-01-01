//! A real client against the WebSocket server.

#![expect(clippy::unwrap_used, reason = "only a test")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use aaru_core::capture::decoder::{Decoded, Direction};
use aaru_core::local::access::identity::Master;
use aaru_core::local::access::{Access, Answer, Source};
use aaru_core::local::protobuf;
use aaru_core::local::server::{self, Ask, Library, Packets, Server, http_address};
use aaru_core::protocol;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, WebSocket};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(server: &Server, key: &str, more: &str) -> tungstenite::Result<Socket> {
    let address = server::address(server.port(), Some(key)) + more;
    tungstenite::connect(address).map(|(socket, _)| socket)
}

fn next(socket: &mut Socket) -> Value {
    serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap()
}

fn nothing() -> Library {
    Box::new(|_| None)
}

fn command(id: u16, message: &[u8]) -> Decoded {
    Decoded::Command {
        dir: Direction::Received,
        id,
        header_len: 0,
        message: message.to_vec(),
    }
}

#[test]
fn a_client_gets_the_last_messages_then_the_new_ones() {
    let server = Server::start(0, "secret", false, false, nothing(), Arc::default()).unwrap();
    server.publish("state", json!({ "type": "state", "n": 1 }).to_string());
    server.publish("state", json!({ "type": "state", "n": 2 }).to_string());
    let mut socket = connect(&server, "secret", "").unwrap();
    let hello = next(&mut socket);
    assert_eq!(
        (&hello["type"], &hello["api"]),
        (&json!("hello"), &json!(1))
    );
    assert_eq!(next(&mut socket)["n"], 2);
    // The same again is not sent.
    server.publish("state", json!({ "type": "state", "n": 2 }).to_string());
    server.publish("state", json!({ "type": "state", "n": 3 }).to_string());
    assert_eq!(next(&mut socket)["n"], 3);
    server.stop();
    assert!(socket.read().unwrap().is_close());
    // The port is free again.
    Server::start(
        server.port(),
        "secret",
        false,
        false,
        nothing(),
        Arc::default(),
    )
    .unwrap();
}

#[test]
fn a_client_may_ask_for_protobuf() {
    let ask = |server: &Server, formats| {
        let address = server::address(server.port(), Some("secret")) + "&packets=1";
        let mut request = address.into_client_request().unwrap();
        let formats = HeaderValue::from_static(formats);
        let name = "Sec-WebSocket-Protocol";
        request.headers_mut().insert(name, formats);
        let (socket, response) = tungstenite::connect(request).unwrap();
        let chosen = response.headers().get(name).unwrap().clone();
        (socket, chosen)
    };
    let server = Server::start(0, "secret", false, true, nothing(), Arc::default()).unwrap();
    let playing = json!({ "type": "state", "status": "playing", "team": [] });
    server.publish("state", playing.to_string());
    let (mut binary, chosen) = ask(&server, "other, aaru.protobuf, aaru.json");
    assert_eq!(chosen, "aaru.protobuf");
    let mut next_binary = || {
        let message = binary.read().unwrap();
        assert!(message.is_binary());
        protobuf::decode(&message.into_data()).unwrap()
    };
    let hello = next_binary();
    assert_eq!(
        (&hello["type"], &hello["api"]),
        (&json!("hello"), &json!(1))
    );
    // Packets only exist in JSON.
    assert_eq!(hello["packets"], false);
    assert_eq!(next_binary(), playing);

    let (mut text, chosen) = ask(&server, "aaru.json");
    assert_eq!(chosen, "aaru.json");
    assert_eq!(next(&mut text)["type"], "hello");
    assert_eq!(next(&mut text), playing);
    let waiting = json!({ "type": "state", "status": "waiting", "team": [] });
    server.publish("state", waiting.to_string());
    assert_eq!(next_binary(), waiting);
    assert_eq!(next(&mut text), waiting);
}

#[test]
fn a_whole_fight_goes_through_protobuf_unchanged() {
    let example = include_str!("../../../docs/fight-format.example.json");
    let mut log: Value = serde_json::from_str(example).unwrap();
    let mut message = json!({ "type": "fight_end", "started": 1_798_390_861_000_i64, "log": log });
    // The gear is never sent.
    assert!(protobuf::encode(&message.to_string(), true).is_err());
    log.as_object_mut().unwrap().remove("build");
    for event in log["events"].as_array_mut().unwrap() {
        // Unknown is `null` in one, absent in the other.
        event
            .as_object_mut()
            .unwrap()
            .retain(|_, value| !value.is_null());
    }
    message["log"] = log;
    let bytes = protobuf::encode(&message.to_string(), true).unwrap();
    same(&protobuf::decode(&bytes).unwrap(), &message);
}

/// Equal, whether a number is written 2 or 2.0.
fn same(a: &Value, b: &Value) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            // In any order: it depends on what else is being built.
            assert_eq!(x.len(), y.len(), "{a} is not {b}");
            x.iter().for_each(|(name, value)| same(value, &y[name]));
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len());
            x.iter().zip(y).for_each(|(x, y)| same(x, y));
        }
        (Value::Number(x), Value::Number(y)) => assert_eq!(x.as_f64(), y.as_f64()),
        _ => assert_eq!(a, b),
    }
}

#[test]
fn the_key_is_required() {
    let server = Server::start(0, "secret", false, true, nothing(), Arc::default()).unwrap();
    for key in ["", "other", "secret2"] {
        match connect(&server, key, "") {
            Err(Error::Http(response)) => assert_eq!(response.status(), 401),
            _ => panic!("let in with {key:?}"),
        }
    }
    assert_ne!(server::new_key().unwrap(), server::new_key().unwrap());
    assert_eq!(server::new_key().unwrap().len(), 32);
}

#[test]
fn a_client_only_gets_the_events_it_asks_for() {
    let server = Server::start(0, "secret", false, false, nothing(), Arc::default()).unwrap();
    server.publish("state", json!({ "type": "state" }).to_string());
    server.publish("fight", json!({ "type": "fight" }).to_string());
    let mut chosen = connect(&server, "secret", "&events=hit,state,later").unwrap();
    assert_eq!(next(&mut chosen)["events"], json!(["state", "hit"]));
    assert_eq!(next(&mut chosen)["type"], "state");
    let mut usual = connect(&server, "secret", "").unwrap();
    let hello = next(&mut usual);
    assert_eq!(hello["events"], json!(["state", "fight", "fight_end"]));
    assert_eq!(next(&mut usual)["type"], "fight");
    assert_eq!(next(&mut usual)["type"], "state");
    assert_eq!(server.clients(), 2);
    server.tell("hit", json!({ "type": "hit", "n": 1 }).to_string());
    server.tell("hit", json!({ "type": "hit", "n": 1 }).to_string());
    server.publish("fight", json!({ "type": "fight", "n": 2 }).to_string());
    server.tell("wish", json!({ "type": "wish" }).to_string());
    server.publish("state", json!({ "type": "state", "n": 3 }).to_string());
    // What happens twice is told twice.
    assert_eq!(next(&mut chosen)["type"], "hit");
    assert_eq!(next(&mut chosen)["type"], "hit");
    assert_eq!(next(&mut chosen)["n"], 3);
    assert_eq!(next(&mut usual)["n"], 2);
    assert_eq!(next(&mut usual)["n"], 3);
}

#[test]
fn a_client_that_leaves_no_longer_counts() {
    let server = Server::start(0, "secret", false, false, nothing(), Arc::default()).unwrap();
    server.publish("state", json!({ "type": "state" }).to_string());
    let mut stays = connect(&server, "secret", "").unwrap();
    let mut leaves = connect(&server, "secret", "&events=state,wish").unwrap();
    for socket in [&mut stays, &mut leaves] {
        assert_eq!(next(socket)["type"], "hello");
        assert_eq!(next(socket)["type"], "state");
    }
    assert_eq!(server.clients(), 2);
    leaves.close(None).unwrap();
    // Without any message for it.
    let start = Instant::now();
    while server.clients() > 1 && start.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(server.clients(), 1);
    server.publish("state", json!({ "type": "state", "n": 2 }).to_string());
    assert_eq!(next(&mut stays)["n"], 2);
}

/// The status, the headers and the body.
fn ask(server: &Server, request: &str, headers: &str) -> (u16, String, String) {
    let port = server.port();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let host = if headers.contains("Host:") {
        String::new()
    } else {
        format!("Host: 127.0.0.1:{port}\r\n")
    };
    // Anything after the body, still unread when the server closes, would cut its answer short.
    let end = if headers.contains("\r\n\r\n") {
        ""
    } else {
        "\r\n"
    };
    let request = format!("{request} HTTP/1.1\r\n{host}{headers}{end}");
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    (head[9..12].parse().unwrap(), head.into(), body.into())
}

#[test]
fn answers_over_http_on_the_same_port() {
    let library: Library = Box::new(|ask| match ask {
        Ask::Fights { limit, before } => Some(json!([limit, before]).to_string()),
        Ask::Fight(at) => (at == 12).then(|| "whole".into()),
        Ask::Wishes { limit, before } => Some(json!(["wishes", limit, before]).to_string()),
        other => Some(format!("{other:?}")),
    });
    let server = Server::start(0, "secret", false, false, library, Arc::default()).unwrap();
    let get = |path: &str| {
        let (status, _, body) = ask(&server, &format!("GET {path}"), "");
        (status, body)
    };
    assert_eq!(get("/state?key=secret").0, 404);
    server.publish("state", "now".into());
    assert_eq!(get("/state?key=secret"), (200, "now".into()));
    assert_eq!(get("/fights?key=secret"), (200, "[50,null]".into()));
    let some = get("/fights?limit=9999&before=7&key=secret");
    assert_eq!(some, (200, "[500,7]".into()));
    assert_eq!(get("/fights/12?key=secret"), (200, "whole".into()));
    let some = get("/wishes?before=7&key=secret");
    assert_eq!(some, (200, r#"["wishes",50,7]"#.into()));
    for (path, asked) in [
        ("/characters", "Characters"),
        ("/items", "Items"),
        ("/achievements", "Achievements"),
        ("/exploration", "Exploration"),
    ] {
        assert_eq!(get(path).0, 401);
        assert_eq!(server.ask(path), Some(asked.into()));
    }
    assert_eq!(server.ask("/fights?limit=3"), Some("[3,null]".into()));
    let address = http_address(1, Some("k"), "/fights?limit=3");
    assert_eq!(address, "http://127.0.0.1:1/fights?limit=3&key=k");
    assert_eq!(http_address(1, None, "/"), "http://127.0.0.1:1/");
    for path in ["/fights/13", "/fights/", "/fights/../12", "/other"] {
        assert_eq!(get(&format!("{path}?key=secret")).0, 404);
    }
    let about: Value = serde_json::from_str(&get("/?key=secret").1).unwrap();
    assert_eq!((&about["app"], &about["api"]), (&json!("Aaru"), &json!(1)));
    // Not a tool that listens.
    assert_eq!(server.clients(), 0);

    assert_eq!(get("/fights").0, 401);
    assert_eq!(get("/fights?key=other").0, 401);
    let bearer = "Authorization: Bearer secret\r\nOrigin: https://example.com\r\n";
    let (status, headers, _) = ask(&server, "GET /fights", bearer);
    assert_eq!(status, 200);
    assert!(headers.contains("Access-Control-Allow-Origin: https://example.com\r\n"));
    let (status, headers, _) = ask(&server, "OPTIONS /fights", "Origin: https://a.b\r\n");
    assert_eq!(status, 204);
    assert!(headers.contains("Access-Control-Allow-Headers: Authorization"));
    assert_eq!(ask(&server, "POST /fights?key=secret", "").0, 405);
}

#[test]
fn http_without_the_key_is_not_for_web_pages() {
    let library: Library = Box::new(|_| Some("[]".into()));
    let server = Server::start(0, "secret", true, false, library, Arc::default()).unwrap();
    let status = |headers: &str| ask(&server, "GET /fights", headers).0;
    for local in [
        "",
        "Origin: http://localhost:5173\r\nSec-Fetch-Site: cross-site\r\n",
        "Sec-Fetch-Site: none\r\n",
    ] {
        assert_eq!(status(local), 200, "{local}");
    }
    for site in [
        "Origin: https://example.com\r\n",
        "Origin: null\r\n",
        "Sec-Fetch-Site: cross-site\r\n",
        // A site whose name leads to this computer.
        "Host: example.com\r\nSec-Fetch-Site: same-origin\r\n",
    ] {
        assert_eq!(status(site), 401, "{site}");
    }
}

/// Any page open in a browser could listen otherwise.
#[test]
fn doing_without_the_key_is_not_for_web_pages() {
    let server = Server::start(0, "secret", true, true, nothing(), Arc::default()).unwrap();
    let ask_with = |key: &str, origin: Option<&'static str>| {
        let address = server::address(server.port(), None);
        let mut request = (address + "?packets=1" + key)
            .into_client_request()
            .unwrap();
        if let Some(origin) = origin {
            let origin = HeaderValue::from_static(origin);
            request.headers_mut().insert("Origin", origin);
        }
        tungstenite::connect(request).map(|(mut socket, _)| next(&mut socket))
    };
    let ask = |origin| ask_with("", origin);
    let local = [
        "file://",
        "http://localhost:5173",
        "http://127.0.0.1",
        "http://[::1]:80",
    ];
    for origin in local.map(Some).into_iter().chain([None]) {
        // Packets need the key, even in a debug build.
        assert_eq!(ask(origin).unwrap()["packets"], false, "{origin:?}");
    }
    let sites = [
        "https://example.com",
        "https://localhost.example.com",
        "http://127.0.0.1.example.com",
        "file://example.com",
        "null",
        "",
    ];
    for origin in sites {
        match ask(Some(origin)) {
            Err(Error::Http(response)) => assert_eq!(response.status(), 401),
            _ => panic!("let in from {origin:?}"),
        }
        // The key still works, for a page opened as a file for example.
        let hello = ask_with("&key=secret", Some(origin)).unwrap();
        assert_eq!(hello["packets"], server::DEBUG);
    }
}

#[test]
fn packets_are_only_for_those_who_ask_when_allowed() {
    let characters = protocol::current().avatars.command;
    for switched_on in [true, false] {
        let server =
            Server::start(0, "secret", false, switched_on, nothing(), Arc::default()).unwrap();
        // Never in a normal build, whatever the settings say.
        let allowed = switched_on && server::DEBUG;
        let mut asked = connect(&server, "secret", "&packets=1").unwrap();
        let mut other = connect(&server, "secret", "").unwrap();
        assert_eq!(next(&mut asked)["packets"], allowed);
        assert_eq!(next(&mut other)["packets"], false);
        // A client may still be joining after its hello: once this arrives, it has.
        server.publish("state", json!({ "type": "state" }).to_string());
        assert_eq!(next(&mut asked)["type"], "state");
        assert_eq!(next(&mut other)["type"], "state");
        Packets::default().send(Some(&server), &command(characters, b"hello"));
        server.publish("fight", json!({ "type": "fight" }).to_string());
        if allowed {
            let packet = next(&mut asked);
            assert_eq!(packet["type"], "command");
            assert_eq!(packet["command_id"], characters);
            assert_eq!(packet["data"], "aGVsbG8=");
        }
        assert_eq!(next(&mut asked)["type"], "fight");
        assert_eq!(next(&mut other)["type"], "fight");
    }
}

#[cfg(feature = "debug")]
#[test]
fn what_opens_the_account_is_withheld() {
    let server = Server::start(0, "secret", false, true, nothing(), Arc::default()).unwrap();
    let mut socket = connect(&server, "secret", "&packets=1").unwrap();
    next(&mut socket);
    server.publish("state", json!({ "type": "state" }).to_string());
    next(&mut socket);
    let mut packets = Packets::default();
    let mut withheld = |decoded: &Decoded| {
        packets.send(Some(&server), decoded);
        let packet = next(&mut socket);
        let hidden = packet["withheld"] == true;
        assert_eq!(hidden, packet["data"] == "");
        hidden
    };
    // Until the characters arrive, it may be the login.
    assert!(withheld(&command(1, b"token")));
    assert!(!withheld(&command(
        protocol::current().avatars.command,
        b"characters"
    )));
    assert!(!withheld(&command(1, b"anything")));
    // The key of the wish history.
    assert!(withheld(&command(2, b"..webview_gacha..key..")));
    // A reconnection is a new login.
    packets.send(None, &Decoded::Connection("handshake_requested"));
    let mut withheld = |decoded: &Decoded| {
        packets.send(Some(&server), decoded);
        next(&mut socket)["withheld"] == true
    };
    assert!(!withheld(&Decoded::KeyError("lost".into())));
    assert!(withheld(&command(1, b"token")));
    // The characters come with the end of the login: all of it stays hidden.
    let p = protocol::current();
    let field = |number: u32, wire: u64| varint(u64::from(number) << 3 | wire);
    let id = u64::from(p.avatars.command);
    let item = [
        field(p.union.id, 0),
        varint(id),
        field(p.union.body, 2),
        vec![0],
    ]
    .concat();
    let size = varint(item.len() as u64);
    let batch = [field(p.union.item, 2), size, item].concat();
    assert!(withheld(&command(p.union.command, &batch)));
    assert!(!withheld(&command(p.union.command, &batch)));
}

#[cfg(feature = "debug")]
fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

fn ask_access(server: &Server, headers: &str, body: &str) -> (u16, Value) {
    let length = body.len();
    let request = format!(
        "Content-Type: application/json\r\nContent-Length: {length}\r\n{headers}\r\n{body}"
    );
    let (status, _, answer) = ask(server, "POST /access", &request);
    (status, serde_json::from_str(&answer).unwrap())
}

#[test]
fn a_tool_asks_for_access_and_loses_it() {
    let text = Master::new().unwrap().to_text();
    let master = move || Master::from_text(&text).ok();
    let access = Arc::new(Access::open(None, Box::new(master)));
    let library: Library = Box::new(|_| Some("[]".into()));
    let server = Server::start(0, "secret", false, false, library, access.clone()).unwrap();
    server.publish("state", json!({ "type": "state" }).to_string());
    let get = |path: &str, key: &str, origin: &str| {
        let headers = format!("Authorization: Bearer {key}\r\n{origin}");
        let (status, _, body) = ask(&server, &format!("GET {path}"), &headers);
        (status, serde_json::from_str::<Value>(&body).unwrap())
    };

    let (status, asked) = ask_access(&server, "", r#"{ "name": "Tool", "description": "é" }"#);
    assert_eq!((status, &asked["expires_in"]), (202, &json!(600)));
    let waiting = access.waiting().remove(0);
    assert_eq!(asked["code"], waiting.code);
    assert_eq!(waiting.description, "é");
    let request = asked["request"].as_str().unwrap();
    let pending = json!({ "status": "pending" });
    assert_eq!(get("/access", request, ""), (200, pending));
    assert_eq!(get("/fights", request, "").0, 401);
    assert_eq!(get("/access", "other", "").0, 404);

    access.accept(waiting.number).unwrap();
    let (_, answer) = get("/access", request, "");
    assert_eq!(answer["status"], "allowed");
    let key = answer["key"].as_str().unwrap();
    assert_eq!(get("/fights", key, "").0, 200);
    let identity = answer["identity"].as_str().unwrap();
    let prove = |challenge: &str| {
        let path = format!("GET /identity?id={identity}&challenge={challenge}");
        ask(&server, &path, "").0
    };
    assert_eq!(prove("0123456789abcdef"), 200);
    assert_eq!(prove("short"), 400);
    let mut socket = connect(&server, key, "").unwrap();
    assert_eq!(next(&mut socket)["packets"], false);
    assert_eq!(next(&mut socket)["type"], "state");

    let app = access.apps().remove(0).hash;
    assert!(server.is_connected(&app));
    access.revoke(&app);
    server.disconnect(&app);
    assert!(socket.read().unwrap().is_close());
    assert_eq!(get("/fights", key, "").0, 401);
    assert_eq!(prove("0123456789abcdef"), 404);
}

#[test]
fn only_asks_for_access_in_the_open() {
    let access = Arc::new(Access::default());
    let server = Server::start(0, "secret", true, false, nothing(), access.clone()).unwrap();
    let named = r#"{ "name": "Tool" }"#;
    assert_eq!(ask_access(&server, "Origin: null\r\n", named).0, 403);
    assert_eq!(ask_access(&server, "Host: a.example\r\n", named).0, 400);
    assert_eq!(ask_access(&server, "", "{}").0, 400);
    assert_eq!(ask_access(&server, "", "name").0, 400);
    // What a page can send without the browser asking first.
    let plain = format!("Content-Type: text/plain\r\nContent-Length: 18\r\n\r\n{named}");
    assert_eq!(ask(&server, "POST /access", &plain).0, 415);
    assert!(access.waiting().is_empty());

    let (status, headers, _) = ask(&server, "OPTIONS /access", "Origin: https://a.b\r\n");
    assert_eq!(status, 204);
    assert!(headers.contains("Access-Control-Allow-Methods: GET, POST\r\n"));
    assert!(headers.contains("Content-Type"));

    assert_eq!(ask_access(&server, "Origin: https://a.b\r\n", named).0, 202);
    access.refuse(access.waiting()[0].number);
    let (status, answer) = ask_access(&server, "Origin: https://a.b\r\n", named);
    assert_eq!((status, &answer["retry_after"]), (429, &json!(600)));
}

/// As `docs/openapi.json` lists them: a new one is checked too.
#[test]
fn every_address_needs_the_key() {
    let api: Value = serde_json::from_str(include_str!("../../../docs/openapi.json")).unwrap();
    let access = Arc::new(Access::default());
    let library: Library = Box::new(|_| Some("[]".into()));
    let server = Server::start(0, "secret", false, false, library, access.clone()).unwrap();
    for kind in ["state", "fight"] {
        server.publish(kind, "{}".into());
    }
    let source = Source::Site("https://a.b".into());
    let asked = access.ask("Tool", "", source).unwrap();
    access.accept(access.waiting()[0].number).unwrap();
    let Some(Answer::Allowed { key, .. }) = access.follow(&asked.request, Some("https://a.b"))
    else {
        panic!("not allowed");
    };
    let mut checked = 0;
    for path in api["paths"].as_object().unwrap().keys() {
        // They give nothing of the player's.
        if ["/access", "/identity"].contains(&path.as_str()) {
            continue;
        }
        let path = path.replace("{started}", "12");
        let status = |headers: &str| ask(&server, &format!("GET {path}"), headers).0;
        let bearer = format!("Authorization: Bearer {key}\r\n");
        assert_eq!(status(&format!("{bearer}Origin: https://a.b\r\n")), 200);
        for refused in [
            String::new(),
            "Origin: http://localhost\r\n".into(),
            "Authorization: Bearer \r\n".into(),
            // The key of a site, from elsewhere.
            bearer.clone(),
            format!("{bearer}Origin: https://c.d\r\n"),
            format!("{bearer}Origin: null\r\n"),
        ] {
            assert_eq!(status(&refused), 401, "{path} {refused}");
        }
        checked += 1;
    }
    assert!(checked >= 10);
    assert!(connect(&server, &key, "").is_err());
}
