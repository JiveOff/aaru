//! A real client against the WebSocket server.

use std::net::TcpStream;

use aaru_core::decoder::{Decoded, Direction};
use aaru_core::server::{self, Packets, Server};
use aaru_core::{protobuf, protocol};
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, WebSocket};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(server: &Server, key: &str, more: &str) -> tungstenite::Result<Socket> {
    let address = server::address(server.port(), key) + more;
    tungstenite::connect(address).map(|(socket, _)| socket)
}

fn next(socket: &mut Socket) -> Value {
    serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap()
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
    let server = Server::start(0, "secret", false).unwrap();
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
    Server::start(server.port(), "secret", false).unwrap();
}

#[test]
fn a_client_may_ask_for_protobuf() {
    let ask = |server: &Server, formats| {
        let address = server::address(server.port(), "secret") + "&packets=1";
        let mut request = address.into_client_request().unwrap();
        let formats = HeaderValue::from_static(formats);
        let name = "Sec-WebSocket-Protocol";
        request.headers_mut().insert(name, formats);
        let (socket, response) = tungstenite::connect(request).unwrap();
        let chosen = response.headers().get(name).unwrap().clone();
        (socket, chosen)
    };
    let server = Server::start(0, "secret", true).unwrap();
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

/// The example of the format has every kind of event.
#[test]
fn a_whole_fight_goes_through_protobuf_unchanged() {
    let example = include_str!("../docs/fight-format.example.json");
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
    let server = Server::start(0, "secret", true).unwrap();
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
fn packets_are_only_for_those_who_ask_when_allowed() {
    let characters = protocol::current().avatars.command;
    for switched_on in [true, false] {
        let server = Server::start(0, "secret", switched_on).unwrap();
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
    let server = Server::start(0, "secret", true).unwrap();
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
