//! The routes that players publish on Qiqi's Notebook, <https://qiqis-notebook.com>.
//!
//! Its team agreed that Aaru reads what is public there, on 2026-12-30: Aaru names them, links
//! to each route, and says who it is, see `web`. Everything is read when it is shown: a new
//! route needs no new Aaru. To weigh little on their site:
//!
//! - the lists come from the addresses that their own site uses, which are kept close to the
//!   players by its host. Only a search reaches their server;
//! - all of their points, about 1 MB, are kept on this computer. They are asked again after a
//!   week, or when a route has one that Aaru does not know, and only sent if they changed;
//! - a route is kept too, until its list says that it changed;
//! - when they refuse or fail, Aaru leaves them alone for a while.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::account::gear;
use crate::account::materials;
use crate::lang::Lang;
use crate::map::guide::{Need, Target};
use crate::map::routes::Walk;
use crate::map::{self, Map, Place};
use crate::names::Names;
use crate::online::web::{self, Marked};

pub const SITE: &str = "https://qiqis-notebook.com";
const API: &str = "https://api.qiqis-notebook.com/v1";
/// All of their points: 8.5 MB before they are compressed.
const HEAVIEST: u64 = 64 * 1024 * 1024;
/// Of a page of a list, or of a route.
const LIGHT: u64 = 2 * 1024 * 1024;
/// A route longer than this is not one.
const MOST_POINTS: usize = 5000;
const HOUR: i64 = 3_600_000;
const WEEK: i64 = 7 * 24 * HOUR;
/// A route can have a point newer than those kept, or one that does not exist any more.
const DAY: i64 = 24 * HOUR;
/// How long to leave them alone after a refusal.
const CLOSED: Duration = Duration::from_secs(5 * 60);
/// A list already read is shown again without asking.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// How many kinds of points are asked for one item before giving up.
const TRIED: usize = 2;
/// Added to the place in the route of a point that a player put themselves.
const OWN: u64 = 1 << 40;

/// Which routes a list has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    #[default]
    Viewed,
    Recent,
    /// By the site's team.
    Verified,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Viewed, Self::Recent, Self::Verified];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Question {
    pub sort: Sort,
    /// In the titles. Empty: every route.
    pub words: String,
    /// Only the routes with this kind of points.
    pub with: Option<String>,
}

impl Question {
    /// `page`: from 1.
    fn address(&self, page: usize) -> String {
        let sort = match self.sort {
            Sort::Viewed => "&sort=Views",
            Sort::Recent => "",
            Sort::Verified => "&verified=true",
        };
        let with = self.with.as_deref().map(escaped);
        let with = with.map_or(String::new(), |with| format!("&values={with}"));
        // Without words, what their site asks: the answer is already close.
        if self.words.is_empty() {
            format!("{API}/gateway/routes?page={page}&game=Genshin{with}{sort}")
        } else {
            let words = escaped(&self.words);
            format!("{API}/api/routes?page={page}&query={words}&game=Genshin{with}{sort}")
        }
    }
}

/// For an address.
fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            escaped.push(byte.into());
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    escaped
}

#[derive(Deserialize)]
struct Answer<T> {
    data: T,
}

fn data<T: serde::de::DeserializeOwned>(answer: &[u8]) -> Result<T> {
    let answer: Answer<T> = serde_json::from_slice(answer)?;
    Ok(answer.data)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Author {
    #[serde(rename = "displayName", default)]
    name: String,
}

/// A route in a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    #[serde(rename = "_id")]
    pub id: String,
    pub title: String,
    #[serde(default)]
    author: Option<Author>,
    #[serde(default)]
    pub views: u64,
    #[serde(default)]
    pub verified: bool,
    /// The kinds of its points, in the order they come.
    #[serde(default)]
    pub values: Vec<String>,
    /// It changes with the route.
    #[serde(rename = "updatedAt", default)]
    pub updated: String,
}

impl Listed {
    pub fn author(&self) -> &str {
        self.author.as_ref().map_or("", |author| &author.name)
    }

    /// Its page on the site.
    pub fn address(&self) -> String {
        format!("{SITE}/route/{}", self.id)
    }

