//! The points that the player marked as found on the map of Teyvat.me, brought here when they ask
//! for it. Those include what they brought there from the official map.
//!
//! Only a personal token reads them, and it reads everything that the player has on the site: it
//! is forgotten at once, unless they chose to have their points read again by themselves. See
//! https://teyvat.me/developers/api.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use ureq::Agent;
use ureq::http::StatusCode;

use crate::export::teyvat::SITE;
use crate::map::MAPS;
use crate::map::ticks::Pasted;
use crate::online::web;

pub const TOKENS: &str = "https://teyvat.me/app/settings#api-tokens";
const TIMEOUT: Duration = Duration::from_secs(30);
const HEAVIEST: u64 = 4 * 1024 * 1024;

/// Reads everything the player has there.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

/// It must not end up in a message by accident.
impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(hidden)")
    }
}

impl Token {
    /// `None` if it does not look like one: nothing else may be sent.
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
        let valid = text.starts_with("gdt_pat_") && text.len() <= 200 && text.chars().all(plain);
        valid.then(|| Self(text.to_owned()))
    }

    /// To keep it, see `secret`.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The token is unknown, expired, or not for this.
    Token,
    /// None of the accounts it reads has this UID.
    Account,
    /// Nothing is marked there.
    Nothing,
    /// No connection, or an answer that is not understood.
    Site,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: T,
}

#[derive(Deserialize)]
struct Account {
    id: u64,
    uid: Option<String>,
}

#[derive(Deserialize)]
struct Marks {
    scenes: Vec<Scene>,
}

#[derive(Deserialize)]
struct Scene {
    scene: u64,
    marked: Vec<u64>,
}

/// Reads the points of one account, again and again: the site then only sends them when they
/// changed. It asks for 5 minutes between two readings.
pub struct Reader {
    address: String,
    agent: Agent,
    token: Token,
    uid: u64,
    /// The number of the account there.
    account: Option<u64>,
    /// How the site calls what it sent last.
    tag: Option<String>,
}

impl Reader {
    pub fn new(token: Token, uid: u64) -> Self {
        Self::at(format!("{SITE}/api/v1"), web::agent(TIMEOUT), token, uid)
    }

    /// A site on this computer, to try things without asking the real one.
    pub fn local(token: Token, uid: u64, port: u16) -> Self {
        let config = Agent::config_builder().timeout_global(Some(TIMEOUT));
        let agent = Agent::new_with_config(config.proxy(None).build());
        let address = format!("http://127.0.0.1:{port}/api/v1");
        Self::at(address, agent, token, uid)
    }

    fn at(address: String, agent: Agent, token: Token, uid: u64) -> Self {
        Self {
            address,
            agent,
            token,
            uid,
            account: None,
            tag: None,
        }
    }

    /// `None` if nothing changed since the last reading.
    pub fn read(&mut self) -> Result<Option<Pasted>, Failure> {
        let account = match self.account {
            Some(account) => account,
            None => self.find_account()?,
        };
        self.account = Some(account);
        let answer = self.get::<Marks>(&format!("/accounts/{account}/map-marks"));
        if answer.is_err() {
            // It may have been removed there, then made again.
            self.account = None;
        }
        let Some((marks, tag)) = answer? else {
            return Ok(None);
        };
        self.tag = tag;
        let points = on_the_official_map(marks);
        if points.is_empty() {
            return Err(Failure::Nothing);
        }
        Ok(Some(Pasted::of(points)))
    }

    fn find_account(&mut self) -> Result<u64, Failure> {
        self.tag = None;
        let answer = self.get::<Vec<Account>>("/accounts?limit=200")?;
        let (accounts, _) = answer.ok_or(Failure::Site)?;
        let uid = self.uid.to_string();
        let mut accounts = accounts.into_iter();
        let account = accounts.find(|a| a.uid.as_deref().map(str::trim) == Some(&uid));
        account.map(|a| a.id).ok_or(Failure::Account)
    }

    /// The answer and its tag, or `None` if it is still the one of `tag`.
    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<Option<(T, Option<String>)>, Failure> {
        let request = self.agent.get(format!("{}{path}", self.address));
        let mut request = request.header("Authorization", format!("Bearer {}", self.token.0));
        if let Some(tag) = &self.tag {
            request = request.header("If-None-Match", tag);
        }
        let mut answer = request.call().map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => Failure::Token,
            _ => Failure::Site,
        })?;
        if answer.status() == StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        let tag = answer.headers().get("ETag");
        let tag = tag.and_then(|tag| Some(tag.to_str().ok()?.to_owned()));
        let body = answer.body_mut().with_config().limit(HEAVIEST);
        let body = body.read_to_vec().map_err(|_| Failure::Site)?;
        let answer: Answer<T> = serde_json::from_slice(&body).map_err(|_| Failure::Site)?;
        Ok(Some((answer.data, tag)))
    }
}

/// By map of the official site. The points more recent than our table are left out.
fn on_the_official_map(marks: Marks) -> BTreeMap<u32, Vec<u64>> {
    let mut points: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
    for Scene { scene, marked } in marks.scenes {
        for number in marked {
            if let Some((map, point)) = OFFICIAL.get(&(scene, number)) {
                points.entry(*map).or_default().push(*point);
            }
        }
    }
    points
}

