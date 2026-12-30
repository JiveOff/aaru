//! What moves on the Map page: the points that come and go, the list, the camera.
//!
//! The points of a kind move together, from the time their kind was turned on: nothing is
//! kept for each of them, and neither a zoom nor a drag starts anything again.

use super::super::motion::{glide, smooth};
use super::*;
use aaru_core::map::guide::Source;

/// How long a point takes to grow, then to leave.
const GROW: f32 = 0.26;
const LEAVE: f32 = 0.16;
/// Between the first point, in the middle of the window, and the last one, at its edge.
const SPREAD: f32 = 0.24;
/// A row of the list that lights up, or a group that unfolds.
const TURN: f32 = 0.3;
/// Between two lines of a group that unfolds.
const LINE: f32 = 0.045;
/// Lines further down arrive with this one.
const LAST_LINE: usize = 8;
const ARRIVE: f32 = 0.24;
/// The camera: a zoom answers the hand, a flight to a place takes its time.
pub(super) const ZOOM: f32 = 0.2;
pub(super) const FLIGHT: f32 = 0.5;
/// Further than this many windows, the camera is there at once: the map would rush by.
const FAR: f32 = 1.5;

/// Points that a switch of the list shows or hides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Layer {
    Chests(ChestKind),
    /// A kind of points of the official map.
    Points(u64),
    Challenges,
    Puzzles,
    Opened,
    LikelyOpened,
    Unseen,
    /// World Quests that the game has not opened.
    ClosedQuests,
}

impl Layer {
    /// The one that goes with the state of a chest, or of a point of the official map.
    pub(super) fn of(state: Option<State>) -> Option<Self> {
        match state {
            Some(State::Opened) => Some(Self::Opened),
            Some(State::LikelyOpened) => Some(Self::LikelyOpened),
            Some(_) => None,
            None => Some(Self::Unseen),
        }
    }
}

/// What can be turned on in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Toggle {
    Layer(Layer),
    Trail,
    Names,
    /// What the official map adds to the list, once it is there.
    Official,
    /// The plan of a floor.
    Floor(u64),
    /// Groups that unfold: of points, and of materials.
    Group(u64),
    Materials(u64),
}

/// The points of a layer on their way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wave {
    /// Seconds since they started to come, then to leave.
    came: f32,
    left: Option<f32>,
    /// They were not all gone when they came back.
    floor: f32,
    /// Where they start from on the map, and how far the last ones are.
    from: [f32; 2],
    reach: f32,
}

impl Wave {
    /// Size of the point that is there, from 0 to 1.
    pub(super) fn size(&self, at: [f32; 2]) -> f32 {
        let away = (at[0] - self.from[0]).hypot(at[1] - self.from[1]) / self.reach.max(1.);
        let came = smooth(self.came, (away.min(1.) * SPREAD, GROW));
        came.max(self.floor) * self.staying()
    }

    fn staying(&self) -> f32 {
        1. - self.left.map_or(0., |time| smooth(time, (0., LEAVE)))
    }