    /// Whether at least half of the kinds of points in it are these: many routes pass by a
    /// few slimes or flowers without being made for them.
    fn is_for(&self, givers: &[String], kinds: &Kinds) -> bool {
        let is_gate = |value: &&String| kinds.get(*value).is_some_and(|k| k.what == What::Gate);
        let (wanted, others): (Vec<&String>, Vec<_>) = self
            .values
            .iter()
            .filter(|value| !is_gate(value))
            .partition(|value| givers.contains(value));
        !wanted.is_empty() && wanted.len() >= others.len()
    }

    /// The day of the last change, such as "2026-12-29".
    pub fn day(&self) -> &str {
        self.updated.get(..10).unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Page {
    pub routes: Vec<Listed>,
    /// How many there are.
    #[serde(rename = "totalPages", default)]
    pub pages: usize,
    #[serde(rename = "totalDocuments", default)]
    pub total: usize,
}

fn page(answer: &[u8]) -> Result<Page> {
    let mut page: Page = data(answer)?;
    page.routes.retain(|route| is_id(&route.id));
    for route in &mut page.routes {
        route.title = one_line(&route.title);
        if let Some(author) = &mut route.author {
            author.name = one_line(&author.name);
        }
    }
    Ok(page)
}

/// It goes into addresses and names of files.
fn is_id(text: &str) -> bool {
    text.len() == 24 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split(char::is_whitespace).collect();
    let words = words.into_iter().filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// What is at a point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum What {
    /// Where to teleport.
    Gate,
    /// For the bag.
    Item(u64),
    /// An enemy or an animal, by its number in the game.
    Monster(u64),
    /// Named by the site, in English.
    Other,
}

/// A kind of points of the site.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    pub name: String,
    pub what: What,
}

impl Kind {
    pub fn name(&self, names: &Names) -> String {
        match self.what {
            What::Item(id) => names.material(id).map(str::to_owned),
            What::Monster(id) => Some(names.monster(id)),
            _ => None,
        }
        .unwrap_or_else(|| self.name.clone())
    }

    /// For `images`.
    pub fn image(&self) -> Option<String> {
        match self.what {
            What::Item(id) => Some(format!("materials/{id}")),
            What::Monster(id) => Some(format!("monsters/{}", gear::monster_icon(id)?)),
            _ => None,
        }
    }
}

/// By the site's name for it, such as "i_899".
pub type Kinds = HashMap<String, Kind>;

/// The kinds of points that give an item: itself, or the enemies that drop it.
pub fn givers(kinds: &Kinds, item: u64) -> Vec<String> {
    let mut givers: Vec<_> = kinds
        .iter()
        .filter_map(|(value, kind)| match kind.what {
            What::Item(id) if id == item => Some((id, value)),
            What::Monster(id) if materials::is_dropped_by(item, id) => Some((id, value)),
            _ => None,
        })
        .collect();
    givers.sort();
    givers.into_iter().map(|(_, value)| value.clone()).collect()
}

fn kinds(answer: &[u8]) -> Result<Kinds> {
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        value: String,
        #[serde(rename = "markerType", default)]
        sort: String,
        #[serde(default)]
        category: String,
    }
    let entries: Vec<Entry> = data(answer)?;
    let kinds = entries.into_iter().map(|entry| {
        let what = match (entry.sort.as_str(), entry.category.as_str()) {
            (_, "Waypoints") => What::Gate,
            ("Enemies", _) | (_, "Animals") => KNOWN
                .monsters
                .get(&key(&entry.name))
                .map_or(What::Other, |id| What::Monster(*id)),
            _ => KNOWN
                .items
                .get(&key(&entry.name))
                .map_or(What::Other, |id| What::Item(*id)),
        };
        let name = one_line(&entry.name);
        (entry.value, Kind { name, what })
    });
    Ok(kinds.collect())
}

