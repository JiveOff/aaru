//! What is left to take around the player: a small radar with the north at the top, or
//! marks in a circle around the character.
//!
//! Only what the game itself has announced. The other points of the official map stay on
//! the Map page: this close, the game would have announced them, so most are already taken.

use aaru_core::guide::Now;
use aaru_core::images::LABELS;
use aaru_core::map::{self, Kind, Map};
use aaru_core::world::{Player, Progress, State, Task};
use gpui_kit::assets::IconName;
use serde::{Deserialize, Serialize};

use crate::settings::MapFilters;

use super::guide::{behind, label_file, seen};
use super::node::Polygon;
use super::*;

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
const BADGE: f32 = 28.;
/// The nearest one, named under the disc.
const NEAREST: f32 = 36.;
/// From the middle of the disc to a badge at the end of the range.
pub(super) const REACH: f32 = DISC / 2. - 17.;
/// The radar zooms while the nearest one is between these distances, in metres.
const ZOOM: [f32; 2] = [10., 40.];
/// What it shows then, in metres, from the middle to a badge at the end.
const CLOSEST: f32 = 18.;
/// What its ring can stand for, in metres.
const RINGS: [f32; 7] = [75., 50., 35., 25., 15., 10., 5.];
/// Radius of the circle around the character, and of the badges outside it.
const CIRCLE: f32 = 300.;
const BADGES: f32 = 344.;
/// A mark fades out this close to another element of the overlay.
const FREE: f32 = 16.;
/// The badges of the circle, from the nearest to the furthest: size, and opacity of the mark.
const NEAR: [f32; 2] = [46., 1.];
const FAR: [f32; 2] = [32., 0.5];
/// The least difference, in metres, between the nearest one and one shown as the furthest.
const DEPTH: f32 = 60.;
/// How far the stops of a route after the next one are, at least, between both.
const AFTER: f32 = 0.5;
/// Stops of a route closer than this are one mark, in metres.
const ONE: f32 = 10.;
/// Between two marks, in degrees: the width of a label at this distance.
const APART: f32 = 13.5;
/// Further away, they would hide each other.
const AROUND: usize = 6;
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

/// What the player chose.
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
    /// The map to show behind the radar.
    land: Option<&'static Map>,
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    what: What,
    at: [f32; 3],
    name: String,
    state: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Chest(Kind),
    Task(Task),
    /// What a route is for, with its icon on the official map.
    Material(Option<String>),
}

/// Where something is from the player.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    /// In metres, without the height.
    away: f32,
    /// Clockwise from the north, in degrees.
    toward: f32,
    /// How much higher.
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
        Self::around(player, found, chosen).map(|nearby| nearby.over(settings))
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
            let at = seen(guide, model, stop.at).unwrap_or_else(|| {
                let [x, _, z] = guide.map.ground(stop.at);
                [x, player.at[1], z]
            });
            let close = |other: &Found| Way::new(other.at, at).away < ONE;
            let far = Way::new(player.at, at).away > range;
            if !found.is_empty() && far || found.iter().any(close) {
                continue;
            }
            let image = guide.image.as_deref().and_then(label_file);
            found.push(Found {
                what: What::Material(image.map(str::to_owned)),
                at,
                name: guide.name.clone(),
                state: "",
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
        })
    }

    fn over(self, settings: &Settings) -> Self {
        let on = settings.overlay_map && settings.images;
        Self {
            land: map::of(self.player.scene).filter(|_| on),
            ..self
        }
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

    /// Made up, for the settings and the first launch. After `time` seconds of a walk in a
    /// circle.
    pub fn example(settings: &Settings, time: f32) -> Option<Self> {
        const FACING: f32 = 338.;
        /// Windrise, in Mondstadt: what the map shows behind the radar.
        const HERE: [f32; 3] = [1928., 196., -1226.];
        /// Radius in metres, and degrees per second.
        const WALK: (f32, f32) = (14., 17.);
        let chosen = settings.overlay_chests;
        let map = Text::of(settings.language).map;
        let chest = |kind, at| Found {
            what: What::Chest(kind),
            at,
            name: map.chest(kind).to_owned(),
            state: map.to_take,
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
            },
        ];
        let facing = FACING + time * WALK.1;
        let ((sin, cos), (sin_first, cos_first)) =
            (facing.to_radians().sin_cos(), FACING.to_radians().sin_cos());
        let (north, east) = (sin - sin_first, cos_first - cos);
        let player = Player {
            scene: 3,
            at: [HERE[0] + north * WALK.0, HERE[1], HERE[2] - east * WALK.0],
            facing: facing.rem_euclid(360.),
        };
        let nearby = Self::around(player, found, chosen).filter(|_| chosen.on);
        nearby.map(|nearby| nearby.over(settings))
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
    let chests = model.world.chests.iter().filter(|c| {
        c.scene == scene && c.state != State::Opened && !filters.hidden.contains(&c.kind)
    });
    let chests = chests.map(|c| Found {
        what: What::Chest(c.kind),
        at: c.at,
        name: match c.kind {
            Kind::Oculus(item) => names.material(item).unwrap_or_default().to_owned(),
            kind => map.chest(kind).to_owned(),
        },
        state: map.state(c.kind, Some(c.state)),
    });
    let challenges = model
        .world
        .challenges
        .iter()
        .filter(|c| filters.challenges && c.scene == scene && c.progress != Progress::Done);
    let challenges = challenges.map(|c| Found {
        what: What::Task(c.task),
        at: c.place(),
        name: map.task(c.task).to_owned(),
        state: map.progress(c.progress),
    });
    chests.chain(challenges).collect()
}

