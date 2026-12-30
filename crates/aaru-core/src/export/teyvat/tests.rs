use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;
use std::thread::JoinHandle;

use flate2::read::GzDecoder;
use serde_json::json;

use super::*;
use crate::export::leyline::Part;
use crate::export::leyline::tests::{account, roster, shared};

const KEY: &str = "gdt_uk_not-a-real-one";

fn whole() -> Shared {
    shared(&roster(), &account(), &Part::ALL)
}

/// The same account, with so much Mora.
fn with_mora(mora: u64) -> Shared {
    let mut json = serde_json::to_value(roster()).unwrap();
    json["wallet"]["202"] = json!(mora);
    shared(
        &serde_json::from_value(json).unwrap(),
        &account(),
        &Part::ALL,
    )
}

fn stored(live: Value) -> Result<Answer, Refusal> {
    let answer = json!({ "status": "created", "live": live });
    Ok(Answer::Stored(serde_json::from_value(answer).unwrap()))
}

fn followed(answer: Value) -> Result<Answer, Refusal> {
    Ok(Answer::Followed(serde_json::from_value(answer).unwrap()))
}

fn reason(message: Option<Message>) -> String {
    match message {
        Some(Message::File(file)) => file["gi_capture"]["reason"].as_str().unwrap().into(),
        Some(Message::Delta(delta)) => format!("delta {}", delta["seq"]),
        None => "nothing".into(),
    }
}

/// Answers one request, then gives its head and its content.
fn site(status: &'static str, answer: Value) -> (u16, JoinHandle<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            reader.read_line(&mut head).unwrap();
        }
        let length = head.lines().find_map(|line| {
            let (name, value) = line.split_once(": ")?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.parse().unwrap())
        });
        let mut body = vec![0; length.unwrap_or(0)];
        reader.read_exact(&mut body).unwrap();
        let answer = answer.to_string();
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\n\
                 Content-Length: {}\r\n\r\n{answer}",
            answer.len()
        )
        .unwrap();
        (head, body)
    });
    (port, served)
}

fn key() -> Key {
    Key::new(KEY).unwrap()
}

#[test]
fn a_key_never_shows() {
    assert_eq!(Key::new(&format!(" {KEY}\n")), Some(key()));
    for wrong in ["", "gdt_uk_a b", "gdt_é", "hunter2", "gdt_a\r\nx: y"] {
        assert_eq!(Key::new(wrong), None, "{wrong}");
    }
    assert!(!format!("{:?}", key()).contains("real"));
}

#[test]
fn a_file_goes_as_the_site_reads_it() {
    let answer = json!({
        "status": "created", "snapshotId": 4, "unknown": true,
        "account": { "id": 12, "name": "Main", "uid": "700000001", "created": false },
        "live": { "base": "k3", "watching": true },
    });
    let (port, served) = site("201 Created", answer);
    let mut sync = Sync::new().unwrap();
    let file = sync.next(0, false, &whole()).unwrap();
    let answer = Site::local(key(), port).send(&file).unwrap();
    let (head, body) = served.join().unwrap();
    assert!(head.starts_with("POST /api/genshin-accounts-public/import-by-key HTTP/1.1"));
    let head = head.to_lowercase();
    assert!(head.contains(&format!("x-import-key: {KEY}")));
    assert!(head.contains("content-encoding: gzip"));
    let mut text = String::new();
    GzDecoder::new(body.as_slice())
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(Message::File(serde_json::from_str(&text).unwrap()), file);
    assert!(!text.contains(KEY));
    let Answer::Stored(stored) = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(page(&stored.account.unwrap()), "https://teyvat.me/app/a/12");
}

#[test]
fn refusals_say_what_to_do() {
    let refused = |status, code: &str| {
        let answer = json!({ "error": { "code": code, "message": "Because" } });
        let (port, served) = site(status, answer);
        let refusal = Site::local(key(), port).owner().unwrap_err();
        let (head, _) = served.join().unwrap();
        assert!(head.starts_with("GET /api/genshin-accounts-public/verify-key "));
        refusal
    };
    assert!(matches!(
        refused("401 Unauthorized", "invalid_import_key"),
        Refusal::Key
    ));
    assert!(matches!(refused("409 Conflict", "resync"), Refusal::Resync));
    let tomorrow = refused("429 Too Many Requests", "daily_upload_limit");
    assert!(matches!(tomorrow, Refusal::Tomorrow));
    let later = refused("429 Too Many Requests", "rate_limited");
    assert!(matches!(later, Refusal::Later(_)));
    let Refusal::Never(why) = refused("422 Unprocessable Entity", "partial_capture") else {
        panic!();
    };
    assert_eq!(why, "422 Because");
    // Nobody there.
    assert!(matches!(
        Site::local(key(), 1).owner(),
        Err(Refusal::Later(_))
    ));
}