/// The game's numbers, by English name.
struct Known {
    items: HashMap<String, u64>,
    monsters: HashMap<String, u64>,
}

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    let names = Names::load(Lang::English).expect("data/en/names.toml");
    // Several can have the same name: the first one is the real thing.
    let first = |all: &mut dyn Iterator<Item = (u64, &str)>| {
        let mut first: HashMap<String, u64> = HashMap::new();
        for (id, name) in all {
            let known = first.entry(key(name)).or_insert(id);
            *known = id.min(*known);
        }
        first
    };
    let with_icon = |(id, _): &(u64, &str)| gear::monster_icon(*id).is_some();
    Known {
        items: first(&mut names.materials()),
        monsters: first(&mut names.monsters().filter(with_icon)),
    }
});

/// Names are not written in the same way everywhere: "Rukkhashava Mushrooms" is one mushroom
/// there.
fn key(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    let key: String = letters.flat_map(char::to_lowercase).collect();
    key.strip_suffix('s').map(str::to_owned).unwrap_or(key)
}

/// A point of the site.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Spot {
    kind: String,
    x: f32,
    y: f32,
    layer: u64,
    count: usize,
}

/// What is kept of all their points.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Points {
    mark: Option<String>,
    /// When they were asked, in milliseconds.
    asked: i64,
    spots: HashMap<u64, Spot>,
}

