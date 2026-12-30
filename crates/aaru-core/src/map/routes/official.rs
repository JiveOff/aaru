//! The routes recommended by the official map.

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::kind::Kind;
use crate::map::{Map, Place, Point};

/// A route recommended by the site, before its steps are asked.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shared {
    pub(super) path: String,
    pub(super) share: String,
    pub(super) index: u64,
}

#[derive(Deserialize)]
pub(super) struct Answer<T> {
    data: Option<T>,
}

fn data<T: serde::de::DeserializeOwned>(answer: &[u8]) -> Result<T> {
    let answer: Answer<T> = serde_json::from_slice(answer)?;
    answer.data.context("no answer")
}

pub(super) fn shared(answer: &[u8]) -> Result<HashMap<u64, Shared>> {
    #[derive(Deserialize)]
    struct Data {
        list: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        path_id: String,
        main_label_id: u64,
        /// The page of the site, with what to ask in its parameters.
        url: String,
    }
    let mut routes = HashMap::new();
    for entry in data::<Data>(answer)?.list {
        let parameters = entry.url.rsplit('?').next().unwrap_or_default();
        let get = |name: &str| {
            let mut all = parameters.split('&').filter_map(|p| p.split_once('='));
            all.find(|(known, _)| *known == name)
                .map(|(_, value)| value)
        };
        let share = get("share_id").unwrap_or_default().to_owned();
        let index = get("index").and_then(|index| index.parse().ok());
        let route = Shared {
            path: entry.path_id,
            share,
            index: index.unwrap_or_default(),
        };
        routes.entry(entry.main_label_id).or_insert(route);
    }
    Ok(routes)
}

/// The site writes its numbers in both ways.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Number {
    Digits(u64),
    Text(String),
}

impl Number {
    pub(super) fn get(&self) -> Option<u64> {
        match self {
            Self::Digits(number) => Some(*number),
            Self::Text(text) => text.parse().ok(),
        }
    }
}

pub(super) fn floors(answer: &[u8]) -> Result<HashMap<u64, String>> {
    #[derive(Deserialize)]
    struct Data {
        list: Vec<Building>,
    }
    #[derive(Deserialize)]
    struct Building {
        floors: Vec<Floor>,
    }
    #[derive(Deserialize)]
    struct Floor {
        id: u64,
        floor_name: String,
    }
    let floors = data::<Data>(answer)?.list.into_iter();
    let floors = floors.flat_map(|building| building.floors);
    // The site writes "Abandoned Station_B1".
    Ok(floors
        .map(|floor| (floor.id, floor.floor_name.replace('_', " ")))
        .collect())
}

/// The walks of a route. A teleport point in the middle of one starts another.
pub(super) fn sections(map: &Map, answer: &[u8], places: &[Place]) -> Result<Vec<Vec<Place>>> {
    #[derive(Deserialize)]
    struct Data {
        path: Path,
    }
    #[derive(Deserialize)]
    struct Path {
        sections: Vec<Section>,
    }
    #[derive(Deserialize)]
    struct Section {
        #[serde(default)]
        relation: Vec<Link>,
        #[serde(default)]
        system_points: Vec<Point>,
    }
    #[derive(Deserialize)]
    struct Link {
        start_id: Number,
        end_id: Number,
    }
    let places: HashMap<u64, Place> = places.iter().map(|p| (p.id, *p)).collect();
    let mut steps = Vec::new();
    for section in data::<Data>(answer)?.path.sections {
        let points: HashMap<u64, Point> =
            section.system_points.iter().map(|p| (p.id, *p)).collect();
        let links = section.relation.iter();
        let links = links.filter_map(|l| Some((l.start_id.get()?, l.end_id.get()?)));
        let links: Vec<(u64, u64)> = links.collect();
        // One after the other: no route seen has a branch.
        let first = links.first().map(|(start, _)| *start);
        let path: Vec<u64> = if links.is_empty() {
            section.system_points.iter().map(|p| p.id).collect()
        } else {
            let ends = links.iter().map(|(_, end)| *end);
            first.into_iter().chain(ends).collect()
        };
        let mut stops = Vec::new();
        for point in path.iter().filter_map(|id| points.get(id)) {
            if Kind::of_label(point.label_id).is_some() {
                steps.push(std::mem::take(&mut stops));
            } else if let Some(place) = places.get(&point.id) {
                debug_assert!(map.distance(place.at, map.point(point)) < 100.);
                stops.push(*place);
            }
        }
        steps.push(stops);
    }
    steps.retain(|stops| !stops.is_empty());
    Ok(steps)
}
