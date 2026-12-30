//! Reads the wish history from the game's own web service.
//!
//! The history shown in game is a web page. Its address, left in the cache of
//! the game's browser, holds a key valid for one day that gives access to the
//! wishes. That key must never be logged, saved, or sent anywhere but to the
//! game's servers.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::online::web;
use crate::wishes::web_key::WebKey;
use crate::wishes::wish_files::{self, Account};
use crate::wishes::{self, Banner, History};

#[cfg(target_os = "linux")]
pub mod wine;

/// The service refuses calls that come too fast.
pub(crate) const PAUSE: Duration = Duration::from_millis(400);
const RETRY_AFTER: Duration = Duration::from_secs(3);
const TRIES: usize = 5;
/// Also the most the service gives.
const PAGE: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The game never ran on this computer.
    NoGame,
    /// The history was not opened in game.
    NoLink,
    /// The history was opened too long ago.
    Expired,
    Offline,
    TooFast,
    /// The service answered something else, with its code if there is one.
    Refused(Option<i64>),
    /// This account has no wish on record.
    Empty,
    /// What was read before cannot be opened, so nothing new is kept.
    Saved,
}

/// Address of the history, key included. `Debug` hides it on purpose.
#[derive(Clone, PartialEq, Eq)]
pub struct Link(String);

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Link(hidden)")
    }
}

impl Link {
    /// `None` if this is not the history's address on the game's servers.
    fn new(url: &str) -> Option<Self> {
        let host = url.strip_prefix("https://")?.split(['/', '?']).next()?;
        let official = [".hoyoverse.com", ".mihoyo.com"];
        let log = ["getGachaLog", "getLdGachaLog"];
        let link = Self(url.to_owned());
        (official.iter().any(|end| host.ends_with(end))
            && log.iter().any(|name| url.contains(name))
            && link.key().is_some())
        .then_some(link)
    }

    /// The same history, with a key read in the game's packets.
    pub fn with(key: &WebKey) -> Self {
        Self(key.address("/gacha_info/api/getGachaLog"))
    }

    /// The address itself, to be pasted into another tool.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    fn parameters(&self) -> impl Iterator<Item = (&str, &str)> {
        let query = self.0.split_once('?').map_or("", |(_, query)| query);
        let query = query.split('#').next().unwrap_or_default();
        query.split('&').filter_map(|pair| pair.split_once('='))
    }

    fn key(&self) -> Option<&str> {
        self.parameters()
            .find_map(|(name, value)| (name == "authkey").then_some(value))
    }

    /// Always sent to a fixed host, whatever the cache says.
    fn page(&self, banner: Banner, after: u64) -> String {
        let host = if self.0.contains(".mihoyo.com/") {
            "public-operation-hk4e.mihoyo.com"
        } else {
            "public-operation-hk4e-sg.hoyoverse.com"
        };
        let mut url = format!("https://{host}/gacha_info/api/getGachaLog?");
        for (name, value) in self.parameters() {
            if matches!(name, "authkey" | "authkey_ver" | "sign_type") {
                url += &format!("{name}={value}&");
            }
        }
        let banner = banner.code();
        url + &format!("lang=en&size={PAGE}&gacha_type={banner}&end_id={after}")
    }
}

/// Addresses found in the game's cache, latest first, one per key.
pub fn links() -> Result<Vec<Link>, Problem> {
    let game = installed().ok_or(Problem::NoGame)?;
    let cache = latest_cache(&game.join("webCaches")).ok_or(Problem::NoLink)?;
    let cache = fs::read(cache).map_err(|_| Problem::NoLink)?;
    let links = links_in(&String::from_utf8_lossy(&cache));
    if links.is_empty() {
        return Err(Problem::NoLink);
    }
    Ok(links)
}

/// Whether the game's folder is found, on this computer.
pub fn finds_game() -> bool {
    installed().is_some()
}

/// The game's folder, on this computer.
#[cfg(not(target_os = "linux"))]
fn installed() -> Option<PathBuf> {
    let user = PathBuf::from(std::env::var_os("USERPROFILE")?);
    logs(&user)
        .filter_map(|log| fs::read(log).ok())
        .find_map(|log| game_folder(&String::from_utf8_lossy(&log)))
}

/// The game's folder, wherever the player's launcher put it.
#[cfg(target_os = "linux")]
fn installed() -> Option<PathBuf> {
    wine::installed()
}

/// Where the game writes its own path, for a user of Windows.
fn logs(user: &Path) -> impl Iterator<Item = PathBuf> {
    let folder = user.join("AppData/LocalLow/miHoYo");
    ["Genshin Impact", "原神"]
        .map(|name| folder.join(name).join("output_log.txt"))
        .into_iter()
}

/// The game writes its own path when it starts.
fn game_folder(log: &str) -> Option<PathBuf> {
    log.lines().find_map(|line| {
        let end = ["GenshinImpact_Data", "YuanShen_Data"]
            .iter()
            .find_map(|name| Some(line.find(name)? + name.len()))?;
        // From the drive letter on.
        let path = &line[..end];
        let drive = path.rfind(":/").or_else(|| path.rfind(":\\"))?;
        let start = path[..drive].char_indices().last()?.0;
        Some(PathBuf::from(&path[start..]))
    })
}

