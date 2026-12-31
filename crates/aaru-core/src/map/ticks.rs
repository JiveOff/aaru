//! The points that the player ticked by hand on the official map. Aaru never asks the site for
//! them: the player opens their own list in a browser, and pastes it. Those marked on Teyvat.me's
//! map are added to them, see `teyvat_map`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Deserializer;

use crate::lang::Lang;
use crate::map::routes::Kind as Gate;
use crate::map::{Kind, Labels, MAPS, Map};

const PAGE: &str =
    "https://sg-public-api.hoyolab.com/common/map_user/ys_obc/v1/map/point/mark_map_point_list";
/// What the site answers to someone who is not signed in.
const SIGNED_OUT: i64 = -2004;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ticks(BTreeMap<u32, Ticked>);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ticked {
    /// When they were pasted, in Unix milliseconds.
    pub at: i64,
    /// The number of each point, and its kind on the site, or 0.
    points: BTreeMap<u64, u64>,
}

/// How many there are of what matters the most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub chests: usize,
    pub oculi: usize,
    pub others: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pasted(BTreeMap<u32, BTreeMap<u64, u64>>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    SignedOut,
    /// The site does not say which map an empty list is for.
    NoPoint,
    Unreadable,
}

pub fn page(map: &Map, lang: Lang) -> String {
    map.address(PAGE, lang)
}

/// Reads the pages of one map or more, whatever is written around them. Only the numbers of the
/// points are kept.
pub fn read(text: &str) -> Result<Pasted, Refusal> {
    #[derive(Deserialize)]
    struct Answer {
        retcode: i64,
        data: Option<Data>,
    }
    #[derive(Deserialize)]
    struct Data {
        list: Vec<Point>,
    }
    #[derive(Deserialize)]
    struct Point {
        point_id: u64,
        map_id: u32,
        label_id: u64,
    }
    let mut maps: BTreeMap<u32, BTreeMap<u64, u64>> = BTreeMap::new();
    let mut rest = text;
    let mut answers = 0;
    while let Some(start) = rest.find('{') {
        rest = &rest[start..];
        let mut answer = Deserializer::from_str(rest).into_iter::<Answer>();
        // A list cut short must not pass for the whole one.
        let Some(Ok(Answer { retcode, data })) = answer.next() else {
            return Err(Refusal::Unreadable);
        };
        rest = &rest[answer.byte_offset()..];
        match retcode {
            0 => answers += 1,
            SIGNED_OUT => return Err(Refusal::SignedOut),
            _ => return Err(Refusal::Unreadable),
        }
        let points = data.into_iter().flat_map(|data| data.list);
        for point in points.filter(|p| MAPS.iter().any(|map| map.id == p.map_id)) {
            let points = maps.entry(point.map_id).or_default();
            // The game itself tells which teleport points the player has.
            if Gate::of_label(point.label_id).is_none() {
                points.insert(point.point_id, point.label_id);
            }
        }
    }
    match answers {
        0 => Err(Refusal::Unreadable),
        _ if maps.is_empty() => Err(Refusal::NoPoint),
        _ => Ok(Pasted(maps)),
    }
}

impl Pasted {
    /// Points of which only the numbers are known.
    pub(crate) fn of(maps: BTreeMap<u32, Vec<u64>>) -> Self {
        let unnamed = |points: Vec<u64>| points.into_iter().map(|point| (point, 0)).collect();
        let maps = maps.into_iter();
        Self(maps.map(|(map, points)| (map, unnamed(points))).collect())
    }

    pub fn maps(&self) -> impl Iterator<Item = &'static Map> {
        MAPS.iter().filter(|map| self.0.contains_key(&map.id))
    }

    pub fn is_empty(&self) -> bool {
        self.0.values().all(BTreeMap::is_empty)
    }

    /// Only the points that are not ticked yet.
    pub fn without(self, ticks: &Ticks) -> Self {
        let new = self.0.into_iter().map(|(map, mut points)| {
            if let Some(known) = ticks.0.get(&map) {
                points.retain(|point, _| !known.points.contains_key(point));
            }
            (map, points)
        });
        Self(new.filter(|(_, points)| !points.is_empty()).collect())
    }

    pub fn name(&mut self, map: &Map, labels: &Labels) {
        for (point, label) in self.0.get_mut(&map.id).into_iter().flatten() {
            if let Some(known) = labels.get(point) {
                *label = *known;
            }
        }
    }
}

impl Ticks {
    /// Nothing is taken away: these come on top of what was known.
    pub fn join(&mut self, points: Pasted, at: i64) {
        for (map, points) in points.0 {
            let ticked = self.0.entry(map).or_default();
            ticked.at = at;
            for (point, label) in points {
                ticked.points.entry(point).or_insert(label);
            }
        }
    }

    pub fn add(&mut self, pasted: Pasted, at: i64) {
        let maps = pasted.0.into_iter();
        self.0
            .extend(maps.map(|(map, points)| (map, Ticked { at, points })));
    }

