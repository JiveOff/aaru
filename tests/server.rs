//! A real client against the WebSocket server.

use std::net::TcpStream;

use aaru_core::decoder::{Decoded, Direction};
use aaru_core::protocol;
use aaru_core::server::{self, Packets, Server};
use serde_json::{Value, json};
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
}
