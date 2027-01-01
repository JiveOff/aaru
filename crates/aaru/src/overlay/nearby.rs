//! What is left to take around the player: a small radar with the north at the top, or
//! marks in a circle around the character.
//!
//! Only what the game itself has announced. The other points of the official map stay on
//! the Map page: this close, the game would have announced them, so most are already taken.

mod drawing;

use aaru_core::map;
use aaru_core::map::guide::Now;
use aaru_core::map::world::{Player, Progress, Task};
use aaru_core::map::{Kind, Map, floors};
use serde::{Deserialize, Serialize};

pub(super) use self::drawing::{arrow, floor_tag, polygon};
use super::guide::{Picture, picture_of, seen};
use super::land::Plan;
use super::*;
use crate::settings::MapFilters;
use crate::view::motion::glide;

/// Choices for `Chests::range`, in metres.
pub const RANGES: [u32; 3] = [50, 100, 150];

pub(super) const DISC: f32 = 222.;

pub(super) const PADDING: f32 = 13.;

pub(super) const LINE: f32 = 34.;

pub(super) const LINE_GAP: f32 = 10.;

/// Its border is part of it.
pub(super) const RADAR: [f32; 2] = [
    DISC + 2. * (PADDING + 1.),
    DISC + LINE_GAP + LINE + 2. * (PADDING + 1.),
];

/// From the middle of the disc to a badge at the end of the range.
pub(super) const REACH: f32 = DISC / 2. - 17.;

/// The radar zooms while the nearest one is between these distances, in metres.
const ZOOM: [f32; 2] = [10., 40.];

/// What it shows then, in metres, from the middle to a badge at the end.
const CLOSEST: f32 = 18.;

/// Stops of a route closer than this are one mark, in metres.
const ONE: f32 = 10.;

/// Under this difference, in metres, it is at the same height.
pub(super) const LEVEL: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Radar,
    Circle,
    Both,
}

impl Shape {
    pub const ALL: [Self; 3] = [Self::Radar, Self::Circle, Self::Both];

    pub(super) fn has_radar(self) -> bool {
        self != Self::Circle
    }

    /// Once `part`, the radar or the circle, is ticked or no longer is. There is always one.
    pub fn ticking(self, part: Self) -> Self {
        match (self, part) {
            (Self::Both, Self::Radar) => Self::Circle,
            (Self::Both, Self::Circle) => Self::Radar,
            (chosen, part) if chosen == part => chosen,
            _ => Self::Both,
        }
    }