/// The map and the point on the official site, by scene and number on Teyvat.me.
static OFFICIAL: LazyLock<HashMap<(u64, u64), (u32, u64)>> = LazyLock::new(|| {
    let runs = include_str!("../../../../data/teyvat_marks.json");
    let runs: Vec<(u32, u64, u64, String)> = serde_json::from_str(runs).unwrap_or_default();
    let mut official = HashMap::new();
    let known = |map| MAPS.iter().any(|m| m.id == map);
    for (map, scene, first, steps) in runs.into_iter().filter(|run| known(run.0)) {
        let mut point = 0;
        for (number, step) in (first..).zip(steps.split(',')) {
            point += step.parse::<u64>().unwrap_or(0);
            official.insert((scene, number), (map, point));
        }
    }
    official
});

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    fn token() -> Token {
        Token::new(" gdt_pat_1_not-a-real-one\n").unwrap()
    }

    fn site(answers: &[(&str, &str)]) -> (u16, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answers: Vec<_> = answers
            .iter()
            .map(|(s, b)| (s.to_string(), b.to_string()))
            .collect();
        let site = thread::spawn(move || {
            let mut asked = Vec::new();
            for (status, body) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut lines = BufReader::new(stream);
                let mut head = Vec::new();
                loop {
                    let mut line = String::new();
                    lines.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    head.push(line.trim().to_owned());
                }
                let signed = head
                    .iter()
                    .any(|line| line.ends_with("Bearer gdt_pat_1_not-a-real-one"));
                assert!(signed);
                let known = head.iter().find(|line| line.starts_with("if-none-match"));
                asked.push(known.map_or(head[0].clone(), |tag| format!("{} {tag}", head[0])));
                let length = body.len();
                let head =
                    format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close");
                write!(lines.get_mut(), "{head}\r\n\r\n{body}").unwrap();
            }
            asked
        });
        (port, site)
    }

    fn ask_once(answers: &[(&str, &str)], uid: u64) -> (Result<Pasted, Failure>, Vec<String>) {
        let (port, site) = site(answers);
        let answer = Reader::local(token(), uid, port).read();
        (answer.map(Option::unwrap), site.join().unwrap())
    }

    const ACCOUNTS: &str = r#"{"data":[{"id":11,"name":"Paimon","uid":null},
        {"id":12,"name":"Lumine","uid":"700000001"}]}"#;

    #[test]
    fn finds_the_points_of_the_official_map() {
        // The first one of Teyvat and of the Chasm, and one that is not known yet.
        let marks = r#"{"data":{"scenes":[
            {"scene":3,"marked":[1,2,99999999],"updatedAt":"2026-12-30T00:00:00Z"},
            {"scene":6,"marked":[],"unreadable":true,"updatedAt":"2026-12-30T00:00:00Z"}]}}"#;
        let (points, asked) = ask_once(&[("200 OK", ACCOUNTS), ("200 OK", marks)], 700_000_001);
        assert_eq!(points.unwrap(), Pasted::of([(2, vec![5, 6])].into()));
        assert!(asked[0].starts_with("GET /api/v1/accounts?limit=200 "));
        assert!(asked[1].starts_with("GET /api/v1/accounts/12/map-marks "));
    }

    #[test]
    fn asks_again_only_for_what_changed() {
        let marks = r#"{"data":{"scenes":[{"scene":3,"marked":[1]}]}}"#;
        let (port, site) = site(&[
            ("200 OK", ACCOUNTS),
            ("200 OK\r\nETag: \"a\"", marks),
            ("304 Not Modified", ""),
            ("404 Not Found", "{}"),
            ("200 OK", ACCOUNTS),
            ("200 OK", marks),
        ]);
        let mut reader = Reader::local(token(), 700_000_001, port);
        assert!(reader.read().unwrap().is_some());
        assert_eq!(reader.read(), Ok(None));
        assert_eq!(reader.read(), Err(Failure::Site));
        assert!(reader.read().unwrap().is_some());
        let asked = site.join().unwrap();
        assert!(asked[2].ends_with(r#"if-none-match: "a""#), "{}", asked[2]);
        assert!(!asked[4].contains("if-none-match") && !asked[5].contains("if-none-match"));
    }

    #[test]
    fn says_why_nothing_came() {
        let failure = |answers: &[(&str, &str)], uid| ask_once(answers, uid).0.unwrap_err();
        let refused = ("401 Unauthorized", r#"{"code":"invalid_token"}"#);
        assert_eq!(failure(&[refused], 1), Failure::Token);
        assert_eq!(failure(&[("200 OK", ACCOUNTS)], 1), Failure::Account);
        assert_eq!(failure(&[("200 OK", "<html>")], 1), Failure::Site);
        let none = r#"{"data":{"scenes":[]}}"#;
        let answers = [("200 OK", ACCOUNTS), ("200 OK", none)];
        assert_eq!(failure(&answers, 700_000_001), Failure::Nothing);
    }

    #[test]
    fn knows_every_map() {
        assert_eq!(OFFICIAL.len(), 93_029);
        for map in &MAPS {
            assert!(
                OFFICIAL
                    .iter()
                    .any(|(at, on)| (at.0, on.0) == (map.scene, map.id))
            );
        }
    }

    #[test]
    fn a_token_is_nothing_else() {
        for wrong in ["", "gdt_uk_not-a-real-one", "hello", "gdt_pat_a b"] {
            assert!(Token::new(wrong).is_none());
        }
        assert_eq!(format!("{:?}", token()), "Token(hidden)");
    }
}
