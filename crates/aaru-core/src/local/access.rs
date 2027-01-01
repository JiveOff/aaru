//! Who may read what Aaru gives to other tools: a tool asks, the player accepts or refuses, and
//! each accepted tool gets a key of its own. See "Asking for access" in `docs/http.md`.
//!
//! What a tool says of itself is never checked: only the address of a web page is known for sure.

pub mod identity;
mod peer;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use self::identity::Master;
pub use self::peer::program;
use super::server::new_key;

/// How long the player has to answer.
pub const EXPIRES: Duration = Duration::from_secs(10 * 60);
/// A tool that no longer asks for the answer is gone. Browsers let a hidden page look only once
/// a minute.
const GONE: Duration = Duration::from_secs(90);
/// After a refusal, for that site, or for all programs: their name proves nothing.
const QUIET: Duration = Duration::from_secs(10 * 60);
const MAX_WAITING: usize = 3;
const MAX_NAME: usize = 40;
const MAX_DESCRIPTION: usize = 160;
/// Without those that look alike.
const LETTERS: &[u8] = b"ACDEFGHJKMNPQRTUVWXY34679";
const CODE: usize = 4;
/// The file is not written again for less.
const SEEN_EVERY: i64 = 60 * 60;

/// Where a request comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The origin of a web page, given by the browser.
    Site(String),
    /// The name of its file, empty if the system did not tell.
    Program(String),
}

impl Source {
    /// `None` for a page that has no address of its own: any site can make one.
    pub fn new(origin: Option<&str>, program: impl FnOnce() -> Option<String>) -> Option<Self> {
        match origin {
            None => Some(Self::Program(program().unwrap_or_default())),
            Some(origin) => {
                let (_, host) = origin.split_once("://")?;
                (!host.is_empty()).then(|| Self::Site(origin.to_owned()))
            }
        }
    }

    fn is_from(&self, origin: Option<&str>) -> bool {
        match self {
            Self::Site(site) => origin == Some(site),
            Self::Program(_) => true,
        }
    }

    fn is_alike(&self, other: &Self) -> bool {
        self == other || matches!((self, other), (Self::Program(_), Self::Program(_)))
    }
}

/// A tool that the player accepted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// In Unix seconds, like `seen`.
    pub since: i64,
    pub seen: i64,
    /// Of its key, which is not kept.
    pub hash: String,
    /// What Aaru proves to it, see `identity`. Empty if the secret behind it could not be kept.
    #[serde(default)]
    pub identity: String,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub number: u64,
    pub name: String,
    pub description: String,
    pub source: Source,
    pub code: String,
}

/// What a tool gets for its request.
#[derive(Debug, PartialEq, Eq)]
pub struct Asked {
    /// To follow this request, and nothing else.
    pub request: String,
    pub code: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    NoName,
    Blocked,
    /// To ask again after that.
    TooMany(Duration),
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Pending,
    Allowed { key: String, identity: String },
    Denied,
}

struct Request {
    waiting: Waiting,
    token: String,
    asked: Instant,
    looked: Instant,
    answer: Answer,
}

impl Request {
    fn is_over(&self, now: Instant) -> bool {
        now.duration_since(self.asked) >= EXPIRES || now.duration_since(self.looked) >= GONE
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    blocked: Vec<String>,
    apps: Vec<App>,
}

#[derive(Default)]
struct State {
    kept: Kept,
    requests: Vec<Request>,
    refused: Vec<(Source, Instant)>,
    next: u64,
    version: u64,
}

/// Gives the secret behind the identities, and makes it the first time.
pub type FindMaster = Box<dyn Fn() -> Option<Master> + Send + Sync>;

/// Outlives the server, which starts again with each setting.
#[derive(Default)]
pub struct Access {
    path: Option<PathBuf>,
    master: Option<FindMaster>,
    state: Mutex<State>,
}

impl Access {
    /// Without a path, nothing is kept.
    pub fn open(path: Option<PathBuf>, master: FindMaster) -> Self {
        let text = path.as_ref().and_then(|path| fs::read_to_string(path).ok());
        let kept = text.map(|text| toml::from_str(&text));
        let kept = kept.transpose().unwrap_or_else(|e| {
            tracing::warn!("accepted tools not read: {e}");
            None
        });
        Self {
            path,
            master: Some(master),
            state: Mutex::new(State {
                kept: kept.unwrap_or_default(),
                ..Default::default()
            }),
        }
    }