impl Drawing<'_> {
    /// `player`: on their way to the last position known. `span`: see [`Nearby::span`].
    /// `taken`: see [`Drawing::taken`].
    pub(super) fn nearby(
        &self,
        nearby: &Nearby,
        player: Player,
        span: f32,
        taken: &[[f32; 4]],
    ) -> Node {
        let ways = nearby.found.iter();
        let ways: Vec<_> = ways.map(|f| (f, Way::new(player.at, f.at))).collect();
        let shape = nearby.shape;
        let radar = shape
            .has_radar()
            .then(|| self.radar(nearby.land, span, player, &ways));
        let circle = shape
            .has_circle()
            .then(|| self.circle(nearby, player, &ways, taken));
        div().absolute().inset_0().children(circle).children(radar)
    }

    fn radar(
        &self,
        land: Option<&'static Map>,
        span: f32,
        player: Player,
        ways: &[(&Found, Way)],
    ) -> Node {
        let ui = self.ui;
        let [left, top] = self.layout.radar.position(RADAR, self.screen);
        let metres_away = ring(span);
        let half = REACH * metres_away / span;
        let middle = DISC / 2.;
        let circle = div()
            .absolute()
            .left(ui.px(middle - half))
            .top(ui.px(middle - half))
            .size(ui.px(half * 2.))
            .rounded_full()
            .border_1()
            .border_color(rgba(0xffffff1c));
        let label = |top: f32| {
            h_flex()
                .absolute()
                .left_0()
                .right_0()
                .top(ui.px(top))
                .justify_center()
                .text_size(ui.px(11.))
                .line_height(ui.px(14.))
        };
        let north = label(3.)
            .font_weight(FontWeight::BOLD)
            .text_color(theme::secondary())
            .child(self.text.map.north);
        let scale = label(middle + half - 7.).text_color(faint()).child(
            div()
                .px(ui.px(4.))
                .bg(rgb(0x15171a))
                .child(metres(metres_away)),
        );
        // The nearest one is above the others.
        let badges = ways.iter().enumerate().rev().map(|(i, (found, way))| {
            let out = (way.away / span).min(1.) * REACH;
            let (sin, cos) = way.toward.to_radians().sin_cos();
            let size = if i == 0 { NEAREST } else { BADGE };
            badge(found, *way, size, ui)
                .absolute()
                .left(ui.whole(middle + sin * out - size / 2.))
                .top(ui.whole(middle - cos * out - size / 2.))
                // Further than shown: only its direction is right.
                .opacity(if way.away > span { 0.45 } else { 1. })
        });
        let disc = div()
            .relative()
            .flex_shrink_0()
            .size(ui.px(DISC))
            .rounded_full()
            .bg(rgba(0xffffff0c))
            .children(land.map(|map| {
                let zoom = REACH / span / map.detail();
                behind(map, map.place(player.at), zoom, ui)
            }))
            .child(circle)
            .child(north)
            .children(badges)
            // Over them, or it could not be read.
            .child(scale)
            .child(arrow(player.facing, middle, ui));
        panel(ui, 0.8)
            .flex_col()
            .items_stretch()
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .w(ui.px(RADAR[0]))
            .h(ui.px(RADAR[1]))
            .p(ui.px(PADDING))
            .gap(ui.px(LINE_GAP))
            .child(disc)
            .children(ways.first().map(|(found, way)| self.nearest(found, *way)))
    }

    /// The nearest one in words.
    fn nearest(&self, found: &Found, way: Way) -> Node {
        let (map, ui) = (self.text.map, self.ui);
        let detail = if way.up.abs() < LEVEL {
            found.state.to_owned()
        } else {
            let word = if way.up > 0. { map.higher } else { map.lower };
            format!("{} {word}", metres(way.up.abs()))
        };
        h_flex()
            .h(ui.px(LINE))
            .gap(ui.px(9.))
            .child(drawn(found, 26., ui))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .line_height(ui.px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(found.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(ui.px(12.))
                            .line_height(ui.px(16.))
                            .text_color(faint())
                            .child(detail),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(ui.px(18.))
                    .font_weight(FontWeight::BOLD)
                    .child(metres(way.away)),
            )
    }

    /// What is ahead of the character is at the top. The game never tells where the camera
    /// looks: this is right while walking, not while looking around.
    fn circle(
        &self,
        nearby: &Nearby,
        player: Player,
        ways: &[(&Found, Way)],
        taken: &[[f32; 4]],
    ) -> Node {
        let ui = self.ui;
        let middle = self.screen.map(|side| side / 2.);
        let circle = div()
            .absolute()
            .left(ui.px(middle[0] - CIRCLE))
            .top(ui.px(middle[1] - CIRCLE))
            .size(ui.px(CIRCLE * 2.))
            .rounded_full()
            .border_1()
            .border_color(rgba(0xffffff30));
        let ways = &ways[..ways.len().min(AROUND)];
        let places = spread(&ways.iter().map(|(_, way)| way.toward).collect::<Vec<_>>());
        let nearest = ways.first().map_or(0., |(_, way)| way.away);
        let marks = ways.iter().zip(places).enumerate().rev();
        let marks = marks.map(|(i, ((found, way), place))| {
            let turn = way.toward - player.facing;
            // The tip shows the way, even when the badge had to make room.
            let on = |out: f32, axis: usize| {
                let toward = if out == CIRCLE {
                    turn
                } else {
                    place - player.facing
                };
                let (sin, cos) = toward.to_radians().sin_cos();
                middle[axis] + [sin, -cos][axis] * out
            };
            let tip = [[0., -9.], [6., 6.], [0., 3.], [-6., 6.]];
            let tip = polygon(&tip, turn, 20., theme::yellow(), ui)
                .left(ui.px(on(CIRCLE, 0) - 10.))
                .top(ui.px(on(CIRCLE, 1) - 10.));
            let label = h_flex()
                .absolute()
                .left(ui.whole(on(BADGES, 0) - 40.))
                .top(ui.whole(on(BADGES, 1) + 22.))
                .w(ui.px(80.))
                .justify_center()
                .child(
                    div()
                        .px(ui.px(6.))
                        .rounded(ui.px(5.))
                        .bg(rgba(0x0c0d0ecc))
                        .font_weight(FontWeight::BOLD)
                        .child(metres(way.away)),
                );
            let least = if nearby.of_route && i > 0 { AFTER } else { 0. };
            let [size, clear] = prominence(way.away, nearest, nearby.range, least);
            let badge = badge(found, *way, size, ui)
                .absolute()
                .left(ui.whole(on(BADGES, 0) - size / 2.))
                .top(ui.whole(on(BADGES, 1) - size / 2.));
            // From the top of the badge to the end of its label, sign included.
            let mark = [on(BADGES, 0) - 40., on(BADGES, 1) - 26., 80., 68.];
            let gaps = taken.iter().map(|area| gap(mark, *area));
            let free = gaps.fold(FREE, f32::min) / FREE;
            div()
                .opacity(free.max(0.) * clear)
                .child(tip)
                .child(badge)
                .child(label)
        });
        div().child(circle).children(marks)
    }
}