fn spots(answer: &[u8]) -> Result<HashMap<u64, Spot>> {
    #[derive(Deserialize)]
    struct Entry {
        #[serde(rename = "markerId")]
        id: u64,
        value: String,
        x: f32,
        y: f32,
        layer: u64,
        #[serde(default)]
        quantity: Option<f64>,
    }
    // One that is badly written does not take the others away.
    let entries: Vec<Value> = data(answer)?;
    let entries = entries
        .into_iter()
        .filter_map(|entry| Entry::deserialize(entry).ok());
    let spots: HashMap<_, _> = entries
        .map(|entry| {
            let spot = Spot {
                kind: entry.value,
                x: entry.x,
                y: entry.y,
                layer: entry.layer,
                count: entry
                    .quantity
                    .map_or(1, |count| count.clamp(1., 99.) as usize),
            };
            (entry.id, spot)
        })
        .collect();
    ensure!(!spots.is_empty(), "no points");
    Ok(spots)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct KeptKinds {
    mark: Option<String>,
    asked: i64,
    /// Their numbers in the game can come with a new Aaru.
    version: String,
    kinds: Kinds,
}

/// A point of a route.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum Mark {
    Known(u64),
    /// Put by the player, with a name of their own.
    Own {
        name: String,
        value: String,
        x: f32,
        y: f32,
        layer: u64,
    },
    Unreadable(serde::de::IgnoredAny),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Drawn {
    markers: Vec<Mark>,
}

/// A route, with what is at each of its points.
#[derive(Debug, Default)]
pub struct Route {
    /// By world, in the order of the route.
    walks: Vec<(u64, Vec<Walk>)>,
    pub targets: Arc<HashMap<u64, Target>>,
    /// How many points could not be found.
    pub missing: usize,
}

/// The game's world for a layer of the site, then what to multiply and to add to go from the
/// game to the site: x from `z`, y from `x`. Fitted on their teleport points and the game's:
/// half of them are within 4 m.
const LAYERS: [(u64, u64, [f32; 2], [f32; 2]); 7] = [
    (0, 3, [0.9997, 0.9997], [-338.2, -897.0]),
    (1, 5, [0.9995, 0.9991], [-212.7, -268.5]),
    (2, 6, [1.0029, 1.0012], [-627.8, -807.9]),
    (3, 11, [0.9975, 0.9931], [-3496.3, -1413.2]),
    (7, 101, [0.9998, 0.9984], [474.5, 382.7]),
    (12, 103, [0.9527, 0.9494], [-395.8, -156.8]),
    (14, 102, [0.574, 0.5732], [1462.2, 831.6]),
];

fn place(layer: u64, [x, y]: [f32; 2]) -> Option<(&'static Map, [f32; 2])> {
    let known = LAYERS.iter().find(|(known, ..)| *known == layer)?;
    let (_, scene, scale, shift) = known;
    let map = map::of(*scene)?;
    let (west, north) = ((x - shift[0]) / scale[0], (y - shift[1]) / scale[1]);
    let at = map.place([north, 0., west]);
    at.iter().all(|v| v.is_finite()).then_some((map, at))
}

impl Route {
    fn new(drawn: Drawn, spots: &HashMap<u64, Spot>, kinds: &Kinds, names: &Names) -> Self {
        let mut route = Self::default();
        let mut targets = HashMap::new();
        // The teleport point that the next stops start from.
        let mut from: Option<(u64, [f32; 2])> = None;
        let mut fresh = true;
        for (i, mark) in drawn.markers.into_iter().take(MOST_POINTS).enumerate() {
            let (id, spot, own) = match mark {
                Mark::Known(id) => (id, spots.get(&id).cloned(), None),
                Mark::Own {
                    name,
                    value,
                    x,
                    y,
                    layer,
                } => {
                    let spot = Spot {
                        kind: value,
                        x,
                        y,
                        layer,
                        count: 1,
                    };
                    (OWN + i as u64, Some(spot), Some(one_line(&name)))
                }
                Mark::Unreadable(_) => (0, None, None),
            };
            let placed = spot.and_then(|spot| Some((place(spot.layer, [spot.x, spot.y])?, spot)));
            let Some(((map, at), spot)) = placed else {
                route.missing += 1;
                continue;
            };
            let kind = kinds.get(&spot.kind);
            if kind.is_some_and(|kind| kind.what == What::Gate) {
                from = Some((map.scene, at));
                fresh = true;
                continue;
            }
            // Already in the route: it is gathered once.
            if targets.contains_key(&id) {
                continue;
            }
            let need = match kind.map(|kind| &kind.what) {
                Some(What::Item(item)) => Need::Gather(*item, spot.count),
                Some(What::Monster(_)) => Need::Pass(spot.count),
                _ if own.is_some() => Need::Reach,
                _ => Need::Pass(spot.count),
            };
            let target = Target {
                need,
                name: kind.map(|kind| kind.name(names)).unwrap_or_default(),
                image: kind.and_then(Kind::image),
                note: own.filter(|name| !name.is_empty()),
            };
            targets.insert(id, target);
            let world = route
                .walks
                .iter()
                .position(|(scene, _)| *scene == map.scene);
            let world = world.unwrap_or_else(|| {
                route.walks.push((map.scene, Vec::new()));
                route.walks.len() - 1
            });
            let walks = &mut route.walks[world].1;
            if fresh || walks.is_empty() {
                let from = from.filter(|(scene, _)| *scene == map.scene);
                let from = from.map(|(_, at)| at);
                walks.push(Walk {
                    from,
                    stops: Vec::new(),
                });
                fresh = false;
            }
            // The site has numbers for its floors, not the same as the official map's.
            let stop = Place { id, at, floor: 0 };
            walks.last_mut().expect("just added").stops.push(stop);
        }
        route.targets = Arc::new(targets);
        route
    }

    /// The world with the most of its stops.
    pub fn main_world(&self) -> Option<&'static Map> {
        let stops = |walks: &[Walk]| walks.iter().map(|walk| walk.stops.len()).sum::<usize>();
        let (scene, _) = self.walks.iter().max_by_key(|(_, walks)| stops(walks))?;
        map::of(*scene)
    }

    pub fn walks(&self, map: &Map) -> Vec<Walk> {
        let walks = self.walks.iter().find(|(scene, _)| *scene == map.scene);
        walks.map(|(_, walks)| walks.clone()).unwrap_or_default()
    }

    /// Steps in the other worlds.
    pub fn elsewhere(&self, map: &Map) -> usize {
        let others = self.walks.iter().filter(|(scene, _)| *scene != map.scene);
        others.map(|(_, walks)| walks.len()).sum()
    }
}