    pub(super) fn has_circle(self) -> bool {
        self != Self::Radar
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chests {
    pub on: bool,
    pub shape: Shape,
    /// In metres.
    pub range: u32,
    pub in_fights: bool,
}

impl Default for Chests {
    fn default() -> Self {
        Self {
            on: false,
            shape: Shape::Radar,
            range: 150,
            in_fights: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Nearby {
    pub player: Player,
    /// The nearest first. Of a route: its next stop first.
    found: Vec<Found>,
    of_route: bool,
    /// In metres.
    pub range: f32,
    pub shape: Shape,
    land: Option<&'static Map>,
    plan: Option<Arc<Plan>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    what: What,
    at: [f32; 3],
    name: String,
    state: &'static str,
    /// Where it is when the player is not on the same floor.
    floor: Option<Elsewhere>,
}

/// Another floor than the player's.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Elsewhere {
    Surface,
    /// Its label, such as "B2".
    Floor(String),
}

impl Elsewhere {
    pub(super) fn words(&self, text: &Text) -> String {
        match self {
            Self::Surface => text.map.surface.to_owned(),
            Self::Floor(label) => label.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Chest(Kind),
    Task(Task),
    Material(Option<Picture>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    /// In metres, without the height.
    away: f32,
    /// Clockwise from the north, in degrees.
    toward: f32,
    up: f32,
}

impl Way {
    /// In the game, `x` goes north and `z` west.
    fn new(from: [f32; 3], to: [f32; 3]) -> Self {
        let (north, east) = (to[0] - from[0], from[2] - to[2]);
        Self {
            away: north.hypot(east),
            toward: east.atan2(north).to_degrees(),
            up: to[1] - from[1],
        }
    }
}

impl Nearby {
    /// `None` when nothing is left to take in the range.
    pub fn new(model: &Model, names: &Names, settings: &Settings) -> Option<Self> {
        let chosen = settings.overlay_chests;
        if !chosen.on || model.world.menu || fighting(model) && !chosen.in_fights {
            return None;
        }
        // Neither in a domain nor in someone else's world.
        let scene = model.world.world()?;
        let player = model.world.player.filter(|p| p.scene == scene)?;
        let found = left(
            model,
            &settings.map,
            names,
            Text::of(settings.language),
            scene,
        );
        let nearby = Self::around(player, found, chosen)?;
        Some(nearby.over(settings).on_floors(model, settings))
    }

    /// During a route: what it gathers, around the character, if that was wanted. The guide
    /// takes the place of the radar.
    pub fn of_route(model: &Model, settings: &Settings) -> Option<Self> {
        let chosen = settings.overlay_chests;
        let guide = model.guide.as_ref()?;
        let wanted = chosen.on && chosen.shape.has_circle() && !model.world.menu;
        if !wanted || !matches!(guide.now(), Now::Walk(_)) {
            return None;
        }
        let player = model.world.player?;
        let range = chosen.range as f32;
        let mut found: Vec<Found> = Vec::new();
        for stop in guide.next() {
            // The site does not know the height.
            let at = seen(guide, model, &stop).unwrap_or_else(|| {
                let [x, _, z] = guide.map.ground(stop.at);
                [x, player.at[1], z]
            });
            let close = |other: &Found| Way::new(other.at, at).away < ONE;
            let far = Way::new(player.at, at).away > range;
            if !found.is_empty() && far || found.iter().any(close) {
                continue;
            }
            let image = guide.image_at(stop.id).and_then(picture_of);
            let name = guide.name_at(stop.id).unwrap_or(&guide.name);
            found.push(Found {
                what: What::Material(image),
                at,
                name: name.to_owned(),
                state: "",
                floor: None,
            });
        }
        let away = |f: &Found| Way::new(player.at, f.at).away;
        let after = found.get_mut(1..).unwrap_or_default();
        after.sort_by(|a, b| away(a).total_cmp(&away(b)));
        Some(Self {
            player,
            found,
            of_route: true,
            range,
            shape: Shape::Circle,
            land: None,
            plan: None,
        })
    }

    fn over(self, settings: &Settings) -> Self {
        let on = settings.overlay_map && settings.images;
        Self {
            land: map::of(self.player.scene).filter(|_| on),
            ..self
        }
    }

    fn on_floors(mut self, model: &Model, settings: &Settings) -> Self {
        let scene = self.player.scene;
        let map = map::of(scene).filter(|_| settings.images);
        let known = map.and_then(|map| Some((map, floors::of(map, settings.language)?)));
        let Some((map, known)) = known else {
            return self;
        };
        let here = model.world.floor;
        let floor = known.around(here, map.place(self.player.at));
        self.plan = floor.filter(|_| self.land.is_some()).map(Plan::of);
        for found in &mut self.found {
            let floor = floors::at(scene, found.at, None);
            found.floor = elsewhere(&known, here, floor);
        }
        self
    }

    fn around(player: Player, mut found: Vec<Found>, chosen: Chests) -> Option<Self> {
        let range = chosen.range as f32;
        let away = |f: &Found| Way::new(player.at, f.at).away;
        found.retain(|f| away(f) <= range);
        found.sort_by(|a, b| away(a).total_cmp(&away(b)));
        (!found.is_empty()).then_some(Self {
            player,
            found,
            of_route: false,
            range,
            shape: chosen.shape,
            land: None,
            plan: None,
        })
    }

    /// How far the radar shows, in metres. It only depends on the distance: no limit to go back
    /// and forth across.
    pub fn span(&self, player: Player) -> f32 {
        let away = self.found.iter().map(|f| Way::new(player.at, f.at).away);
        let nearest = away.fold(f32::INFINITY, f32::min);
        let close = 1. - ((nearest - ZOOM[0]) / (ZOOM[1] - ZOOM[0])).clamp(0., 1.);
        self.range * (CLOSEST / self.range).min(1.).powf(close)
    }

    pub fn example(settings: &Settings) -> Option<Self> {
        /// Starfell Lake, in Mondstadt, and where the character faces: as on the picture of
        /// the first launch.
        const HERE: [f32; 3] = [2566., 214., -1331.];
        const FACING: f32 = 33.;
        let chosen = settings.overlay_chests;
        let map = Text::of(settings.language).map;
        let chest = |kind, at| Found {
            what: What::Chest(kind),
            at,
            name: map.chest(kind).to_owned(),
            state: map.to_take,
            floor: None,
        };
        let part = chosen.range as f32 / 100.;
        let place = |north: f32, west: f32, up: f32| {
            [HERE[0] + north * part, HERE[1] + up, HERE[2] + west * part]
        };
        let found = vec![
            chest(Kind::Exquisite, place(28., -25., 12.)),
            chest(Kind::Common, place(29., 60., 0.)),
            chest(Kind::Precious, place(-78., 24., -9.)),
            Found {
                what: What::Task(Task::Challenge),
                at: place(-37., -68., 0.),
                name: map.task(Task::Challenge).to_owned(),
                state: map.progress(Progress::ToDo),
                floor: None,
            },
        ];
        let player = Player {
            scene: 3,
            at: HERE,
            facing: FACING,
        };
        let nearby = Self::around(player, found, chosen).filter(|_| chosen.on);
        nearby.map(|nearby| nearby.over(settings))
    }

    /// The same at this time of a walk to the nearest one, then to the next. `walks`: when each
    /// begins and ends. It takes `turn` to face what it goes to, and `takes` to take it. `None`
    /// once nothing is left around.
    pub(super) fn walking<const N: usize>(
        &self,
        now: f32,
        walks: [[f32; 2]; N],
        turn: f32,
        takes: f32,
    ) -> Option<Self> {
        /// In metres, from what it goes to.
        const STOPS: f32 = 2.;
        let mut nearby = self.clone();
        let mut left = self.found.clone();
        for [from, to] in walks.into_iter().filter(|[from, _]| *from <= now) {
            let (start, goal) = (nearby.player, nearby.found.first()?.at);
            let way = Way::new(start.at, goal);
            let share = glide((now - from) / (to - from)) * (1. - STOPS / way.away.max(STOPS));
            let turned = (way.toward - start.facing + 540.).rem_euclid(360.) - 180.;
            let at = [0, 1, 2].map(|i| start.at[i] + (goal[i] - start.at[i]) * share);
            let player = Player {
                at,
                facing: start.facing + turned * glide((now - from + turn / 2.) / turn),
                ..start
            };
            if now >= to + takes {
                left.retain(|f| f.at != goal);
            }
            let chosen = Chests {
                range: nearby.range as u32,
                shape: nearby.shape,
                ..Chests::default()
            };
            nearby = Self {
                land: nearby.land,
                ..Self::around(player, left.clone(), chosen)?
            };
        }
        Some(nearby)
    }

    #[cfg(test)]
    pub(super) fn nearest(&self) -> f32 {
        Way::new(self.player.at, self.found[0].at).away
    }
}

/// `here`: the floor of the player.
pub(super) fn elsewhere(
    known: &floors::Floors,
    here: Option<u64>,
    floor: Option<u64>,
) -> Option<Elsewhere> {
    if floor == here {
        return None;
    }
    match floor {
        Some(floor) => Some(Elsewhere::Floor(known.get(floor)?.label.clone())),
        None => Some(Elsewhere::Surface),
    }
}

/// Everything known and not taken in this world, with the filters of the Map page.
fn left(
    model: &Model,
    filters: &MapFilters,
    names: &Names,
    text: &'static Text,
    scene: u64,
) -> Vec<Found> {
    let map = text.map;
    let chests = model
        .world
        .chests
        .iter()
        .filter(|c| c.scene == scene && !c.shown().is_opened() && filters.shows_kind(c.kind));
    let chests = chests.map(|c| Found {
        what: What::Chest(c.kind),
        at: c.at,
        name: match c.kind {
            Kind::Oculus(item) => names.material(item).unwrap_or_default().to_owned(),
            kind => map.chest(kind).to_owned(),
        },
        state: map.state(c.kind, Some(c.state)),
        floor: None,
    });
    let challenges = model.world.challenges.iter().filter(|c| {
        filters.shows_puzzle(c.task.label()) && c.scene == scene && c.progress != Progress::Done
    });
    let challenges = challenges.map(|c| Found {
        what: What::Task(c.task),
        at: c.place(),
        name: map.task(c.task).to_owned(),
        state: map.progress(c.progress),
        floor: None,
    });
    chests.chain(challenges).collect()
}

pub(super) fn metres(length: f32) -> String {
    format!("{length:.0} m")
}

#[cfg(test)]
mod tests {
    use aaru_core::map::Kind;
    use aaru_core::map::world::Player;

    use super::{Chests, Found, Nearby, Shape, Way, What};
    use crate::settings::Settings;

    fn chest(at: [f32; 3]) -> Found {
        Found {
            what: What::Chest(Kind::Common),
            at,
            name: String::new(),
            state: "",
            floor: None,
        }
    }

    #[test]
    fn points_towards_the_chest() {
        let from = [100., 200., -50.];
        let toward =
            |north: f32, west: f32| Way::new(from, [100. + north, 200., -50. + west]).toward;
        assert_eq!(toward(10., 0.), 0.);
        // `z` goes west.
        assert_eq!(toward(0., -10.), 90.);
        assert_eq!(toward(0., 10.), -90.);
        assert_eq!(toward(-10., 0.).abs(), 180.);
        let way = Way::new(from, [130., 212., -90.]);
        assert_eq!((way.away, way.up), (50., 12.));
    }

    #[test]
    fn keeps_what_is_in_the_range_the_nearest_first() {
        let player = Player {
            scene: 3,
            at: [0.; 3],
            facing: 0.,
        };
        let chosen = Chests {
            range: 100,
            ..Chests::default()
        };
        let places = [[90., 0., 0.], [0., 500., -20.], [101., 0., 0.]];
        let found = places.map(chest).to_vec();
        let nearby = Nearby::around(player, found, chosen).unwrap();
        let places: Vec<_> = nearby.found.iter().map(|f| f.at).collect();
        assert_eq!(places, [[0., 500., -20.], [90., 0., 0.]]);
        // Nothing left: the radar goes away.
        assert!(Nearby::around(player, vec![chest([0., 0., 150.])], chosen).is_none());
    }

    #[test]
    fn marks_make_room_for_each_other() {
        let close = |places: Vec<f32>, wanted: &[f32]| {
            assert_eq!(places.len(), wanted.len());
            for (place, wanted) in places.iter().zip(wanted) {
                let away = (place - wanted + 540.).rem_euclid(360.) - 180.;
                assert!(away.abs() < 0.01, "{places:?}");
            }
        };
        close(super::drawing::spread(&[]), &[]);
        close(super::drawing::spread(&[-90.]), &[270.]);
        close(
            super::drawing::spread(&[10., 100., -120.]),
            &[10., 100., 240.],
        );
        // Each goes half of the way, across the north too.
        close(super::drawing::spread(&[100., 98.]), &[105.75, 92.25]);
        close(
            super::drawing::spread(&[1., 200., -1.]),
            &[6.75, 200., 353.25],
        );
        // Pushed against the next one, which moves too.
        close(super::drawing::spread(&[0., 1., 14.]), &[351.5, 5., 18.5]);
        close(
            super::drawing::spread(&[110., 112., 111.]),
            &[97.5, 124.5, 111.],
        );
    }

    #[test]
    fn the_nearest_mark_stands_out() {
        let of = |away| super::drawing::prominence(away, 24., 150., 0.);
        assert_eq!(
            (of(24.), of(150.)),
            (super::drawing::NEAR, super::drawing::FAR)
        );
        assert!(of(50.)[1] > of(100.)[1] && of(50.)[0] > of(100.)[0]);
        // At the end of the range, the only ones around are nearly as clear.
        assert!(super::drawing::prominence(148., 140., 150., 0.)[1] > 0.9);
        // The next stop of a route is not always the nearest one.
        let after = super::drawing::prominence(5., 40., 150., super::drawing::AFTER);
        assert!(after[0] < super::drawing::NEAR[0] && after[1] < super::drawing::NEAR[1]);
    }

    #[test]
    fn marks_keep_away_from_the_other_elements() {
        let log = [600., 200., 700., 62.];
        assert!(super::drawing::gap([920., 170., 80., 68.], log) < 0.);
        assert_eq!(super::drawing::gap([920., 100., 80., 68.], log), 32.);
        assert_eq!(super::drawing::gap([1310., 300., 80., 68.], log), 38.);
    }

    #[test]
    fn zooms_on_what_is_very_close() {
        let from = |at| Player {
            scene: 3,
            at,
            facing: 0.,
        };
        for range in super::RANGES {
            let chosen = Chests {
                range,
                ..Chests::default()
            };
            let start = from([0.; 3]);
            let nearby = Nearby::around(start, vec![chest([45., 0., 0.])], chosen).unwrap();
            let span = |away: f32| nearby.span(from([45. - away, 0., 0.]));
            assert_eq!(span(45.), range as f32);
            assert!((span(5.) - super::CLOSEST).abs() < 0.01);
            // Little by little, and never out of the disc.
            for away in 1..45 {
                let (near, far) = (span(away as f32), span(away as f32 + 1.));
                assert!(near <= far && far - near < 11. && near > away as f32);
                assert!(super::drawing::ring(near) <= near / 2.);
            }
        }
    }

    #[test]
    fn one_way_to_show_them_is_always_ticked() {
        let (radar, circle, both) = (Shape::Radar, Shape::Circle, Shape::Both);
        assert!(radar.ticking(circle) == both && circle.ticking(radar) == both);
        assert!(both.ticking(circle) == radar && both.ticking(radar) == circle);
        assert!(radar.ticking(radar) == radar && circle.ticking(circle) == circle);
    }

    #[test]
    fn the_example_fits_every_range() {
        for range in super::RANGES {
            let example = |overlay_chests| {
                let settings = Settings {
                    overlay_chests,
                    ..Settings::default()
                };
                Nearby::example(&settings)
            };
            assert!(example(Chests::default()).is_none());
            let chosen = Chests {
                on: true,
                range,
                shape: Shape::Both,
                ..Chests::default()
            };
            assert_eq!(example(chosen).unwrap().found.len(), 4);
        }
    }
}