/// Size and opacity on the circle. Counted from the nearest one: it always stands out, and
/// nothing jumps when another one takes its place. `least`: 0 to be as clear as it, up to 1.
fn prominence(away: f32, nearest: f32, range: f32, least: f32) -> [f32; 2] {
    let far = ((away - nearest) / (range - nearest).max(DEPTH)).clamp(least, 1.);
    [0, 1].map(|i| NEAR[i] + (FAR[i] - NEAR[i]) * far)
}

/// Moves these directions away from each other, as little as possible, when they are closer than
/// `APART`. In degrees.
fn spread(toward: &[f32]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..toward.len()).collect();
    let angle = |i: usize| toward[i].rem_euclid(360.);
    order.sort_by(|a, b| angle(*a).total_cmp(&angle(*b)));
    // Starts after the widest gap: nothing is pushed across it.
    let count = order.len();
    let before = |i: usize| {
        let gap = angle(order[i]) - angle(order[(i + count - 1) % count]);
        if i == 0 { gap + 360. } else { gap }
    };
    let first = (0..count).max_by(|a, b| before(*a).total_cmp(&before(*b)));
    order.rotate_left(first.unwrap_or_default());
    let start = order.first().map_or(0., |i| angle(*i));
    // Groups that touch: where they start, as a sum, and how many.
    let mut groups: Vec<(f32, usize)> = Vec::new();
    for (rank, i) in order.iter().enumerate() {
        let wanted = (angle(*i) - start).rem_euclid(360.) - rank as f32 * APART;
        let mut group = (wanted, 1);
        while let Some(last) = groups.pop_if(|l| l.0 / l.1 as f32 >= group.0 / group.1 as f32) {
            group = (group.0 + last.0, group.1 + last.1);
        }
        groups.push(group);
    }
    let mut places = vec![0.; count];
    let moved = groups
        .iter()
        .flat_map(|(sum, count)| std::iter::repeat_n(sum / *count as f32, *count));
    for ((rank, i), at) in order.iter().enumerate().zip(moved) {
        places[*i] = start + at + rank as f32 * APART;
    }
    places
}

