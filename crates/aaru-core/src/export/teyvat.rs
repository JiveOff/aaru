//! Sending the account to Teyvat.me, a fan site that follows it over time. Only when the
//! player turned it on, with a key that they made there. What is sent is in `leyline`.
//!
//! The site's contract: https://teyvat.me/developers, and `docs/plans/live-sync.md` in
//! github.com/tawan475/teyvat.me-tracker for the deltas.

use std::fmt;
use std::io::Write as _;
use std::time::Duration;

use anyhow::Result;
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use ureq::Agent;
use ureq::http::{Request, StatusCode};

use crate::export::leyline::{MOST_CHANGES, Reason, Shared};
use crate::local::server;
use crate::online::web;

pub const SITE: &str = "https://teyvat.me";
/// Where the player makes a key for all their accounts.
pub const KEYS: &str = "https://teyvat.me/app/settings";

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ANSWER: u64 = 256 * 1024;

/// Between two deltas, in milliseconds: what the site asks for, or when one of its pages
/// shows the account.
const SPACING: i64 = 15_000;
const WATCHED_SPACING: i64 = 5_000;
/// Before trying again, doubled each time up to the second.
const FIRST_WAIT: i64 = 15_000;
const LONGEST_WAIT: i64 = 120_000;
/// Files the site asked for, one after the other: more would be a mistake somewhere.
const ASKED_SPACING: i64 = 60_000;

/// The import key: whoever has it can write to the player's account there.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

/// It must not end up in a message by accident.
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(hidden)")
    }
}

impl Key {
    /// `None` if it does not look like one: anything may be in the clipboard, and it must not
    /// be sent.
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
        let valid = text.starts_with("gdt_") && text.len() <= 200 && text.chars().all(plain);
        valid.then(|| Self(text.to_owned()))
    }

    /// To keep it, see `secret`.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

/// The player's side of the site. A sign-in would only change `sign` and the addresses: the
/// same files go to `/irminsul/import` with a token. It takes an identifier of Aaru's own,
/// that the site does not give yet; the one of Teyvat.me Capture is not ours to use.
pub struct Site {
    address: String,
    agent: Agent,
    key: Key,
}