/// What was read from the site, and where it is kept.
pub struct Notebook {
    /// `None`: nothing is written.
    folder: Option<PathBuf>,
    kinds: Mutex<Option<Arc<Kinds>>>,
    points: Mutex<Option<Points>>,
    pages: Mutex<HashMap<(Question, usize), (Instant, Page)>>,
    closed: Mutex<Option<Instant>>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From this program: nothing that the site cannot give again is lost.
fn read<T: serde::de::DeserializeOwned>(file: Option<PathBuf>) -> Option<T> {
    serde_json::from_slice(&fs::read(file?).ok()?).ok()
}

fn write(file: Option<PathBuf>, what: &impl Serialize) {
    let Some(file) = file else { return };
    let write = || -> Result<()> {
        fs::create_dir_all(file.parent().context("no folder")?)?;
        // Whole or not at all, if Aaru is closed meanwhile.
        let new = file.with_extension("new");
        fs::write(&new, serde_json::to_vec(what)?)?;
        Ok(fs::rename(new, &file)?)
    };
    if let Err(e) = write() {
        eprintln!("{} not kept: {e:#}", file.display());
    }
}

/// Every method asks the site and waits: never from the window's thread.
impl Notebook {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            kinds: Mutex::default(),
            points: Mutex::default(),
            pages: Mutex::default(),
            closed: Mutex::default(),
        }
    }

    fn file(&self, name: &str) -> Option<PathBuf> {
        Some(self.folder.as_ref()?.join(name))
    }

    fn ask(&self, address: &str, mark: Option<&str>, max: u64) -> Result<Option<Marked>> {
        let closed = lock(&self.closed).is_some_and(|since| since.elapsed() < CLOSED);
        ensure!(!closed, "Qiqi's Notebook refused a moment ago");
        let answer = web::download_if_new(address, mark, max);
        if let Err(e) = &answer
            && let Some(ureq::Error::StatusCode(429 | 500..)) = e.downcast_ref()
        {
            *lock(&self.closed) = Some(Instant::now());
        }
        answer
    }

    fn ask_all(&self, address: &str) -> Result<Vec<u8>> {
        let answer = self.ask(address, None, LIGHT)?;
        Ok(answer.context("no answer")?.body)
    }

    /// `number`: from 1.
    pub fn page(&self, question: &Question, number: usize) -> Result<Page> {
        let which = (question.clone(), number);
        {
            let mut pages = lock(&self.pages);
            pages.retain(|_, (read, _)| read.elapsed() < FRESH);
            if let Some((_, page)) = pages.get(&which) {
                return Ok(page.clone());
            }
        }
        let page = page(&self.ask_all(&question.address(number))?)?;
        lock(&self.pages).insert(which, (Instant::now(), page.clone()));
        Ok(page)
    }

    /// The most viewed route made for what `givers` give, see `givers`.
    pub fn best(&self, givers: &[String], kinds: &Kinds) -> Result<Option<Listed>> {
        for giver in givers.iter().take(TRIED) {
            let question = Question {
                with: Some(giver.clone()),
                ..Question::default()
            };
            let page = self.page(&question, 1)?;
            let mut routes = page.routes.into_iter();
            if let Some(route) = routes.find(|route| route.is_for(givers, kinds)) {
                return Ok(Some(route));
            }
        }
        Ok(None)
    }

    /// `now`: in milliseconds.
    pub fn kinds(&self, now: i64) -> Result<Arc<Kinds>> {
        let mut known = lock(&self.kinds);
        if let Some(kinds) = &*known {
            return Ok(kinds.clone());
        }
        let file = self.file("kinds.json");
        let kept: Option<KeptKinds> = read(file.clone());
        let version = env!("CARGO_PKG_VERSION");
        let mut kept = kept
            .filter(|kept| kept.version == version)
            .unwrap_or_default();
        if kept.kinds.is_empty() || now - kept.asked >= WEEK {
            let address = format!("{API}/gateway/marker-types?game=Genshin");
            let read = self
                .ask(&address, kept.mark.as_deref(), LIGHT)
                .and_then(|answer| {
                    if let Some(answer) = answer {
                        kept.kinds = kinds(&answer.body)?;
                        kept.mark = answer.mark;
                    }
                    Ok(())
                });
            match read {
                Ok(()) => {
                    kept.asked = now;
                    kept.version = version.to_owned();
                    write(file, &kept);
                }
                Err(e) if kept.kinds.is_empty() => return Err(e),
                Err(e) => eprintln!("the kinds of points kept are used: {e:#}"),
            }
        }
        let kinds = Arc::new(kept.kinds);
        *known = Some(kinds.clone());
        Ok(kinds)
    }

    pub fn route(&self, listed: &Listed, lang: Lang, now: i64) -> Result<Route> {
        ensure!(is_id(&listed.id), "not a route");
        let names = Names::load(lang)?;
        let drawn = self.drawn(listed, now)?;
        let kinds = self.kinds(now)?;
        let mut points = lock(&self.points);
        let file = self.file("points.json");
        let kept = points.get_or_insert_with(|| read(file.clone()).unwrap_or_default());
        let unknown = drawn.markers.iter().any(|mark| match mark {
            Mark::Known(id) => !kept.spots.contains_key(id),
            _ => false,
        });
        let old = now - kept.asked;
        if kept.spots.is_empty() || old >= WEEK || unknown && old >= DAY {
            let address = format!("{API}/gateway/markers?game=Genshin");
            let read = self
                .ask(&address, kept.mark.as_deref(), HEAVIEST)
                .and_then(|answer| {
                    if let Some(answer) = answer {
                        kept.spots = spots(&answer.body)?;
                        kept.mark = answer.mark;
                    }
                    Ok(())
                });
            match read {
                Ok(()) => {
                    kept.asked = now;
                    write(file, kept);
                }
                Err(e) if kept.spots.is_empty() => return Err(e),
                Err(e) => eprintln!("the points kept are used: {e:#}"),
            }
        }
        let route = Route::new(drawn, &kept.spots, &kinds, &names);
        ensure!(
            route.main_world().is_some(),
            "a route without any known point"
        );
        Ok(route)
    }

    /// The one kept, unless it changed on the site since. A favorite is not read in a list,
    /// which would tell: it is asked again after a day.
    fn drawn(&self, listed: &Listed, now: i64) -> Result<Drawn> {
        #[derive(Default, Serialize, Deserialize)]
        struct Kept {
            updated: String,
            asked: i64,
            markers: Value,
        }
        let file = self.file(&format!("routes/{}.json", listed.id));
        let kept: Option<Kept> = read(file.clone());
        let kept = kept.filter(|kept| kept.updated >= listed.updated && now - kept.asked < DAY);
        let markers = match kept {
            Some(kept) => kept.markers,
            None => {
                let address = format!("{API}/gateway/route?id={}", listed.id);
                let mut route: Value = data(&self.ask_all(&address)?)?;
                let markers = route["markers"].take();
                let updated = route["updatedAt"].as_str().unwrap_or(&listed.updated);
                let kept = Kept {
                    updated: updated.to_owned(),
                    asked: now,
                    markers,
                };
                write(file, &kept);
                kept.markers
            }
        };
        Ok(Drawn {
            markers: serde_json::from_value(markers)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: &str = r#"{"data":[
        {"name":"Teleporter","value":"i_105","markerType":"Others","category":"Waypoints"},
        {"name":"Rukkhashava Mushroom","value":"i_200","markerType":"Material","category":"Local Specialty (Sumeru)"},
        {"name":"Custom","value":"i_78","markerType":"Others","category":"Others"},
        {"name":"Anemo Slime","value":"i_1","markerType":"Enemies","category":"Easy Enemies"}
    ]}"#;
    const POINTS: &str = r#"{"data":[
        {"markerId":1,"value":"i_105","x":100.0,"y":200.0,"layer":0},
        {"markerId":2,"value":"i_200","x":110.0,"y":200.0,"layer":0,"quantity":3},
        {"markerId":3,"value":"i_1","x":120.0,"y":200.0,"layer":0},
        {"markerId":4,"value":"i_105","x":0.0,"y":0.0,"layer":1},
        {"markerId":5,"value":"i_1","x":10.0,"y":0.0,"layer":1},
        {"markerId":"broken"}
    ]}"#;

    fn route(markers: &str) -> Route {
        let (kinds, spots) = (
            kinds(KINDS.as_bytes()).unwrap(),
            spots(POINTS.as_bytes()).unwrap(),
        );
        let markers = serde_json::from_str(markers).unwrap();
        Route::new(
            Drawn { markers },
            &spots,
            &kinds,
            &Names::load(Lang::English).unwrap(),
        )
    }

    #[test]
    fn proposes_only_what_is_made_for_the_material() {
        let kinds = kinds(KINDS.as_bytes()).unwrap();
        assert_eq!(givers(&kinds, 101_213), ["i_200"]);
        assert_eq!(givers(&kinds, 112_002), ["i_1"]);
        assert!(givers(&kinds, 1).is_empty());
        let is_for = |values: &[&str]| {
            let values: Vec<_> = values.iter().map(|value| (*value).to_owned()).collect();
            let listed = serde_json::json!({ "_id": "", "title": "", "values": values });
            let listed: Listed = serde_json::from_value(listed).unwrap();
            listed.is_for(&givers(&kinds, 112_002), &kinds)
        };
        assert!(is_for(&["i_105", "i_1"]));
        assert!(is_for(&["i_105", "i_1", "i_200"]));
        assert!(!is_for(&["i_1", "i_200", "i_78"]));
        assert!(!is_for(&["i_105"]));
    }

    #[test]
    fn finds_the_game_s_own_things() {
        let kinds = kinds(KINDS.as_bytes()).unwrap();
        assert_eq!(kinds["i_200"].what, What::Item(101_213));
        assert!(kinds["i_1"].image().unwrap().starts_with("monsters/UI_"));
        let french = Names::load(Lang::French).unwrap();
        assert_ne!(kinds["i_1"].name(&french), "Anemo Slime");
        assert_eq!(kinds["i_78"].name(&french), "Custom");
    }

    #[test]
    fn a_teleport_point_starts_a_step() {
        let own =
            r#"{"markerId":0,"name":" Climb\n here ","value":"i_78","x":1.0,"y":2.0,"layer":0}"#;
        let route = route(&format!("[1, 2, {own}, 1, 1, 3, 2, 99, {{}}, 4, 5]"));
        let map = route.main_world().unwrap();
        assert_eq!(map.scene, 3);
        let walks = route.walks(map);
        let stops = walks.iter().map(|walk| walk.stops.len());
        assert_eq!(stops.collect::<Vec<_>>(), [2, 1]);
        assert!(walks[0].from.is_some() && walks[0].from == walks[1].from);
        assert_eq!((route.elsewhere(map), route.missing), (1, 2));
        assert_eq!(route.targets[&2].need, Need::Gather(101_213, 3));
        assert_eq!(route.targets[&3].need, Need::Pass(1));
        let own = &route.targets[&walks[0].stops[1].id];
        assert_eq!(
            (own.need, own.note.as_deref()),
            (Need::Reach, Some("Climb here"))
        );
    }

    #[test]
    fn asks_for_what_their_site_asks() {
        let mut question = Question::default();
        assert_eq!(
            question.address(2),
            "https://api.qiqis-notebook.com/v1/gateway/routes?page=2&game=Genshin&sort=Views"
        );
        question.words = "é & b".into();
        assert!(
            question
                .address(1)
                .contains("/api/routes?page=1&query=%C3%A9%20%26%20b&game=")
        );
    }

    #[test]
    fn leaves_out_what_is_not_a_route() {
        let answer = r#"{"data":{"totalPages":2,"totalDocuments":21,"routes":[
            {"_id":"68b5b53b316ee797d30f5c94","title":"A\nroute","author":{"displayName":"Someone"},"updatedAt":"2026-12-29T11:52:28.932Z"},
            {"_id":"../../settings","title":"Not one"}
        ]}}"#;
        let page = page(answer.as_bytes()).unwrap();
        assert_eq!((page.pages, page.total, page.routes.len()), (2, 21, 1));
        let route = &page.routes[0];
        assert_eq!(
            (route.title.as_str(), route.author(), route.day()),
            ("A route", "Someone", "2026-12-29")
        );
    }
}