/// Between two areas: left, top, width and height. Negative when they overlap.
fn gap(a: [f32; 4], b: [f32; 4]) -> f32 {
    let along = |axis: usize| {
        let ends = [a, b].map(|area| area[axis] + area[axis + 2]);
        (a[axis] - ends[1]).max(b[axis] - ends[0])
    };
    along(0).max(along(1))
}

/// What the ring of the radar stands for, in metres: a round number, at most halfway.
fn ring(span: f32) -> f32 {
    let mut rings = RINGS.into_iter();
    rings.find(|ring| *ring <= span / 2.).unwrap_or(span / 2.)
}

pub(super) fn metres(length: f32) -> String {
    format!("{length:.0} m")
}

/// Its picture in a disc, with a sign when it is higher or lower.
fn badge(found: &Found, way: Way, size: f32, ui: Ui) -> Node {
    let height = (way.up.abs() >= LEVEL).then(|| {
        let turn = if way.up > 0. { 0. } else { 180. };
        let tip = [[0., -3.5], [4., 2.5], [-4., 2.5]];
        div()
            .absolute()
            .right(ui.px(-5.))
            .top(ui.px(-5.))
            .size(ui.px(14.))
            .rounded_full()
            .bg(theme::yellow())
            .child(polygon(&tip, turn, 14., rgb(0x111315).into(), ui))
    });
    h_flex()
        .justify_center()
        .size(ui.px(size))
        .rounded_full()
        .border(ui.px(1.5))
        .border_color(theme::yellow())
        .bg(rgb(0x161718))
        .child(drawn(found, size * 0.66, ui))
        .children(height)
}