/// The browser gets a new folder with each of its versions.
fn latest_cache(folder: &Path) -> Option<PathBuf> {
    let versions = fs::read_dir(folder).ok()?.flatten();
    let caches = versions.map(|v| v.path().join("Cache/Cache_Data/data_2"));
    let dated = caches.filter_map(|path| {
        let at: SystemTime = path.metadata().ok()?.modified().ok()?;
        Some((at, path))
    });
    dated.max().map(|(_, path)| path)
}

fn links_in(cache: &str) -> Vec<Link> {
    let mut links: Vec<Link> = Vec::new();
    for entry in cache.split("1/0/").skip(1) {
        let url = entry.split(['\0', '\u{fffd}']).next().unwrap_or_default();
        links.extend(Link::new(url));
    }
    links.reverse();
    let mut kept: Vec<Link> = Vec::new();
    for link in links {
        if kept.iter().all(|k| k.key() != link.key()) {
            kept.push(link);
        }
    }
    kept
}

/// Calls the service. `ask` fetches an address, `pause` waits.
pub struct Service<A, P> {
    pub ask: A,
    pub pause: P,
}

impl<A, P> Service<A, P>
where
    A: FnMut(&str) -> Result<Value, Problem>,
    P: FnMut(Duration),
{
    /// The first link whose key still works.
    pub fn working(&mut self, links: Vec<Link>) -> Result<Link, Problem> {
        for link in links {
            match self.page(&link, Banner::Character, 0) {
                Ok(_) => return Ok(link),
                Err(Problem::Expired) => {}
                Err(problem) => return Err(problem),
            }
        }
        Err(Problem::Expired)
    }

    /// Everything that is not saved yet; `saved` gives an account's wishes. All
    /// banners or none: a gap left in the middle would never be filled later.
    pub fn read(
        &mut self,
        link: &Link,
        saved: impl Fn(u64) -> History,
        mut progress: impl FnMut(usize),
    ) -> Result<Account, Problem> {
        let mut account: Option<Account> = None;
        let mut history = History::default();
        let mut count = 0;
        for banner in Banner::ALL {
            let mut after = 0;
            loop {
                let data = self.page(link, banner, after)?;
                let list = data["list"].as_array().ok_or(Problem::Refused(None))?;
                let Some(first) = list.first() else {
                    break;
                };
                let uid = first["uid"].as_str().and_then(|uid| uid.parse().ok());
                let uid = uid.ok_or(Problem::Refused(None))?;
                if account.is_none() {
                    history = saved(uid);
                }
                let account = account.get_or_insert_with(|| Account {
                    uid,
                    timezone: match data["region"].as_str() {
                        Some("os_usa") => -5,
                        Some("os_euro") => 1,
                        Some(_) => 8,
                        None => wishes::timezone(uid),
                    },
                    wishes: Vec::new(),
                });
                let known = history.newest(banner);
                let mut reached = false;
                for entry in list {
                    let wish = wish_files::record(entry).map_err(|_| Problem::Refused(None))?;
                    if known.is_some_and(|known| wish.id <= known) {
                        reached = true;
                        break;
                    }
                    // The same page again would loop forever.
                    if !wish.is_real() || (after != 0 && wish.id >= after) {
                        return Err(Problem::Refused(None));
                    }
                    after = wish.id;
                    account.wishes.push(wish);
                    count += 1;
                }
                progress(count);
                if reached || list.len() < PAGE {
                    break;
                }
                (self.pause)(PAUSE);
            }
            (self.pause)(PAUSE);
        }
        account.ok_or(Problem::Empty)
    }

    fn page(&mut self, link: &Link, banner: Banner, after: u64) -> Result<Value, Problem> {
        self.call(&link.page(banner, after))
    }

    /// The data of an answer.
    pub(crate) fn call(&mut self, url: &str) -> Result<Value, Problem> {
        for _ in 0..TRIES {
            let mut answer = (self.ask)(url)?;
            match answer["retcode"].as_i64() {
                Some(0) => return Ok(answer["data"].take()),
                Some(-100 | -101) => return Err(Problem::Expired),
                Some(-110) => (self.pause)(RETRY_AFTER),
                code => return Err(Problem::Refused(code)),
            }
        }
        Err(Problem::TooFast)
    }
}

