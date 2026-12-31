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

mod kinds;
mod question;
mod route;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::kinds::{KeptKinds, kinds};
pub use self::kinds::{Kind, Kinds, What, givers};
pub use self::question::{Listed, Page, Question, Sort};
use self::question::{data, is_id, page};
pub use self::route::Route;
use self::route::{Drawn, Mark, Points, spots};
use crate::lang::Lang;
use crate::names::Names;
use crate::online::web;
use crate::online::web::Marked;

pub const SITE: &str = "https://qiqis-notebook.com";

const API: &str = "https://api.qiqis-notebook.com/v1";

/// All of their points: 8.5 MB before they are compressed.
const HEAVIEST: u64 = 64 * 1024 * 1024;

/// Of a page of a list, or of a route.
const LIGHT: u64 = 2 * 1024 * 1024;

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
    use crate::map::guide::Need;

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
    fn finds_the_enemies_that_the_site_names_its_own_way() {
        for name in [
            "Pyro Hilichurl",
            "Cryo Hilichurl",
            "Electro Hilichurl",
            "Pyro Agent",
            "Cryo Cicin Mage",
            "Electro Cicin Mage",
            "Primordial Bathysmal Vishap Hatchling",
            "Rimebiter Bathysmal Vishap Hatchling",
            "Bolteater Bathysmal Vishap Hatchling",
        ] {
            let answer = serde_json::json!({ "data": [
                { "name": name, "value": "i_1", "markerType": "Enemies", "category": "" }
            ]});
            let kinds = kinds(answer.to_string().as_bytes()).unwrap();
            assert!(matches!(kinds["i_1"].what, What::Monster(_)), "{name}");
        }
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
        assert!(matches!(route.targets[&3].need, Need::Beat(_, 1)));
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