fn drawn(found: &Found, size: f32, ui: Ui) -> Node {
    let size = ui.px(size);
    let child = match &found.what {
        What::Chest(kind) => {
            let (folder, name) = kind.image();
            Child::Whole { folder, name, size }
        }
        What::Task(task) => Child::Icon {
            icon: match task {
                Task::Challenge => IconName::Trophy,
                Task::Seelie => IconName::Sparkles,
            },
            color: theme::yellow(),
            size: size * 0.8,
        },
        What::Material(Some(name)) => Child::Whole {
            folder: LABELS,
            name: name.clone(),
            size,
        },
        What::Material(None) => Child::Icon {
            icon: IconName::MapPin,
            color: theme::yellow(),
            size: size * 0.8,
        },
    };
    h_flex()
        .justify_center()
        .flex_shrink_0()
        .size(size)
        .child(child)
}

/// The same as on the Map page.
pub(super) fn arrow(facing: f32, middle: f32, ui: Ui) -> Node {
    let corners = [[0., -10.], [7.5, 8.], [0., 4.], [-7.5, 8.]];
    let part = |grow: f32, color| {
        let corners = corners.map(|corner| corner.map(|v| v * grow));
        polygon(&corners, facing, 30., color, ui)
            .left(ui.px(middle - 15.))
            .top(ui.px(middle - 15.))
    };
    div()
        .child(part(1.35, gpui_kit::white()))
        .child(part(1., rgb(0x4cc2ff).into()))
}

/// In a square of this size. `corners` are counted from its middle, then turned clockwise.
pub(super) fn polygon(corners: &[[f32; 2]], turn: f32, size: f32, color: Hsla, ui: Ui) -> Node {
    let (sin, cos) = turn.to_radians().sin_cos();
    let corners = corners.iter().map(|[x, y]| {
        let (x, y) = (x * cos - y * sin, x * sin + y * cos);
        [x, y].map(|v| ui.px(v + size / 2.))
    });
    div().absolute().size(ui.px(size)).child(Polygon {
        corners: corners.collect(),
        color,
        size: ui.px(size),
    })
}

#[cfg(test)]
mod tests {
    use super::{Chests, Found, Kind, Nearby, Player, Shape, Way, What};
    use crate::settings::Settings;

    fn chest(at: [f32; 3]) -> Found {
        Found {
            what: What::Chest(Kind::Common),
            at,
            name: String::new(),
            state: "",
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
        close(super::spread(&[]), &[]);
        close(super::spread(&[-90.]), &[270.]);
        close(super::spread(&[10., 100., -120.]), &[10., 100., 240.]);
        // Each goes half of the way, across the north too.
        close(super::spread(&[100., 98.]), &[105.75, 92.25]);
        close(super::spread(&[1., 200., -1.]), &[6.75, 200., 353.25]);
        // Pushed against the next one, which moves too.
        close(super::spread(&[0., 1., 14.]), &[351.5, 5., 18.5]);
        close(super::spread(&[110., 112., 111.]), &[97.5, 124.5, 111.]);
    }

    #[test]
    fn the_nearest_mark_stands_out() {
        let of = |away| super::prominence(away, 24., 150., 0.);
        assert_eq!((of(24.), of(150.)), (super::NEAR, super::FAR));
        assert!(of(50.)[1] > of(100.)[1] && of(50.)[0] > of(100.)[0]);
        // At the end of the range, the only ones around are nearly as clear.
        assert!(super::prominence(148., 140., 150., 0.)[1] > 0.9);
        // The next stop of a route is not always the nearest one.
        let after = super::prominence(5., 40., 150., super::AFTER);
        assert!(after[0] < super::NEAR[0] && after[1] < super::NEAR[1]);
    }

    #[test]
    fn marks_keep_away_from_the_other_elements() {
        let log = [600., 200., 700., 62.];
        assert!(super::gap([920., 170., 80., 68.], log) < 0.);
        assert_eq!(super::gap([920., 100., 80., 68.], log), 32.);
        assert_eq!(super::gap([1310., 300., 80., 68.], log), 38.);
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
                assert!(super::ring(near) <= near / 2.);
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
                Nearby::example(&settings, 0.)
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
