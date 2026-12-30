//! The routes and gates of a map, asked when they are shown.

use std::collections::{BTreeSet, HashMap};

use anyhow::{Context, Result, ensure};

use super::gate::Gate;
use super::official::{Shared, floors, sections, shared};
use super::tour::{Gates, Ground, length, on};
use super::{FAR, Step};
use crate::lang::Lang;
use crate::map::floors::PLANS;
use crate::map::water::Water;
use crate::map::{Map, Place};
use crate::online::web;

/// Of the site: the teleport points, the specialties of each region and the ores.
const LANDMARKS: u64 = 1;

const SHARED: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v2/map/get_recommend_path";

const SPOTS: &str =
    "https://sg-public-api.hoyolab.com/common/map_user/ys_obc/v2/map/spot_kind/get_share_map_spots";

/// The same for those of a player's route, placed by other hands. 95 % are within 15 m.
const MARKED: f32 = 60.;

/// A step as a player made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    /// The teleport point that they say to start from.
    pub from: Option<[f32; 2]>,
    /// In the order to go, one at least.
    pub stops: Vec<Place>,
}

/// What the routes of a map are made of.
#[derive(Debug, Default)]
pub struct Atlas {
    pub gates: Vec<Gate>,
    /// By kind of points on the site.
    pub(super) shared: HashMap<u64, Shared>,
    pub(super) floors: HashMap<u64, String>,
}

impl Atlas {
    pub fn ask(map: &Map, lang: Lang) -> Result<Self> {
        let gates = Gate::among(map, &map.ask_places(LANDMARKS)?);
        ensure!(!gates.is_empty(), "no teleport points");
        // Both can be missing: the routes of Aaru do without.
        let shared = web::download(&map.address(SHARED, lang)).and_then(|a| shared(&a));
        let floors = web::download(&map.address(PLANS, lang)).and_then(|a| floors(&a));
        for e in [shared.as_ref().err(), floors.as_ref().err()]
            .into_iter()
            .flatten()
        {
            eprintln!("incomplete routes: {e:#}");
        }
        Ok(Self {
            gates,
            shared: shared.unwrap_or_default(),
            floors: floors.unwrap_or_default(),
        })
    }

    pub fn has_official(&self, label: u64) -> bool {
        self.shared.contains_key(&label)
    }

    /// The name of a floor, such as "B1". Empty at the surface.
    pub fn floor(&self, id: u64) -> &str {
        self.floors.get(&id).map_or("", String::as_str)
    }

    /// The route recommended by the site. `places`: what the map has now, as some of its
    /// points are gone.
    pub fn ask_official(&self, map: &Map, label: u64, places: &[Place]) -> Result<Vec<Vec<Place>>> {
        let shared = self.shared.get(&label).context("no route for it")?;
        let question = serde_json::json!({
            "map_id": map.id.to_string(),
            "path_id": shared.path,
            "share_id": shared.share,
            "index": shared.index,
            "app_sn": "ys_obc",
            "lang": "en-us",
        });
        let steps = sections(map, &web::ask(SPOTS, &question)?, places)?;
        ensure!(!steps.is_empty(), "an empty route");
        Ok(steps)
    }

    /// With a start that the player has. Those without one come last.
    pub fn start(
        &self,
        map: &Map,
        steps: &[Vec<Place>],
        unlocked: Option<&BTreeSet<u64>>,
        water: Option<&Water>,
    ) -> Vec<Step> {
        let ground = Ground { map, water };
        let gates = Gates::new(&self.gates, unlocked);
        let step = |stops: &Vec<Place>| {
            if let Some(gate) = gates.before(ground, &stops[0]) {
                return Step::later(map, gate, stops.clone());
            }
            let ground = ground.on(stops[0].floor);
            let start = ground.nearest(&on(&gates.open, stops[0].floor), stops[0].at);
            Step::new(ground, start.map(|(_, gate)| gate), stops.clone(), &gates)
        };
        let mut steps: Vec<_> = steps.iter().map(step).collect();
        steps.sort_by_key(Step::is_locked);
        steps
    }

    /// The steps of a player's route, in their order and from the teleport points they chose.
    /// Where the one who follows it does not have one, from the nearest of theirs.
    pub fn follow(
        &self,
        map: &Map,
        walks: Vec<Walk>,
        unlocked: Option<&BTreeSet<u64>>,
    ) -> Vec<Step> {
        let ground = Ground { map, water: None };
        let all: Vec<_> = self.gates.iter().collect();
        let open = Gates::new(&self.gates, unlocked).open;
        let step = |walk: Walk| {
            let marked = walk.from.and_then(|from| ground.nearest(&all, from));
            let marked = marked.filter(|(away, _)| *away <= MARKED);
            let marked = marked.map(|(_, gate)| gate);
            let locked = marked.filter(|gate| gate.is_open(unlocked) == Some(false));
            let first = walk.stops[0].at;
            let near = || {
                let near = ground.nearest(&open, first);
                near.filter(|(away, _)| *away <= FAR).map(|(_, gate)| gate)
            };
            let start = marked.filter(|_| locked.is_none()).or_else(near);
            let from = start.map_or(first, |gate| gate.at);
            Step {
                start: start.cloned(),
                locked: locked.filter(|gate| gate.is_known(unlocked)).cloned(),
                length: length(ground, from, &walk.stops),
                stops: walk.stops,
            }
        };
        walks.into_iter().map(step).collect()
    }
}