#[derive(Debug)]
pub enum Refusal {
    /// The key is unknown, or no longer allowed.
    Key,
    /// The site needs the whole file again.
    Resync,
    /// Later: too many requests, a failure of the site, no connection.
    Later(String),
    /// Too much for today.
    Tomorrow,
    /// This will not get better by trying again.
    Never(String),
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Owner {
    pub account_name: Option<String>,
    /// Of the account that the key is for, once the site knows it. A key for all the accounts
    /// of the player has none.
    pub uid: Option<String>,
}

impl Owner {
    /// Whether the key is for another account: the site would take this one all the same, in
    /// place of the other.
    pub fn is_another(&self, uid: u64) -> bool {
        let known = self.uid.as_deref().map(str::trim);
        known.is_some_and(|known| !known.is_empty() && known != uid.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stored {
    /// Which account it went to.
    pub account: Option<Destination>,
    /// Deltas may follow this file.
    live: Option<Live>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Destination {
    pub id: u64,
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Live {
    base: String,
    #[serde(default)]
    watching: bool,
}

/// Answer to a delta.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Followed {
    ok: bool,
    #[serde(default)]
    collapse: bool,
    #[serde(default)]
    watching: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Failure {
    error: FailureCode,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FailureCode {
    code: String,
    message: String,
}

impl Site {
    pub fn new(key: Key) -> Self {
        Self {
            address: format!("{SITE}/api"),
            agent: web::agent(TIMEOUT),
            key,
        }
    }

    /// A site on this computer, to try things without sending anything to the real one. In
    /// every build: the tests of the app also run on an optimized one.
    pub fn local(key: Key, port: u16) -> Self {
        Self {
            address: format!("http://127.0.0.1:{port}/api"),
            agent: Agent::new_with_config(
                Agent::config_builder()
                    .timeout_global(Some(TIMEOUT))
                    .proxy(None)
                    .build(),
            ),
            key,
        }
    }

    /// Whose key it is.
    pub fn owner(&self) -> Result<Owner, Refusal> {
        let request = Request::get(self.url("/genshin-accounts-public/verify-key"));
        let request = self.sign(request).body(());
        let request = request.map_err(|e| Refusal::Never(e.to_string()))?;
        let request = self.agent.configure_request(request);
        self.answer(self.agent.run(request.http_status_as_error(false).build()))
    }

    pub fn send(&self, message: &Message) -> Result<Answer, Refusal> {
        match message {
            Message::File(file) => {
                let path = "/genshin-accounts-public/import-by-key";
                self.post(path, file).map(Answer::Stored)
            }
            Message::Delta(delta) => {
                let path = "/irminsul/changes";
                self.post(path, delta).map(Answer::Followed)
            }
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.address)
    }

    fn sign(&self, request: ureq::http::request::Builder) -> ureq::http::request::Builder {
        request.header("x-import-key", &self.key.0)
    }

    /// Compressed: a file is about nine times smaller.
    fn post<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T, Refusal> {
        let body = compress(body).map_err(|e| Refusal::Never(format!("{e:#}")))?;
        let request = Request::post(self.url(path))
            .header("Content-Type", "application/json")
            .header("Content-Encoding", "gzip");
        let request = self.sign(request).body(body);
        let request = request.map_err(|e| Refusal::Never(e.to_string()))?;
        let request = self.agent.configure_request(request);
        self.answer(self.agent.run(request.http_status_as_error(false).build()))
    }

    #[expect(clippy::unused_self, reason = "reads like the rest")]
    fn answer<T: DeserializeOwned>(
        &self,
        answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<T, Refusal> {
        let mut answer = answer.map_err(|e| Refusal::Later(e.to_string()))?;
        let status = answer.status();
        let body = answer.body_mut().with_config().limit(MAX_ANSWER);
        let body = body
            .read_to_vec()
            .map_err(|e| Refusal::Later(e.to_string()))?;
        if status.is_success() {
            let answer = serde_json::from_slice(&body);
            return answer.map_err(|_| Refusal::Later("unexpected answer".into()));
        }
        let failure: Failure = serde_json::from_slice(&body).unwrap_or_default();
        Err(Refusal::new(status, &failure.error))
    }
}

impl Refusal {
    fn new(status: StatusCode, failure: &FailureCode) -> Self {
        // Its own words, for the player. Never longer than a line or two.
        let message = || {
            let said: String = failure.message.chars().take(200).collect();
            format!("{} {said}", status.as_u16()).trim_end().to_owned()
        };
        match (status.as_u16(), failure.code.as_str()) {
            (401 | 403, _) => Self::Key,
            (409, "resync") => Self::Resync,
            (429, "daily_live_limit" | "daily_upload_limit") => Self::Tomorrow,
            (408 | 429 | 500.., _) => Self::Later(message()),
            _ => Self::Never(message()),
        }
    }
}

fn compress(body: &Value) -> Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(body.to_string().as_bytes())?;
    Ok(encoder.finish()?)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    File(Value),
    Delta(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Stored(Stored),
    Followed(Followed),
}

/// What the site has of one login, and what to send it next. No clock nor network of its own.
pub struct Sync {
    session: String,
    /// The file to send, and why.
    wanted: Option<Reason>,
    journal: Option<Journal>,
    /// Sent, without an answer yet. The very same goes again if it fails: the site may have
    /// stored it, and would then ignore anything new under that number.
    waiting: Option<(Message, Shared)>,
    /// Nothing before.
    not_before: i64,
    wait: i64,
    /// When the last file that the site asked for went.
    asked_at: Option<i64>,
    /// Until the next login, or until the player asks.
    stopped: bool,
}

/// The deltas that follow a file.
struct Journal {
    base: String,
    /// Number of the last one stored.
    seq: u64,
    /// What the site has.
    known: Shared,
}

impl Sync {
    /// At each login.
    pub fn new() -> Result<Self> {
        Ok(Self {
            session: server::new_key()?,
            wanted: Some(Reason::Login),
            journal: None,
            waiting: None,
            not_before: 0,
            wait: FIRST_WAIT,
            asked_at: None,
            stopped: false,
        })
    }

    /// The player asks for the whole account to be sent now.
    pub fn ask(&mut self) {
        self.stopped = false;
        self.not_before = 0;
        self.wait = FIRST_WAIT;
        self.waiting = None;
        self.wanted = Some(Reason::Manual);
    }

    /// Nothing more goes until the player asks, or logs in again.
    pub fn stop(&mut self) {
        self.stopped = true;
        self.waiting = None;
    }

    /// Whether something must go even if the account has not changed.
    pub fn insists(&self) -> bool {
        self.wanted.is_some() || self.waiting.is_some()
    }

    /// Whether `next` could have something to send, before going through the account for it.
    pub fn is_due(&self, now: i64, live: bool) -> bool {
        !self.stopped
            && now >= self.not_before
            && (self.insists() || (live && self.journal.is_some()))
    }

    /// The next message, to be followed by `answered`. `live`: whether the player wants the
    /// deltas too.
    pub fn next(&mut self, now: i64, live: bool, shared: &Shared) -> Option<Message> {
        if !self.is_due(now, live) {
            return None;
        }
        if let Some((message, _)) = &self.waiting {
            return Some(message.clone());
        }
        let seq = self.journal.as_ref().map_or(0, |journal| journal.seq);
        let mut file = self.wanted;
        let mut delta = None;
        if file.is_none() {
            let journal = self.journal.as_ref()?;
            let changes = shared.changes(&journal.known);
            if changes.is_empty() {
                return None;
            }
            if changes.len() > MOST_CHANGES {
                file = Some(Reason::Resync);
            } else {
                let base = &journal.base;
                let next = shared.delta(&changes, &self.session, base, seq + 1, now);
                delta = Some(Message::Delta(next));
            }
        }
        let message = match file {
            Some(reason) => Message::File(shared.file(reason, &self.session, seq, now)),
            None => delta?,
        };
        self.waiting = Some((message.clone(), shared.clone()));
        Some(message)
    }

    pub fn answered(&mut self, now: i64, answer: &Result<Answer, Refusal>) {
        // Asked again meanwhile.
        let Some((message, shared)) = self.waiting.take() else {
            return;
        };
        match answer {
            Ok(answer) => {
                self.wait = FIRST_WAIT;
                self.not_before = now + SPACING;
                match answer {
                    Answer::Stored(stored) => self.stored(stored, shared),
                    Answer::Followed(followed) => self.followed(now, followed, shared),
                }
            }
            Err(Refusal::Resync) if matches!(message, Message::Delta(_)) => {
                self.want(now, Reason::Resync);
            }
            Err(Refusal::Later(_)) => {
                self.waiting = Some((message, shared));
                self.not_before = now + self.wait;
                self.wait = (self.wait * 2).min(LONGEST_WAIT);
            }
            // A delta that the site cannot take: the whole file says the same.
            Err(Refusal::Never(_)) if matches!(message, Message::Delta(_)) => {
                self.want(now, Reason::Resync);
            }
            Err(_) => self.stopped = true,
        }
    }

    fn stored(&mut self, stored: &Stored, known: Shared) {
        self.wanted = None;
        self.journal = stored.live.as_ref().map(|live| Journal {
            base: live.base.clone(),
            seq: 0,
            known,
        });
        if stored.live.as_ref().is_some_and(|live| live.watching) {
            self.not_before += WATCHED_SPACING - SPACING;
        }
    }

    fn followed(&mut self, now: i64, followed: &Followed, known: Shared) {
        // The site does not follow this account live.
        if !followed.ok {
            self.journal = None;
            return;
        }
        if let Some(journal) = &mut self.journal {
            journal.seq += 1;
            journal.known = known;
        }
        if followed.watching {
            self.not_before = now + WATCHED_SPACING;
        }
        if followed.collapse {
            self.want(now, Reason::Collapse);
        }
    }

    /// The site wants the whole file.
    fn want(&mut self, now: i64, reason: Reason) {
        let soonest = self.asked_at.map_or(now, |at| at + ASKED_SPACING);
        self.not_before = soonest.max(now);
        self.asked_at = Some(self.not_before);
        self.wanted = Some(reason);
    }
}

/// The page of the account that a file went to.
pub fn page(destination: &Destination) -> String {
    format!("{SITE}/app/a/{}", destination.id)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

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
}
