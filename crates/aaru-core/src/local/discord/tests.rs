use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use serde_json::json;

use super::*;

const LONG: Duration = Duration::from_secs(10);

/// Discord's side of a connection.
struct Discord(Stream);

impl Discord {
    fn receive(&mut self) -> (u32, Value) {
        let mut header = [0; 8];
        self.0.read_exact(&mut header).unwrap();
        let [opcode, size] =
            [0, 4].map(|at| u32::from_le_bytes(header[at..at + 4].try_into().unwrap()));
        let mut content = vec![0; size as usize];
        self.0.read_exact(&mut content).unwrap();
        (opcode, serde_json::from_slice(&content).unwrap())
    }

    fn send(&mut self, opcode: u32, content: &Value) {
        let content = content.to_string();
        let mut message = opcode.to_le_bytes().to_vec();
        message.extend((content.len() as u32).to_le_bytes());
        message.extend(content.as_bytes());
        self.0.write_all(&message).unwrap();
    }

    /// The activity received, once acknowledged.
    fn activity(&mut self) -> Value {
        let (opcode, mut content) = self.receive();
        assert_eq!((opcode, &content["cmd"]), (1, &json!("SET_ACTIVITY")));
        self.send(1, &json!({ "cmd": "SET_ACTIVITY", "evt": null }));
        content["args"]["activity"].take()
    }
}

struct Setup {
    updates: Sender<Update>,
    links: Receiver<Link>,
    /// Discord's side of each new connection. None arrive while it is closed.
    accepted: Receiver<Stream>,
    running: Arc<Mutex<bool>>,
    worker: JoinHandle<()>,
}

impl Setup {
    fn new(running: bool) -> Self {
        let running = Arc::new(Mutex::new(running));
        let (updates, rx) = mpsc::channel();
        let (link, links) = mpsc::channel();
        let (accept, accepted) = mpsc::channel();
        let open = {
            let running = running.clone();
            move || {
                if !*running.lock().unwrap() {
                    return Err(io::ErrorKind::NotFound.into());
                }
                let (ours, theirs) = Stream::pair()?;
                accept.send(theirs).unwrap();
                Ok(ours)
            }
        };
        let worker = thread::spawn(move || {
            run(&rx, open, move |now| {
                let _ = link.send(now);
            });
        });
        Self {
            updates,
            links,
            accepted,
            running,
            worker,
        }
    }

    fn link(&self) -> Link {
        self.links.recv_timeout(LONG).unwrap()
    }

    fn accept(&self) -> Discord {
        let stream = self.accepted.recv_timeout(LONG).unwrap();
        stream.set_read_timeout(Some(LONG)).unwrap();
        let mut discord = Discord(stream);
        let (opcode, hello) = discord.receive();
        assert_eq!((opcode, &hello["client_id"]), (0, &json!(CLIENT_ID)));
        discord.send(1, &json!({ "cmd": "DISPATCH", "evt": "READY" }));
        discord
    }
}

fn show(place: &str) -> Update {
    Update::Show(Status {
        details: Some(place.to_owned()),
        state: None,
        large: None,
        small: None,
        since: None,
    })
}

#[test]
fn comes_back_after_discord_restarts() {
    let setup = Setup::new(true);
    setup.updates.send(show("Liyue")).unwrap();
    let mut discord = setup.accept();
    assert_eq!(setup.link(), Link::Connected);
    assert_eq!(discord.activity()["details"], "Liyue");

    *setup.running.lock().unwrap() = false;
    drop(discord);
    assert_eq!(setup.link(), Link::Searching);

    // The activity is the same: nothing new to send, and yet it must come back.
    *setup.running.lock().unwrap() = true;
    let mut discord = setup.accept();
    assert_eq!(setup.link(), Link::Connected);
    assert_eq!(discord.activity()["details"], "Liyue");
}

#[test]
fn turning_it_off_clears_the_activity_and_leaves() {
    let setup = Setup::new(true);
    setup.updates.send(show("Liyue")).unwrap();
    let mut discord = setup.accept();
    assert_eq!(setup.link(), Link::Connected);
    discord.activity();

    setup.updates.send(Update::Off).unwrap();
    assert_eq!(discord.activity(), Value::Null);
    assert_eq!(discord.receive().0, CLOSE);
    assert_eq!(setup.link(), Link::Off);

    // Back on: a new connection.
    setup.updates.send(show("Liyue")).unwrap();
    assert_eq!(setup.accept().activity()["details"], "Liyue");
}

#[test]
fn answers_pings_and_stays_connected_without_an_activity() {
    let setup = Setup::new(true);
    setup.updates.send(Update::Idle).unwrap();
    let mut discord = setup.accept();
    assert_eq!(setup.link(), Link::Connected);

    discord.send(PING, &json!({ "n": 1 }));
    assert_eq!(discord.receive(), (u32::from(PONG), json!({ "n": 1 })));

    drop(setup.updates);
    assert_eq!(discord.activity(), Value::Null);
    assert_eq!(discord.receive().0, CLOSE);
    setup.worker.join().unwrap();
}

#[test]
fn a_refused_activity_keeps_the_connection() {
    let setup = Setup::new(true);
    setup.updates.send(show("Liyue")).unwrap();
    let mut discord = setup.accept();
    discord.receive();
    discord.send(1, &json!({ "evt": "ERROR", "data": { "message": "no" } }));

    setup.updates.send(show("Mondstadt")).unwrap();
    assert_eq!(discord.activity()["details"], "Mondstadt");
    assert_eq!(setup.link(), Link::Connected);
    assert!(setup.links.try_recv().is_err());
}