    pub fn ask(&self, name: &str, description: &str, source: Source) -> Result<Asked, Refusal> {
        self.ask_at(name, description, source, Instant::now())
    }

    fn ask_at(
        &self,
        name: &str,
        description: &str,
        source: Source,
        now: Instant,
    ) -> Result<Asked, Refusal> {
        let name = clean(name, MAX_NAME);
        if name.is_empty() {
            return Err(Refusal::NoName);
        }
        let mut state = self.state();
        if let Source::Site(site) = &source
            && state.kept.blocked.contains(site)
        {
            return Err(Refusal::Blocked);
        }
        state.forget(now);
        let refused = state.refused.iter().find(|(s, _)| s.is_alike(&source));
        if let Some((_, at)) = refused {
            return Err(Refusal::TooMany(QUIET - now.duration_since(*at)));
        }
        // A page loaded again, or a script started again. Never under the player's mouse: this
        // is another request, with another number.
        state.requests.retain(|request| {
            let waiting = &request.waiting;
            let again = match &source {
                Source::Site(_) => waiting.source == source,
                Source::Program(_) => waiting.source == source && waiting.name == name,
            };
            !again || request.answer != Answer::Pending
        });
        let pending = |r: &&Request| r.answer == Answer::Pending;
        if state.requests.iter().filter(pending).count() >= MAX_WAITING {
            return Err(Refusal::TooMany(GONE));
        }
        let token = new_key().map_err(|_| Refusal::Failed)?;
        let code = loop {
            let code = code().ok_or(Refusal::Failed)?;
            if state.requests.iter().all(|r| r.waiting.code != code) {
                break code;
            }
        };
        state.next += 1;
        let waiting = Waiting {
            number: state.next,
            name,
            description: clean(description, MAX_DESCRIPTION),
            source,
            code: code.clone(),
        };
        state.requests.push(Request {
            waiting,
            token: token.clone(),
            asked: now,
            looked: now,
            answer: Answer::Pending,
        });
        state.version += 1;
        Ok(Asked {
            request: token,
            code,
        })
    }

    /// `None` once it expired.
    pub fn follow(&self, token: &str, origin: Option<&str>) -> Option<Answer> {
        self.follow_at(token, origin, Instant::now())
    }

    fn follow_at(&self, token: &str, origin: Option<&str>, now: Instant) -> Option<Answer> {
        let mut state = self.state();
        state.forget(now);
        let mut requests = state.requests.iter_mut();
        let request = requests.find(|r| r.token == token && r.waiting.source.is_from(origin))?;
        request.looked = now;
        Some(request.answer.clone())
    }

    /// The hash of the tool that has this key, if it may come from there.
    pub fn admits(&self, key: &str, origin: Option<&str>) -> Option<String> {
        let hash = hash(key);
        let now = Local::now().timestamp();
        let mut state = self.state();
        let mut apps = state.kept.apps.iter_mut();
        let app = apps.find(|app| app.hash == hash && app.source.is_from(origin))?;
        let late = now - app.seen >= SEEN_EVERY;
        if late {
            app.seen = now;
        }
        // It has its key: no need to give it again.
        let used =
            |r: &Request| matches!(&r.answer, Answer::Allowed { key: given, .. } if given == key);
        state.requests.retain(|request| !used(request));
        if late {
            state.version += 1;
            self.save(&state.kept);
        }
        Some(hash)
    }

    /// Signs the challenge of a tool that knows Aaru under this identity. `None` if no accepted
    /// tool does.
    pub fn prove(&self, identity: &str, challenge: &str, origin: Option<&str>) -> Option<String> {
        let (source, name) = {
            let state = self.state();
            let mut apps = state.kept.apps.iter();
            let app = apps.find(|app| {
                !identity.is_empty() && app.identity == identity && app.source.is_from(origin)
            })?;
            (app.source.clone(), app.name.clone())
        };
        let key = self.master()?.key_for(&source, &name);
        // The secret is not the one of that time.
        (identity::of(&key) == identity).then(|| identity::sign(&key, challenge))
    }

    fn master(&self) -> Option<Master> {
        self.master.as_ref().and_then(|find| find())
    }

    pub fn has(&self, hash: &str) -> bool {
        self.state().kept.apps.iter().any(|app| app.hash == hash)
    }

    /// Goes up with every change that shows.
    pub fn version(&self) -> u64 {
        let mut state = self.state();
        state.forget(Instant::now());
        state.version
    }

