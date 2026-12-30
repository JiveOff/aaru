//! The points that the player marked as found on the map of Teyvat.me, brought here once, when
//! they ask for it. Those include what they brought there from the official map.
//!
//! Only a personal token reads them, and it reads everything that the player has on the site:
//! it is used for two requests, then forgotten. See https://teyvat.me/developers/api.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use ureq::Agent;

use crate::map::MAPS;
use crate::teyvat::SITE;
use crate::ticks::Pasted;
use crate::web;

/// Where the player makes a token.
pub const TOKENS: &str = "https://teyvat.me/app/settings";
const TIMEOUT: Duration = Duration::from_secs(30);
const HEAVIEST: u64 = 4 * 1024 * 1024;

/// Reads everything the player has there.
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

/// What the player marked for this account.
pub fn ask(token: &Token, uid: u64) -> Result<Pasted, Failure> {
    ask_at(&format!("{SITE}/api/v1"), web::agent(TIMEOUT), token, uid)
}

/// The same, from a site on this computer.
#[cfg(any(test, debug_assertions))]
pub fn ask_locally(port: u16, token: &Token, uid: u64) -> Result<Pasted, Failure> {
    let config = Agent::config_builder().timeout_global(Some(TIMEOUT));
    let agent = Agent::new_with_config(config.proxy(None).build());
    let address = format!("http://127.0.0.1:{port}/api/v1");
    ask_at(&address, agent, token, uid)
}

fn ask_at(address: &str, agent: Agent, token: &Token, uid: u64) -> Result<Pasted, Failure> {
    let site = Site {
        address,
        agent,
        token,
    };
    let accounts: Vec<Account> = site.get("/accounts?limit=200")?;
    let uid = uid.to_string();
    let mut accounts = accounts.into_iter();
    let account = accounts.find(|a| a.uid.as_deref().map(str::trim) == Some(&uid));
    let account = account.ok_or(Failure::Account)?;
    let marks: Marks = site.get(&format!("/accounts/{}/map-marks", account.id))?;
    let points = on_the_official_map(marks);
    if points.is_empty() {
        return Err(Failure::Nothing);
    }
    Ok(Pasted::of(points))
}

struct Site<'a> {
    address: &'a str,
    agent: Agent,
    token: &'a Token,
}

impl Site<'_> {
    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
        let request = self.agent.get(format!("{}{path}", self.address));
        let request = request.header("Authorization", format!("Bearer {}", self.token.0));
        let mut answer = request.call().map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => Failure::Token,
            _ => Failure::Site,
        })?;
        let body = answer.body_mut().with_config().limit(HEAVIEST);
        let body = body.read_to_vec().map_err(|_| Failure::Site)?;
        let answer: Answer<T> = serde_json::from_slice(&body).map_err(|_| Failure::Site)?;
        Ok(answer.data)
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
    let runs = include_str!("../data/teyvat_marks.json");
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

    /// Answers each request in turn, and gives what they ask for.
    fn ask_once(answers: &[(&str, &str)], uid: u64) -> (Result<Pasted, Failure>, Vec<String>) {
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
                asked.push(head[0].clone());
                let length = body.len();
                let head =
                    format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close");
                write!(lines.get_mut(), "{head}\r\n\r\n{body}").unwrap();
            }
            asked
        });
        let answer = ask_locally(port, &token(), uid);
        (answer, site.join().unwrap())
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