/// Asks the game's servers. Errors are reduced to `Problem`, because the
/// library's own messages may contain the address.
pub fn online() -> Service<impl FnMut(&str) -> Result<Value, Problem>, impl FnMut(Duration)> {
    let agent = web::agent(Duration::from_secs(20));
    Service {
        ask: move |url: &str| {
            let mut answer = agent.get(url).call().map_err(|e| match e {
                ureq::Error::StatusCode(code) => Problem::Refused(Some(code.into())),
                _ => Problem::Offline,
            })?;
            let text = answer.body_mut().read_to_string();
            let text = text.map_err(|_| Problem::Offline)?;
            serde_json::from_str(&text).map_err(|_| Problem::Refused(None))
        },
        pause: std::thread::sleep,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const KEY: &str = "ab%2Bcd%3D%3D";
    const FIRST: u64 = 1_700_000_000_000_000_000;

    fn url(key: &str) -> String {
        format!(
            "https://public-operation-hk4e-sg.hoyoverse.com/gacha_info/api/getGachaLog\
             ?win_mode=fullscreen&authkey_ver=1&sign_type=2&authkey={key}&game_biz=hk4e_global\
             &gacha_type=301&page=1&size=5&end_id=0"
        )
    }

    fn link() -> Link {
        Link::new(&url(KEY)).unwrap()
    }

    #[test]
    fn finds_the_game_in_its_log() {
        let folder = |log| game_folder(log).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(
            folder(
                "Warmup\nLoading from D:/Games/Genshin Impact game/GenshinImpact_Data/StreamingAssets"
            ),
            Some("D:/Games/Genshin Impact game/GenshinImpact_Data".into())
        );
        assert_eq!(
            folder(r"path: C:\Jeux été\YuanShen_Data\x"),
            Some(r"C:\Jeux été\YuanShen_Data".into())
        );
        assert_eq!(folder("nothing here"), None);
    }

    #[test]
    fn finds_links_in_the_cache_latest_first() {
        let cache = format!(
            "junk\0{0}1/0/{1}\0\0junk1/0/https://example.com/getGachaLog?authkey=x\0\
             1/0/{2}\0\u{fffd}1/0/{2}\0 1/0/https://a.hoyoverse.com/other?authkey=y\0",
            "\u{fffd}",
            url("old"),
            url("new")
        );
        let found = links_in(&cache);
        let keys: Vec<_> = found.iter().map(|l| l.key().unwrap()).collect();
        assert_eq!(keys, ["new", "old"]);
    }

    #[test]
    fn the_key_only_goes_to_the_games_servers_and_never_shows() {
        assert_eq!(format!("{:?}", link()), "Link(hidden)");
        assert!(Link::new("https://hoyoverse.com.evil.net/getGachaLog?authkey=x").is_none());
        assert!(Link::new("http://a.hoyoverse.com/getGachaLog?authkey=x").is_none());
        let page = link().page(Banner::Weapon, 7);
        assert_eq!(
            page,
            format!(
                "https://public-operation-hk4e-sg.hoyoverse.com/gacha_info/api/getGachaLog\
                 ?authkey_ver=1&sign_type=2&authkey={KEY}&lang=en&size=20&gacha_type=302&end_id=7"
            )
        );
    }

    /// A service holding `count` character wishes, that complains once.
    fn fake(count: u64) -> impl FnMut(&str) -> Result<Value, Problem> {
        let mut busy = true;
        move |url| {
            if std::mem::take(&mut busy) {
                return Ok(json!({ "retcode": -110, "message": "visit too frequently" }));
            }
            let value = |name: &str| {
                let (_, rest) = url.split_once(&format!("&{name}=")).unwrap();
                rest.split('&').next().unwrap().parse::<u64>().unwrap()
            };
            let end = match value("end_id") {
                0 => FIRST + count,
                id => id,
            };
            let ids = (FIRST..end).rev().take(PAGE);
            let list: Vec<Value> = ids
                .filter(|_| value("gacha_type") == 301)
                .map(|id| {
                    json!({ "uid": "700000001", "gacha_type": "301", "item_id": "",
                            "time": "2024-01-02 03:04:05", "name": "Cool Steel",
                            "rank_type": "3", "id": id.to_string() })
                })
                .collect();
            Ok(json!({ "retcode": 0, "data": { "list": list, "region": "os_euro" } }))
        }
    }

    #[test]
    fn reads_every_page_then_only_what_is_new() {
        let mut history = History::default();
        for (count, expected) in [(45, 45), (45, 0), (48, 3)] {
            let mut service = Service {
                ask: fake(count),
                pause: |_| {},
            };
            let account = service.read(&link(), |_| history.clone(), |_| {}).unwrap();
            assert_eq!((account.uid, account.timezone), (700_000_001, 1));
            assert_eq!(history.merge(account.wishes), expected);
        }
        assert_eq!(history.wishes.len(), 48);
        assert_eq!(history.wishes[0].item, 11301);
    }

    #[test]
    fn a_key_from_the_packets_gives_the_same_link() {
        let link = Link::with(&WebKey::test("ab+cd=="));
        assert_eq!(link.key(), Some(KEY));
        assert_eq!(Link::new(link.reveal()), Some(link));
    }

    #[test]
    fn skips_expired_keys() {
        let mut service = Service {
            ask: |url: &str| {
                let old = url.contains("authkey=old&");
                Ok(json!({ "retcode": if old { -101 } else { 0 }, "data": { "list": [] } }))
            },
            pause: |_| {},
        };
        let old = Link::new(&url("old")).unwrap();
        assert_eq!(service.working(vec![old.clone(), link()]), Ok(link()));
        assert_eq!(service.working(vec![old]), Err(Problem::Expired));
        let none = service.read(&link(), |_| History::default(), |_| {});
        assert_eq!(none, Err(Problem::Empty));
    }
}