    /// `false` once nothing moves any more.
    fn advance(&mut self, by: f32) -> bool {
        match &mut self.left {
            Some(time) => {
                *time += by;
                *time < LEAVE
            }
            None => {
                self.came += by;
                self.came < SPREAD + GROW
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Turn {
    on: bool,
    /// How much it was on at the start.
    from: f32,
    time: f32,
}

impl Turn {
    fn now(&self) -> f32 {
        let to = f32::from(u8::from(self.on));
        self.from + (to - self.from) * smooth(self.time, (0., TURN))
    }

    fn length(&self) -> f32 {
        match self.on {
            true => LAST_LINE as f32 * LINE + ARRIVE,
            false => TURN,
        }
        .max(TURN)
    }
}

/// How much of something is on, from 0 to 1.
#[derive(Clone, Copy)]
pub(super) struct Light {
    pub(super) on: f32,
    turn: Option<Turn>,
}

impl Light {
    pub(super) fn moves(&self) -> bool {
        self.turn.is_some()
    }

    /// Arrival of a line of the group that unfolds.
    pub(super) fn line(&self, place: usize) -> f32 {
        match self.turn {
            Some(turn) if turn.on => {
                let delay = place.min(LAST_LINE) as f32 * LINE;
                smooth(turn.time, (delay, ARRIVE)).max(turn.from)
            }
            _ => self.on,
        }
    }

    /// From 0 to 1 for what has just been turned on, and 1 for everything else.
    pub(super) fn pop(&self) -> f32 {
        match self.turn {
            Some(turn) if turn.on => self.on,
            _ => 1.,
        }
    }
}

#[derive(Clone, Copy)]
struct Flight {
    from: Camera,
    to: Camera,
    time: f32,
    length: f32,
}

impl Flight {
    fn now(&self) -> Camera {
        let done = if self.length > ZOOM {
            glide(self.time / self.length)
        } else {
            smooth(self.time, (0., self.length))
        };
        let (from, to) = (self.from, self.to);
        let zoom = from.zoom * (to.zoom / from.zoom).powf(done);
        // With a zoom, one point of the window stays still: the map grows around it.
        let gap = 1. / from.zoom - 1. / to.zoom;
        let moved = if (to.zoom / from.zoom).ln().abs() < 0.02 {
            done
        } else {
            (1. / from.zoom - 1. / zoom) / gap
        };
        let centre = [0, 1].map(|i| from.centre[i] + (to.centre[i] - from.centre[i]) * moved);
        Camera {
            map: to.map,
            centre,
            zoom,
        }
    }
}

#[derive(Default)]
pub(in crate::view) struct Moves {
    /// The layers on display at the last frame.
    shown: HashSet<Layer>,
    waves: HashMap<Layer, Wave>,
    turns: HashMap<Toggle, Turn>,
    flight: Option<Flight>,
    /// What was clicked on the map, and its card since then.
    chosen: Option<Chosen>,
    card: Option<f32>,
    /// The route on display, in the same way.
    route: Option<Source>,
    path: Option<f32>,
}

impl Moves {
    /// Nothing is kept of another map, or once the page is left.
    pub(super) fn leave(&mut self) {
        *self = Self::default();
    }

    pub(in crate::view) fn advance(&mut self, by: f32) {
        self.waves.retain(|_, wave| wave.advance(by));
        self.turns.retain(|_, turn| {
            turn.time += by;
            turn.time < turn.length()
        });
        if let Some(flight) = &mut self.flight {
            flight.time += by;
        }
        for time in [&mut self.card, &mut self.path] {
            *time = time.map(|time| time + by).filter(|time| *time < TURN);
        }
    }

    pub(in crate::view) fn moving(&self) -> bool {
        !self.waves.is_empty()
            || !self.turns.is_empty()
            || self.flight.is_some()
            || self.card.is_some()
            || self.path.is_some()
    }

    /// Compares what is on display with the last frame. `from`: the middle of the window
    /// on the map, and how far its corners are.
    pub(super) fn follow(
        &mut self,
        layers: HashSet<Layer>,
        (from, reach): ([f32; 2], f32),
        animated: bool,
    ) {
        if animated {
            for layer in layers.difference(&self.shown) {
                let back = self.waves.get(layer).map_or(0., Wave::staying);
                let wave = Wave {
                    came: 0.,
                    left: None,
                    floor: back,
                    from,
                    reach,
                };
                self.waves.insert(*layer, wave);
            }
            for layer in self.shown.difference(&layers) {
                let wave = self.waves.entry(*layer).or_insert(Wave {
                    came: SPREAD + GROW,
                    left: None,
                    floor: 0.,
                    from,
                    reach,
                });
                wave.left = Some(0.);
            }
        } else {
            self.waves.clear();
        }
        self.shown = layers;
    }

    /// The layers turned off whose points are not gone yet.
    pub(super) fn leaving(&self) -> impl Iterator<Item = Layer> {
        let leaving = self.waves.iter().filter(|(_, wave)| wave.left.is_some());
        leaving.map(|(layer, _)| *layer)
    }

    /// Size of a point that belongs to these layers, from 0 to 1.
    pub(super) fn size(&self, layers: &[Option<Layer>], at: [f32; 2]) -> f32 {
        if self.waves.is_empty() {
            return 1.;
        }
        let waves = layers
            .iter()
            .flatten()
            .filter_map(|layer| self.waves.get(layer));
        waves.map(|wave| wave.size(at)).fold(1., f32::min)
    }

    /// Before the change: `on` is what it becomes.
    pub(super) fn turn(&mut self, toggle: Toggle, on: bool, animated: bool) {
        if animated {
            let from = self.light(toggle, !on).on;
            let turn = Turn { on, from, time: 0. };
            self.turns.insert(toggle, turn);
        }
    }

    pub(super) fn light(&self, toggle: Toggle, on: bool) -> Light {
        let turn = self.turns.get(&toggle).copied();
        let still = f32::from(u8::from(on));
        Light {
            on: turn.map_or(still, |turn| turn.now()),
            turn,
        }
    }

    /// Takes over from wherever the camera is.
    pub(super) fn fly(&mut self, from: Camera, to: Camera, length: f32, window: Size<Pixels>) {
        let zoom = from.zoom.min(to.zoom);
        let away = (to.centre[0] - from.centre[0]).hypot(to.centre[1] - from.centre[1]);
        let sides = window.width.as_f32().max(window.height.as_f32());
        let near = from.map == to.map && away * zoom <= sides * FAR;
        self.flight = near.then_some(Flight {
            from,
            to,
            time: 0.,
            length,
        });
    }

    pub(super) fn land(&mut self) {
        self.flight = None;
    }

    /// Where the camera goes.
    pub(super) fn aim(&self) -> Option<Camera> {
        self.flight.map(|flight| flight.to)
    }

    /// The camera of this frame, if it is flying. `player`: the one it follows.
    pub(super) fn camera(&mut self, player: Option<[f32; 2]>) -> Option<Camera> {
        let flight = self.flight.as_mut()?;
        flight.to.centre = player.unwrap_or(flight.to.centre);
        if flight.time >= flight.length {
            return self.flight.take().map(|flight| flight.to);
        }
        Some(flight.now())
    }

    pub(super) fn follow_card(&mut self, chosen: Option<Chosen>, animated: bool) {
        if self.chosen != chosen {
            self.chosen = chosen;
            self.card = (animated && chosen.is_some()).then_some(0.);
        }
    }

    pub(super) fn follow_route(&mut self, route: Option<Source>, animated: bool) {
        if self.route != route {
            self.path = (animated && route.is_some()).then_some(0.);
            self.route = route;
        }
    }

    /// Arrival of the card, from 0 to 1.
    pub(super) fn card(&self) -> f32 {
        self.card.map_or(1., |time| smooth(time, (0., TURN)))
    }

    pub(super) fn path(&self) -> f32 {
        self.path.map_or(1., |time| smooth(time, (0., TURN)))
    }
}

/// What a group holds, for as long as it is not folded. `full` is its height, `room` the one
/// of the window: nobody sees the rest move.
pub(super) fn unfold(
    light: Light,
    inside: impl IntoElement,
    (full, room): (f32, f32),
) -> AnyElement {
    let height = px((full.min(room) * light.on).round());
    v_flex()
        .flex_shrink_0()
        // Still, its height is the one of what it holds.
        .when(light.on < 1., |this| this.h(height).overflow_hidden())
        .child(inside)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Camera, FLIGHT, GROW, LEAVE, Layer, MAPS, Moves, SPREAD, Toggle, ZOOM, px, size};

    const POINTS: Layer = Layer::Points(7);
    const HERE: ([f32; 2], f32) = ([100., 100.], 50.);

    fn turned_on() -> Moves {
        let mut moves = Moves::default();
        moves.follow([POINTS].into(), HERE, true);
        moves
    }

    #[test]
    fn points_come_from_the_middle_then_stop() {
        let mut moves = turned_on();
        let sizes = |moves: &Moves| {
            [[100., 100.], [130., 100.], [900., 100.]]
                .map(|at| moves.size(&[Some(POINTS), None], at))
        };
        assert_eq!(sizes(&moves), [0.; 3]);
        moves.advance(SPREAD);
        let [middle, near, far] = sizes(&moves);
        assert!(middle > near && near > far && far == 0.);
        // Another layer does not wait for this one.
        assert_eq!(moves.size(&[Some(Layer::Puzzles)], [900., 100.]), 1.);
        moves.advance(GROW + 0.01);
        assert_eq!(sizes(&moves), [1.; 3]);
        assert!(!moves.moving());
        // The same layers at the next frames, wherever the window is.
        moves.follow([POINTS].into(), ([5000., 0.], 10.), true);
        assert!(!moves.moving());
    }

    #[test]
    fn points_leave_and_can_come_back_halfway() {
        let mut moves = turned_on();
        moves.advance(1.);
        moves.follow([].into(), HERE, true);
        assert_eq!(moves.leaving().collect::<Vec<_>>(), [POINTS]);
        moves.advance(LEAVE / 4.);
        let left = moves.size(&[Some(POINTS)], [100., 100.]);
        assert!(left > 0. && left < 1.);
        moves.follow([POINTS].into(), HERE, true);
        assert!((moves.size(&[Some(POINTS)], [100., 100.]) - left).abs() < 0.001);
        assert_eq!(moves.leaving().count(), 0);
        moves.advance(1.);
        moves.follow([].into(), HERE, true);
        moves.advance(LEAVE);
        assert!(!moves.moving() && moves.leaving().count() == 0);
    }

    #[test]
    fn nothing_moves_without_animations() {
        let mut moves = Moves::default();
        moves.follow([POINTS].into(), HERE, false);
        moves.turn(Toggle::Group(1), true, false);
        assert!(!moves.moving());
        assert_eq!(moves.size(&[Some(POINTS)], [100., 100.]), 1.);
        assert_eq!(moves.light(Toggle::Group(1), true).on, 1.);
    }

    #[test]
    fn a_group_folds_from_where_it_is() {
        let mut moves = Moves::default();
        let group = Toggle::Group(1);
        moves.turn(group, true, true);
        assert_eq!(moves.light(group, true).on, 0.);
        moves.advance(0.05);
        let light = moves.light(group, true);
        assert!(light.on > 0. && light.on < 1. && light.line(0) > light.line(5));
        moves.turn(group, false, true);
        assert!((moves.light(group, false).on - light.on).abs() < 0.001);
        moves.advance(1.);
        assert_eq!(moves.light(group, false).on, 0.);
        assert!(!moves.moving());
    }

    #[test]
    fn the_camera_grows_around_what_is_under_the_mouse() {
        let window = size(px(800.), px(600.));
        let from = Camera {
            map: &MAPS[0],
            centre: [1000., 1000.],
            zoom: 0.5,
        };
        // The point at 1400 is 200 pixels from the middle at the start and at the end.
        let to = Camera {
            centre: [1200., 1000.],
            zoom: 1.,
            ..from
        };
        let mut moves = Moves::default();
        moves.fly(from, to, ZOOM, window);
        assert!(moves.camera(None) == Some(from));
        for _ in 0..5 {
            moves.advance(ZOOM / 6.);
            let now = moves.camera(None).unwrap();
            assert!(((1400. - now.centre[0]) * now.zoom - 200.).abs() < 0.1);
        }
        moves.advance(ZOOM);
        assert!(moves.camera(None) == Some(to));
        assert!(!moves.moving());
        // The other end of the world: at once.
        let far = Camera {
            centre: [9000., 9000.],
            ..from
        };
        moves.fly(from, far, FLIGHT, window);
        assert!(!moves.moving());
    }
}