    /// Oldest first.
    pub fn waiting(&self) -> Vec<Waiting> {
        let state = self.state();
        let pending = state.requests.iter();
        let pending = pending.filter(|r| r.answer == Answer::Pending);
        pending.map(|r| r.waiting.clone()).collect()
    }

    pub fn apps(&self) -> Vec<App> {
        self.state().kept.apps.clone()
    }

    pub fn blocked(&self) -> Vec<String> {
        self.state().kept.blocked.clone()
    }

    /// Nothing happens if this request is over.
    pub fn accept(&self, number: u64) -> Result<()> {
        let key = new_key()?;
        let now = Local::now().timestamp();
        let mut state = self.state();
        let Some(request) = state.pending(number) else {
            return Ok(());
        };
        let Waiting {
            name,
            description,
            source,
            ..
        } = request.waiting.clone();
        let hash = hash(&key);
        let master = self.master();
        let identity = master.map(|master| identity::of(&master.key_for(&source, &name)));
        let identity = identity.unwrap_or_default();
        request.answer = Answer::Allowed {
            key,
            identity: identity.clone(),
        };
        state.kept.apps.push(App {
            name,
            description,
            since: now,
            seen: now,
            hash,
            identity,
            source,
        });
        state.version += 1;
        self.save(&state.kept);
        Ok(())
    }

    pub fn refuse(&self, number: u64) {
        self.refuse_at(number, Instant::now());
    }

    fn refuse_at(&self, number: u64, now: Instant) {
        let mut state = self.state();
        if let Some(request) = state.pending(number) {
            request.answer = Answer::Denied;
            let source = request.waiting.source.clone();
            state.refused.push((source, now));
            state.version += 1;
        }
    }

    /// Refuses, and this site cannot ask again.
    pub fn block(&self, number: u64) {
        let mut state = self.state();
        let Some(request) = state.pending(number) else {
            return;
        };
        if let Source::Site(site) = &request.waiting.source {
            let site = site.clone();
            request.answer = Answer::Denied;
            state.kept.blocked.push(site);
            state.version += 1;
            self.save(&state.kept);
        }
    }

    pub fn unblock(&self, site: &str) {
        let mut state = self.state();
        state.kept.blocked.retain(|blocked| blocked != site);
        state.version += 1;
        self.save(&state.kept);
    }

    /// `Server::disconnect` must follow.
    pub fn revoke(&self, hash: &str) {
        let mut state = self.state();
        state.kept.apps.retain(|app| app.hash != hash);
        state.version += 1;
        self.save(&state.kept);
    }

    /// Nobody can follow them any more.
    pub fn forget_requests(&self) {
        let mut state = self.state();
        state.requests.clear();
        state.version += 1;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, kept: &Kept) {
        let Some(path) = &self.path else {
            return;
        };
        let saved = toml::to_string_pretty(kept).map_err(anyhow::Error::from);
        let saved = saved.and_then(|text| {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            let partial = path.with_extension("partial");
            fs::write(&partial, text)?;
            Ok(fs::rename(&partial, path)?)
        });
        if let Err(e) = saved {
            tracing::warn!("accepted tools not saved: {e:#}");
        }
    }
}

impl State {
    fn forget(&mut self, now: Instant) {
        let before = self.requests.len();
        self.requests.retain(|request| !request.is_over(now));
        if self.requests.len() != before {
            self.version += 1;
        }
        self.refused
            .retain(|(_, at)| now.duration_since(*at) < QUIET);
    }

    fn pending(&mut self, number: u64) -> Option<&mut Request> {
        let mut requests = self.requests.iter_mut();
        requests.find(|r| r.waiting.number == number && r.answer == Answer::Pending)
    }
}

/// On one line, without what could hide or turn around the text beside it.
fn clean(text: &str, most: usize) -> String {
    let hides = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let text = text.replace(hides, " ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most {
        return text;
    }
    text.chars().take(most - 1).chain(['…']).collect()
}

fn code() -> Option<String> {
    let mut bytes = [0; CODE];
    getrandom::fill(&mut bytes).ok()?;
    let letter = |b: &u8| char::from(LETTERS[usize::from(*b) % LETTERS.len()]);
    Some(bytes.iter().map(letter).collect())
}

/// A key is random: it needs no slow hash.
fn hash(key: &str) -> String {
    let hash = Sha256::digest(key.as_bytes());
    hash.iter().map(|b| format!("{b:02x}")).collect()
}
