//! Routes to gather a material: from a teleport point, what to pick up in which order, then
//! the next teleport point.
//!
//! HoYoverse's map recommends some for Teyvat's specialties, which leave out part of the
//! points. Aaru makes its own from all of them, for any material. Both are flat: the site
//! gives the floor of what is underground, and never a height.

mod atlas;
mod gate;
mod kind;
mod official;
#[cfg(test)]
mod tests;
mod tour;

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

pub use self::atlas::{Atlas, Walk};
pub use self::gate::Gate;
pub use self::kind::Kind;
pub use self::tour::compute;
use self::tour::{Gates, Ground, length};
use crate::map::{Map, Place};

pub const SPECIALTIES: u64 = 10;

pub const ORES: u64 = 11;

/// A teleport takes as long as this walk: opening the map, choosing, loading.
const TELEPORT: f32 = 60.;

/// About a minute and a half of running. Farther than this from every teleport point that the
/// player has, what is beside a locked one waits for it. With all of them, 95 % of the steps
/// of each of the 18 kinds measured start within 450 m.
const FAR: f32 = 600.;

/// Domains that the site leaves out, by their number in the game: the Spiral Abyss, the Imaginarium
/// Theater and the Stygian Onslaught.
pub const ENDGAME: [u64; 3] = [45, 1218, 1628];

/// The item that a kind of points of the site gives, for its specialties and its ores: their
/// names are not always the same in the game.
#[rustfmt::skip]
static ITEMS: [(u64, u64); 72] = [
    (29, 100022), (30, 100027), (31, 100056), (32, 100031), (33, 100055), (34, 100034),
    (35, 100023), (36, 100029), (37, 100057), (38, 100030), (39, 100025), (40, 100058),
    (41, 100021), (42, 100028), (43, 100024), (78, 100033), (185, 101206), (196, 101201),
    (197, 101205), (198, 101204), (199, 101202), (211, 101203), (227, 101207), (228, 101208),
    (266, 101209), (400, 101215), (401, 101217), (402, 101213), (413, 101214), (430, 101225),
    (431, 101220), (462, 101222), (468, 101224), (469, 101223), (500, 101232), (501, 101233),
    (502, 101235), (503, 101236), (545, 101237), (546, 101239), (548, 101238), (549, 101240),
    (566, 101241), (611, 101247), (613, 101250), (614, 101249), (615, 101248), (655, 101253),
    (656, 101252), (673, 101254), (674, 101255), (699, 101257), (700, 101261), (701, 101263),
    (770, 101268), (771, 101269), (813, 101272), (818, 101270), (847, 101275), (848, 101276),
    (849, 101277), (875, 101273), (876, 101274),
    (15, 101002), (16, 101003), (80, 101004), (139, 101006), (142, 101005), (172, 101001),
    (202, 101008), (507, 101009), (702, 101010),
];

static GATHERS: LazyLock<HashMap<u64, u64>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/gathers.json")).expect("data/gathers.json")
});

/// One walk without a teleport.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// `None` when the player has none near enough.
    pub start: Option<Gate>,
    /// A closer one, still locked. Without a start, the one to unlock first.
    pub locked: Option<Gate>,
    pub stops: Vec<Place>,
    /// In metres, in a straight line from one stop to the next.
    pub length: f32,
}

impl Step {
    fn new(ground: Ground, start: Option<&Gate>, stops: Vec<Place>, gates: &Gates) -> Self {
        let map = ground.map;
        let first = stops[0];
        let from = start.map(|gate| ground.walk(gate.at, first.at));
        // Worth unlocking: it would save a teleport's worth of walk.
        let closer = gates.locked.iter().filter(|gate| gate.floor == first.floor);
        let closer: Vec<_> = closer.copied().collect();
        let closer = ground.nearest(&closer, first.at);
        let closer = closer.filter(|(away, _)| from.is_none_or(|from| away + TELEPORT < from));
        let between = stops.windows(2).map(|w| map.distance(w[0].at, w[1].at));
        let straight = start.map(|gate| map.distance(gate.at, first.at));
        Self {
            start: start.cloned(),
            locked: closer.map(|(_, gate)| gate.clone()),
            length: straight.unwrap_or_default() + between.sum::<f32>(),
            stops,
        }
    }

    /// What is only worth going to once this teleport point is unlocked.
    fn later(map: &Map, gate: &Gate, stops: Vec<Place>) -> Self {
        Self {
            start: None,
            locked: Some(gate.clone()),
            length: length(Ground { map, water: None }, gate.at, &stops),
            stops,
        }
    }

    /// The player has to unlock a teleport point first.
    pub fn is_locked(&self) -> bool {
        self.start.is_none() && self.locked.is_some()
    }

    /// Metres for each thing to gather.
    fn price(&self) -> f32 {
        (self.length + TELEPORT) / self.stops.len() as f32
    }
}

/// Whether the player can go to one of these places from a teleport point that they have.
pub fn is_near(
    map: &Map,
    places: &[Place],
    gates: &[Gate],
    unlocked: Option<&BTreeSet<u64>>,
) -> bool {
    // The water would take too long for a whole list.
    let ground = Ground { map, water: None };
    let gates = Gates::new(gates, unlocked);
    let mut places = places.iter();
    places.any(|place| gates.before(ground, place).is_none())
}

pub fn item_of(label: u64) -> Option<u64> {
    let known = ITEMS.iter().find(|(known, _)| *known == label);
    known.map(|(_, item)| *item)
}

/// Whether a route can be made for this item.
pub fn is_gathered(item: u64) -> bool {
    ITEMS.iter().any(|(_, known)| *known == item)
}

/// What an object of the game gives once gathered.
pub fn gathered_from(gadget: u64) -> Option<u64> {
    GATHERS.get(&gadget).copied()
}
