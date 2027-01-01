//! The names written on the official map: nations, regions, and the places inside.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::lang::Lang;
use crate::map::zones::Zones;
use crate::map::{MAPS, Map};
use crate::online::web;

const NAMES: &str =
    "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v1/map/map_anchor/list";

/// From the widest to the most precise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Nation,
    Region,
    /// A region that the site does not divide: it is also shown with the places.
    Whole,
    Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub text: String,
    pub rank: Rank,
    /// The middle of what it names, on the map.
    pub at: [f32; 2],
    pub area: f32,
    /// What the game counts the exploration of there, for `Account::points`. None for a place.
    pub explored: Vec<u64>,
}

#[derive(Deserialize)]
struct Anchor {
    name: String,
    l_x: f32,
    l_y: f32,
    r_x: f32,
    r_y: f32,
    /// The nation, for the site.
    #[serde(default)]
    area_id: u64,
    #[serde(default)]
    children: Vec<Anchor>,
}

impl Map {
    pub fn ask_names(&self, lang: Lang) -> Result<Vec<Name>> {
        let answer = web::download(&self.address(NAMES, lang))?;
        self.read_names(&answer, &Zones::project(lang)?)
    }

    fn read_names(&self, answer: &[u8], zones: &Zones) -> Result<Vec<Name>> {
        #[derive(Deserialize)]
        struct Answer {
            data: Option<Data>,
        }
        #[derive(Deserialize)]
        struct Data {
            list: Vec<Anchor>,
        }
        let answer: Answer = serde_json::from_slice(answer)?;
        let regions = answer.data.context("no names")?.list;
        ensure!(!regions.is_empty(), "no names");
        let mut names = Vec::new();
        // The other maps are a part of a nation.
        if *self == MAPS[0] {
            names.extend(self.nations(&regions, zones));
        }
        for region in &regions {
            let rank = match region.children[..] {
                [] => Rank::Whole,
                _ => Rank::Region,
            };
            names.push(Name {
                explored: zones.area(&region.name).into_iter().collect(),
                ..self.name(region, rank)
            });
            let places = region.children.iter();
            names.extend(places.map(|place| self.name(place, Rank::Place)));
        }
        Ok(names)
    }

    /// The site only numbers them: the game's data names the nation of a region.
    fn nations(&self, regions: &[Anchor], zones: &Zones) -> Vec<Name> {
        let mut nations: BTreeMap<u64, Vec<&Anchor>> = BTreeMap::new();
        for region in regions {
            nations.entry(region.area_id).or_default().push(region);
        }
        let named = nations.into_values().filter_map(|regions| {
            let text = regions.iter().find_map(|r| zones.nation(&r.name))?;
            let parts = regions.iter().map(|r| self.name(r, Rank::Region));
            let parts: Vec<Name> = parts.collect();
            let area: f32 = parts.iter().map(|part| part.area).sum();
            let middle = |axis: usize| {
                let sum: f32 = parts.iter().map(|part| part.at[axis] * part.area).sum();
                sum / area.max(1.)
            };
            Some(Name {
                explored: zones.areas_of(text),
                text: text.to_owned(),
                rank: Rank::Nation,
                at: [middle(0), middle(1)],
                area,
            })
        });
        named.collect()
    }

    fn name(&self, anchor: &Anchor, rank: Rank) -> Name {
        let middle = [
            (anchor.l_x + anchor.r_x) / 2.,
            (anchor.l_y + anchor.r_y) / 2.,
        ];
        Name {
            text: anchor.name.clone(),
            rank,
            at: self.at(middle),
            area: (anchor.r_x - anchor.l_x).abs() * (anchor.r_y - anchor.l_y).abs(),
            explored: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &[u8] = br#"{"data":{"list":[
        {"name":"Belleau Region","l_x":0,"l_y":0,"r_x":100,"r_y":100,"area_id":8,"children":[
            {"name":"Poisson","l_x":10,"l_y":20,"r_x":30,"r_y":40,"area_id":0}]},
        {"name":"Not in the game's data","l_x":200,"l_y":0,"r_x":300,"r_y":300,"area_id":8},
        {"name":"Unknown","l_x":0,"l_y":0,"r_x":9,"r_y":9,"area_id":99,"children":[]}]}}"#;

    #[test]
    fn a_nation_is_in_the_middle_of_its_regions() {
        let zones = Zones::project(Lang::English).unwrap();
        let names = MAPS[0].read_names(ANSWER, &zones).unwrap();
        let ranks: Vec<_> = names.iter().map(|n| (n.text.as_str(), n.rank)).collect();
        assert_eq!(
            ranks,
            [
                ("Fontaine", Rank::Nation),
                ("Belleau Region", Rank::Region),
                ("Poisson", Rank::Place),
                ("Not in the game's data", Rank::Whole),
                ("Unknown", Rank::Whole),
            ]
        );
        assert_eq!(names[0].at, MAPS[0].at([200., 125.]));
        assert_eq!(names[2].at, MAPS[0].at([20., 30.]));
        let belleau = zones.area("Belleau Region").unwrap();
        assert!(names[0].explored.contains(&belleau));
        assert_eq!(names[1].explored, [belleau]);
        assert!(names[2..].iter().all(|name| name.explored.is_empty()));
    }

    #[test]
    fn only_teyvat_has_nations() {
        let zones = Zones::project(Lang::English).unwrap();
        let names = MAPS[1].read_names(ANSWER, &zones).unwrap();
        assert!(names.iter().all(|n| n.rank != Rank::Nation));
        assert!(MAPS[0].read_names(br#"{"data":null}"#, &zones).is_err());
    }
}
