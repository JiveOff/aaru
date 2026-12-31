//! The radar and the circle.

use aaru_core::map::world::{Player, Task};
use gpui_kit::assets::IconName;

use super::{
    DISC, Elsewhere, Found, LEVEL, LINE, LINE_GAP, Nearby, PADDING, RADAR, REACH, Way, What, metres,
};
use crate::assets::has_image;
use crate::overlay::guide::behind;
use crate::overlay::node::Polygon;
use crate::overlay::*;

const BADGE: f32 = 28.;

const NEAREST: f32 = 36.;

/// What its ring can stand for, in metres.
const RINGS: [f32; 7] = [75., 50., 35., 25., 15., 10., 5.];

/// Radius of the circle around the character, and of the badges outside it.
const CIRCLE: f32 = 300.;

const BADGES: f32 = 344.;

/// A mark fades out this close to another element of the overlay.
const FREE: f32 = 16.;

/// The badges of the circle, from the nearest to the furthest: size, and opacity of the mark.
pub(super) const NEAR: [f32; 2] = [46., 1.];

pub(super) const FAR: [f32; 2] = [32., 0.5];

/// The least difference, in metres, between the nearest one and one shown as the furthest.
const DEPTH: f32 = 60.;

/// How far the stops of a route after the next one are, at least, between both.
pub(super) const AFTER: f32 = 0.5;

/// Between two marks, in degrees: the width of a label at this distance.
const APART: f32 = 13.5;

/// Further away, they would hide each other.
const AROUND: usize = 6;

impl Drawing<'_> {
    /// `player`: on their way to the last position known. `span`: see [`Nearby::span`].
    /// `taken`: see [`Drawing::taken`].
    pub(in crate::overlay) fn nearby(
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
            .then(|| self.radar(nearby, span, player, &ways));
        let circle = shape
            .has_circle()
            .then(|| self.circle(nearby, player, &ways, taken));
        div().absolute().inset_0().children(circle).children(radar)
    }

    pub(super) fn radar(
        &self,
        nearby: &Nearby,
        span: f32,
        player: Player,
        ways: &[(&Found, Way)],
    ) -> Node {
        let ui = self.ui;
        let [left, top] = self.radar_position(RADAR);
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
            .children(nearby.land.map(|map| {
                let zoom = REACH / span / map.detail();
                behind(map, nearby.plan.clone(), map.place(player.at), zoom, ui)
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
            .left(ui.whole(left))
            .top(ui.whole(top))
            .w(ui.px(RADAR[0]))
            .h(ui.px(RADAR[1]))
            .p(ui.px(PADDING))
            .gap(ui.px(LINE_GAP))
            .child(disc)
            .children(ways.first().map(|(found, way)| self.nearest(found, *way)))
    }

    pub(super) fn nearest(&self, found: &Found, way: Way) -> Node {
        let (map, ui) = (self.text.map, self.ui);
        let detail = if way.up.abs() < LEVEL {
            found.state.to_owned()
        } else {
            let word = if way.up > 0. { map.higher } else { map.lower };
            format!("{} {word}", metres(way.up.abs()))
        };
        let detail = match &found.floor {
            Some(floor) => format!("{} · {detail}", floor.words(self.text)),
            None => detail,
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
    pub(super) fn circle(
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
pub(super) fn prominence(away: f32, nearest: f32, range: f32, least: f32) -> [f32; 2] {
    let far = ((away - nearest) / (range - nearest).max(DEPTH)).clamp(least, 1.);
    [0, 1].map(|i| NEAR[i] + (FAR[i] - NEAR[i]) * far)
}

/// Moves these directions away from each other, as little as possible, when they are closer than
/// `APART`. In degrees.
pub(super) fn spread(toward: &[f32]) -> Vec<f32> {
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
pub(super) fn gap(a: [f32; 4], b: [f32; 4]) -> f32 {
    let along = |axis: usize| {
        let ends = [a, b].map(|area| area[axis] + area[axis + 2]);
        (a[axis] - ends[1]).max(b[axis] - ends[0])
    };
    along(0).max(along(1))
}

/// What the ring of the radar stands for, in metres: a round number, at most halfway.
pub(super) fn ring(span: f32) -> f32 {
    let mut rings = RINGS.into_iter();
    rings.find(|ring| *ring <= span / 2.).unwrap_or(span / 2.)
}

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
        .children(found.floor.as_ref().and_then(|floor| floor_tag(floor, ui)))
}

/// Under a badge: the floor that it is on. Its sign is enough for the surface.
pub(in crate::overlay) fn floor_tag(floor: &Elsewhere, ui: Ui) -> Option<Node> {
    let Elsewhere::Floor(label) = floor else {
        return None;
    };
    let tag = div()
        .px(ui.px(3.))
        .rounded(ui.px(4.))
        .bg(theme::yellow())
        .text_color(rgb(0x111315))
        .text_size(ui.px(9.5))
        .line_height(ui.px(12.))
        .font_weight(FontWeight::BOLD)
        .child(label.clone());
    let place = h_flex()
        .absolute()
        .left(ui.px(-6.))
        .right(ui.px(-6.))
        .bottom(ui.px(-7.))
        .justify_center();
    Some(place.child(tag))
}

fn task_image(task: Task) -> String {
    let (folder, name) = task.image();
    format!("{folder}/{name}")
}

fn drawn(found: &Found, size: f32, ui: Ui) -> Node {
    let size = ui.px(size);
    let child = match &found.what {
        What::Chest(kind) => {
            let (folder, name) = kind.image();
            Child::Whole { folder, name, size }
        }
        What::Task(task) if has_image(&task_image(*task)) => {
            let (folder, name) = task.image();
            Child::Whole {
                folder,
                name: name.to_owned(),
                size,
            }
        }
        What::Task(task) => Child::Icon {
            icon: match task {
                Task::Challenge => IconName::Trophy,
                Task::Seelie => IconName::Sparkles,
            },
            color: theme::yellow(),
            size: size * 0.8,
        },
        What::Material(Some((folder, name))) => Child::Whole {
            folder,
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
pub(in crate::overlay) fn arrow(facing: f32, middle: f32, ui: Ui) -> Node {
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
pub(in crate::overlay) fn polygon(
    corners: &[[f32; 2]],
    turn: f32,
    size: f32,
    color: Hsla,
    ui: Ui,
) -> Node {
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