    pub fn remove(&mut self, map: &Map) {
        self.0.remove(&map.id);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn of(&self, map: &Map) -> Option<&Ticked> {
        self.0.get(&map.id)
    }

    pub fn has(&self, map: &Map, point: u64) -> bool {
        self.of(map).is_some_and(|t| t.points.contains_key(&point))
    }
}

impl Ticked {
    pub fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for label in self.points.values() {
            match Kind::of_label(*label) {
                Some(Kind::Oculus(_)) => counts.oculi += 1,
                Some(_) => counts.chests += 1,
                None => counts.others += 1,
            }
        }
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEYVAT: &str = r#"{"retcode":0,"message":"OK","data":{"list":[
        {"point_id":1,"map_id":2,"id":900,"fresh_end_time":2288912640,"label_id":17},
        {"point_id":2,"map_id":2,"id":901,"fresh_end_time":2288912640,"label_id":508},
        {"point_id":3,"map_id":2,"label_id":77},
        {"point_id":4,"map_id":2,"label_id":3}]}}"#;
    const CHASM: &str =
        r#"{"retcode":0,"data":{"list":[{"point_id":5,"map_id":9,"label_id":44}]}}"#;

    fn ticks(text: &str) -> Ticks {
        let mut ticks = Ticks::default();
        ticks.add(read(text).unwrap(), 10);
        ticks
    }

    #[test]
    fn reads_a_page_whatever_is_around_it() {
        let alone = ticks(TEYVAT);
        let counts = alone.of(&MAPS[0]).unwrap().counts();
        // Not the waypoint.
        assert_eq!((counts.chests, counts.oculi, counts.others), (1, 1, 1));
        assert!(alone.has(&MAPS[0], 1) && !alone.has(&MAPS[0], 4));
        assert!(!alone.has(&MAPS[1], 1));
        let quoted = format!("```\n{TEYVAT}\n```");
        assert_eq!(ticks(&quoted), alone);
        assert_eq!(ticks(&format!("Pretty-print\n{TEYVAT}")), alone);
    }

    #[test]
    fn each_map_replaces_only_itself() {
        let mut both = ticks(&format!("{TEYVAT}\n{CHASM}"));
        assert!(both.has(&MAPS[0], 1) && both.has(&MAPS[2], 5));
        let other = TEYVAT.replace("\"point_id\":1,", "\"point_id\":8,");
        both.add(read(&other).unwrap(), 20);
        assert!(both.has(&MAPS[0], 8) && !both.has(&MAPS[0], 1));
        assert!(both.has(&MAPS[2], 5));
        both.remove(&MAPS[0]);
        assert!(both.of(&MAPS[0]).is_none() && !both.is_empty());
    }

    #[test]
    fn points_from_elsewhere_are_added() {
        let mut ticks = ticks(TEYVAT);
        let mut more = Pasted::of([(2, vec![1, 8, 9]), (9, vec![5])].into());
        more.name(&MAPS[0], &Labels::from([(8, 17), (1, 44)]));
        assert_eq!(more.maps().count(), 2);
        ticks.join(more, 20);
        let teyvat = ticks.of(&MAPS[0]).unwrap();
        // One more chest, and one more of an unknown kind.
        let counts = teyvat.counts();
        assert_eq!((counts.chests, counts.oculi, counts.others), (2, 1, 2));
        assert_eq!((teyvat.at, teyvat.points[&1]), (20, 17));
        assert!(ticks.has(&MAPS[2], 5));
        let again = Pasted::of([(2, vec![1, 8, 10]), (9, vec![5])].into());
        let new = again.without(&ticks);
        assert_eq!(new, Pasted::of([(2, vec![10])].into()));
        assert!(!new.is_empty());
        ticks.join(new, 30);
        let none = Pasted::of([(2, vec![1, 10])].into()).without(&ticks);
        assert!(none.is_empty());
    }

    #[test]
    fn says_why_nothing_was_taken() {
        let signed_out = r#"{"data":null,"message":"Please log in first","retcode":-2004}"#;
        assert_eq!(read(signed_out), Err(Refusal::SignedOut));
        let none = r#"{"retcode":0,"message":"OK","data":{"list":[]}}"#;
        assert_eq!(read(none), Err(Refusal::NoPoint));
        let cut = &TEYVAT[..TEYVAT.len() - 20];
        for text in ["", "hello", r#"{"a":1}"#, cut] {
            assert_eq!(read(text), Err(Refusal::Unreadable), "{text}");
        }
    }

    #[test]
    fn is_read_back_from_its_file() {
        let ticks = ticks(TEYVAT);
        let json = serde_json::to_vec(&ticks).unwrap();
        assert_eq!(serde_json::from_slice::<Ticks>(&json).unwrap(), ticks);
    }

    #[test]
    fn the_page_is_the_one_of_the_map() {
        let page = page(&MAPS[2], Lang::French);
        assert!(page.ends_with("mark_map_point_list?map_id=9&app_sn=ys_obc&lang=fr-fr"));
    }
}