#[test]
fn once_per_login_without_the_deltas() {
    let mut sync = Sync::new().unwrap();
    assert_eq!(reason(sync.next(0, false, &whole())), "login");
    sync.answered(0, &stored(json!({ "base": "a" })));
    assert_eq!(reason(sync.next(60_000, false, &with_mora(2))), "nothing");
    sync.ask();
    assert_eq!(reason(sync.next(60_000, false, &with_mora(2))), "manual");
}

#[test]
fn deltas_follow_a_file() {
    let mut sync = Sync::new().unwrap();
    sync.next(0, true, &whole());
    sync.answered(0, &stored(json!({ "base": "a" })));
    assert_eq!(reason(sync.next(60_000, true, &whole())), "nothing");
    assert_eq!(reason(sync.next(14_999, true, &with_mora(2))), "nothing");
    assert_eq!(reason(sync.next(15_000, true, &with_mora(2))), "delta 1");
    sync.answered(15_000, &followed(json!({ "ok": true, "watching": true })));
    // Someone looks: sooner. And only what is new.
    let next = sync.next(20_000, true, &with_mora(3)).unwrap();
    let Message::Delta(delta) = next else {
        panic!("{next:?}");
    };
    assert_eq!((&delta["seq"], &delta["base"]), (&json!(2), &json!("a")));
    assert_eq!(delta["changes"], json!([["set", ["materials", "Mora"], 3]]));
    sync.answered(20_000, &followed(json!({ "ok": true, "collapse": true })));
    assert_eq!(reason(sync.next(20_000, true, &with_mora(3))), "collapse");
}

#[test]
fn the_same_delta_goes_again_after_a_failure() {
    let mut sync = Sync::new().unwrap();
    sync.next(0, true, &whole());
    sync.answered(0, &stored(json!({ "base": "a" })));
    let first = sync.next(20_000, true, &with_mora(2));
    sync.answered(20_000, &Err(Refusal::Later(String::new())));
    assert_eq!(sync.next(34_999, true, &with_mora(3)), None);
    assert_eq!(sync.next(35_000, true, &with_mora(3)), first);
    // It had been stored after all.
    sync.answered(
        35_000,
        &followed(json!({ "ok": true, "duplicate": true, "seq": 1 })),
    );
    assert_eq!(reason(sync.next(50_000, true, &with_mora(3))), "delta 2");
}

#[test]
fn a_site_that_is_lost_gets_a_file_but_not_in_a_loop() {
    let mut sync = Sync::new().unwrap();
    sync.next(0, true, &whole());
    sync.answered(0, &stored(json!({ "base": "a" })));
    sync.next(20_000, true, &with_mora(2));
    sync.answered(20_000, &Err(Refusal::Resync));
    assert_eq!(reason(sync.next(20_000, true, &with_mora(2))), "resync");
    sync.answered(20_000, &stored(json!({ "base": "b" })));
    sync.next(40_000, true, &with_mora(3));
    sync.answered(40_000, &Err(Refusal::Resync));
    assert_eq!(reason(sync.next(79_999, true, &with_mora(3))), "nothing");
    assert_eq!(reason(sync.next(80_000, true, &with_mora(3))), "resync");
}

#[test]
fn a_wrong_key_is_not_tried_again() {
    let mut sync = Sync::new().unwrap();
    sync.next(0, true, &whole());
    sync.answered(0, &Err(Refusal::Key));
    assert!(!sync.is_due(i64::MAX, true));
    sync.ask();
    assert_eq!(reason(sync.next(0, true, &whole())), "manual");
}

#[test]
fn a_key_of_another_account_is_noticed() {
    let owner = |uid: Option<&str>| Owner {
        uid: uid.map(str::to_owned),
        ..Owner::default()
    };
    assert!(owner(Some("700000002")).is_another(700_000_001));
    assert!(!owner(Some(" 700000001")).is_another(700_000_001));
    // For every account, or one that the site has never seen.
    assert!(!owner(None).is_another(1) && !owner(Some("")).is_another(1));
}
