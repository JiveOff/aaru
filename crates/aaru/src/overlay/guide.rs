//! Along a farming route: where to teleport, then what to gather around the player.

#[cfg(test)]
mod tests;

use aaru_core::map::guide::{Guide, Now};
use aaru_core::map::routes::Kind;
use aaru_core::map::{Map, Place, floors};
use aaru_core::online::images::LABELS;
use gpui_kit::assets::IconName;

use super::land::{Land, Plan};
use super::nearby::{
    DISC, Elsewhere, LEVEL, LINE, LINE_GAP, PADDING, RADAR, REACH, arrow, elsewhere, floor_tag,
    metres, polygon,
};
use super::*;

const HEAD: f32 = 34.;

const BAR: f32 = 4.;

/// Around the player, in metres, at least and at most while the next stop is not close.
const RANGE: [f32; 2] = [100., 400.];

/// Around the teleport point.
const AROUND: f32 = 320.;

/// How far from its place on the map the next thing can be, in metres.
const SAME: f32 = 15.;

/// Closer than this on the disc, stops are drawn as one.
const TOGETHER: f32 = 20.;

const DOTS: f32 = 8.;

/// The end of the route stays this long, in milliseconds.
const OVER_MS: i64 = 20_000;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Lead {
    map: &'static Map,
    pub player: Option<Player>,
    name: String,
    image: Option<Picture>,
    /// The one under way, from 1, and how many.
    step: (usize, usize),
    progress: (usize, usize),
    /// How many were just left out, already gathered.
    skipped: Option<usize>,
    goal: Goal,
    /// The map is wanted behind the disc.
    land: bool,
    /// The plan of the floor that the player is on, over it.
    plan: Option<Arc<Plan>>,
}

/// One of the game's images: its folder and its name.
pub(super) type Picture = (&'static str, String);

/// Where a stop is, and what is there.
type Stop = ([f32; 2], Option<Picture>);

#[derive(Clone, Debug, PartialEq)]
enum Goal {
    /// `kind`: of the teleport point. `None`: no teleport, this is the first stop.
    Go {
        at: [f32; 2],
        kind: Option<Kind>,
        after: usize,
    },
    Walk {
        next: Vec<Stop>,
        done: Vec<Stop>,
        /// Of any step: gathered before, they stay there in gray.
        empty: Vec<Stop>,
        /// What the next one is, on a route with things of several kinds.
        name: Option<String>,
        /// Of the next one, once the game has shown it.
        height: Option<f32>,
        floor: String,
        /// When the player is not on that floor.
        elsewhere: Option<Elsewhere>,
    },
    Over,
}

impl Lead {
    /// `None` without a route, or while something else matters more.
    pub fn new(model: &Model, settings: &Settings, now: i64) -> Option<Self> {
        let chosen = settings.overlay_chests;
        let guide = model.guide.as_ref().filter(|_| chosen.on)?;
        let fighting = fighting(model) && !chosen.in_fights;
        // A domain has no map.
        let inside = model.world.player.is_some() && model.world.world().is_none();
        let over = guide.over.is_some_and(|over| now - over > OVER_MS);
        if fighting || inside || over {
            return None;
        }
        let player = model.world.player.filter(|p| p.scene == guide.map.scene);
        let known = settings
            .images
            .then(|| floors::of(guide.map, settings.language));
        let known = known.flatten();
        let goal = match guide.now() {
            Now::Finished => Goal::Over,
            Now::Teleport(gate) => Goal::Go {
                at: gate.map_or_else(|| guide.next()[0].at, |gate| gate.at),
                kind: gate.map(|gate| gate.kind),
                after: guide.left_in_step(),
            },
            Now::Walk(_) => Goal::walk(guide, model, known.as_deref()),
        };
        let land = settings.overlay_map && settings.images;
        let floor = known.as_ref().zip(player).filter(|_| land);
        let floor = floor.and_then(|(known, player)| {
            let floor = known.around(model.world.floor, guide.map.place(player.at));
            floor.map(Plan::of)
        });
        Some(Self {
            plan: floor,
            map: guide.map,
            player,
            name: guide.name.clone(),
            image: guide.image.as_deref().and_then(picture_of),
            step: (guide.step + 1, guide.steps.len()),
            progress: guide.progress(),
            skipped: guide.skipped(now),
            goal,
            land,
        })
    }

    /// Under the name: the step, or why the next stop has just changed.
    fn stage(&self, text: &Text) -> String {
        let (step, steps) = self.step;
        match self.skipped {
            Some(count) => text.already_gathered(count),
            None => text.step_of(step, steps),
        }
    }

    pub fn size(&self) -> [f32; 2] {
        let body = match self.goal {
            Goal::Over => 0.,
            _ => DISC + LINE_GAP + LINE + LINE_GAP,
        };
        let height = HEAD + LINE_GAP + body + BAR + 2. * (PADDING + 1.);
        [RADAR[0], height]
    }
}

impl Goal {
    fn walk(guide: &Guide, model: &Model, known: Option<&floors::Floors>) -> Self {
        let map = guide.map;
        let stops = guide.next();
        let floor = guide.atlas.floor(stops[0].floor).to_owned();
        let shown = |stop: &Place| (stop.at, guide.image_at(stop.id).and_then(picture_of));
        let mut next: Vec<_> = stops.iter().map(shown).collect();
        let real = seen(guide, model, &stops[0]);
        if let Some(at) = real {
            next[0].0 = map.place(at);
        }
        let there = stops[0].floor;
        let there = (there != 0).then_some(there);
        let elsewhere = known
            .filter(|_| model.world.player.is_some())
            .and_then(|known| elsewhere(known, model.world.floor, there));
        let done = guide.steps[guide.step].stops.iter();
        let done = done.filter(|stop| guide.is_done(stop.id));
        let empty = guide.steps.iter().flat_map(|step| &step.stops);
        let empty = empty.filter(|stop| guide.is_empty(stop.id));
        Self::Walk {
            done: done.map(shown).collect(),
            empty: empty.map(shown).collect(),
            name: guide
                .name_at(stops[0].id)
                .map(|name| match guide.left(stops[0].id) {
                    0 | 1 => name.to_owned(),
                    count => format!("{name} × {count}"),
                }),
            next,
            height: real.map(|at| at[1]),
            floor,
            elsewhere,
        }
    }
}

/// From its whole name, such as "materials/100031".
pub(super) fn picture_of(image: &str) -> Option<Picture> {
    let (folder, name) = image.split_once('/')?;
    let known = [LABELS, "materials", "monsters"];
    let folder = known.into_iter().find(|known| *known == folder)?;
    Some((folder, name.to_owned()))
}

/// Where the game says that something of the route is: it knows better than the map.
pub(super) fn seen(guide: &Guide, model: &Model, stop: &Place) -> Option<[f32; 3]> {
    let map = guide.map;
    let item = guide.item_at(stop.id)?;
    let same = model.world.gathers();
    let same = same.filter(|gather| gather.item == item);
    let same = same.map(|gather| (map.distance(map.place(gather.at), stop.at), gather.at));
    let near = same.min_by(|a, b| a.0.total_cmp(&b.0));
    near.filter(|(away, _)| *away <= SAME).map(|(_, at)| at)
}

/// On the disc, from its middle.
type Spot = [f32; 2];

fn away(from: Spot, to: Spot) -> f32 {
    (to[0] - from[0]).hypot(to[1] - from[1])
}

/// Stops with those too close to be told apart: the first of each shows what it is.
fn piles<T>(spots: impl Iterator<Item = (Spot, T)>) -> Vec<(Spot, T, usize)> {
    let mut piles: Vec<(Spot, T, usize)> = Vec::new();
    for (spot, what) in spots {
        match piles.iter_mut().find(|pile| away(pile.0, spot) < TOGETHER) {
            Some(pile) => pile.2 += 1,
            None => piles.push((spot, what, 1)),
        }
    }
    piles
}

impl Drawing<'_> {
    /// `player`: on their way to the last position known.
    pub(super) fn lead(&self, lead: &Lead, player: Option<Player>, shown: f32) -> Node {
        let (ui, text) = (self.ui, self.text);
        let [left, top] = self.radar_position(lead.size());
        let (done, all) = lead.progress;
        let head = h_flex()
            .h(ui.px(HEAD))
            .flex_shrink_0()
            .gap(ui.px(9.))
            .children(lead.image.as_ref().map(|picture| self.label(picture, 30.)))
            .child(lines(lead.name.clone(), lead.stage(text), ui))
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{done} / {all}")),
            );
        let share = done as f32 / all.max(1) as f32;
        let bar = div()
            .flex_shrink_0()
            .h(ui.px(BAR))
            .rounded_full()
            .bg(rgba(0xffffff1c))
            .child(
                div()
                    .h(ui.px(BAR))
                    .w(ui.px(DISC * share))
                    .rounded_full()
                    .bg(theme::yellow()),
            );
        let head = match lead.goal {
            Goal::Over => h_flex()
                .h(ui.px(HEAD))
                .flex_shrink_0()
                .gap(ui.px(9.))
                .children(lead.image.as_ref().map(|picture| self.label(picture, 30.)))
                .child(lines(text.routes.over.into(), text.gathered(done, all), ui)),
            _ => head,
        };
        panel(ui, 0.8)
            .flex_col()
            .items_stretch()
            .absolute()
            .left(ui.whole(left))
            .top(ui.whole(top))
            .w(ui.px(lead.size()[0]))
            .h(ui.px(lead.size()[1]))
            .p(ui.px(PADDING))
            .gap(ui.px(LINE_GAP))
            .opacity(shown)
            .child(head)
            .children(self.next(lead, player))
            .child(bar)
    }

    fn next(&self, lead: &Lead, player: Option<Player>) -> Vec<Node> {
        let (ui, text) = (self.ui, self.text);
        match &lead.goal {
            Goal::Over => Vec::new(),
            Goal::Go { at, kind, after } => {
                let title = match kind {
                    Some(_) => text.routes.teleport,
                    None => text.routes.walk,
                };
                let gate = kind.map(|kind| format!("{} · ", text.routes.gate(kind)));
                let detail = gate.unwrap_or_default() + &text.to_gather(*after);
                vec![
                    self.place(lead, *at, *kind),
                    line(ui).child(lines(title.into(), detail, ui)),
                ]
            }
            Goal::Walk {
                next,
                done,
                empty,
                name,
                height,
                floor,
                elsewhere,
            } => {
                let player = player.or(lead.player);
                let up = height.zip(player).map(|(height, p)| height - p.at[1]);
                let map = text.map;
                let detail = match up.filter(|up| up.abs() >= LEVEL) {
                    Some(up) if up > 0. => format!("{} {}", metres(up), map.higher),
                    Some(up) => format!("{} {}", metres(-up), map.lower),
                    None if !floor.is_empty() => floor.clone(),
                    None if next.len() == 1 => text.routes.last.into(),
                    None => text.more_here(next.len() - 1),
                };
                let detail = match elsewhere {
                    Some(there) => format!("{} · {detail}", there.words(text)),
                    None => detail,
                };
                let from = player.map(|player| lead.map.place(player.at));
                let title = name.clone().unwrap_or_else(|| text.routes.next.into());
                let far = from.map(|from| lead.map.distance(from, next[0].0));
                let line = line(ui)
                    .child(lines(title, detail, ui))
                    .children(far.map(|far| {
                        div()
                            .flex_shrink_0()
                            .text_size(ui.px(18.))
                            .font_weight(FontWeight::BOLD)
                            .child(metres(far))
                    }));
                let gone = [&done[..], &empty[..]];
                vec![
                    self.walk(lead, player, next, gone, elsewhere.as_ref()),
                    line,
                ]
            }
        }
    }

    fn label(&self, (folder, name): &Picture, size: f32) -> Node {
        let size = self.ui.px(size);
        div().flex_shrink_0().size(size).child(Child::Whole {
            folder,
            name: name.clone(),
            size,
        })
    }

    /// The map around the teleport point.
    fn place(&self, lead: &Lead, at: [f32; 2], kind: Option<Kind>) -> Node {
        let ui = self.ui;
        let middle = DISC / 2.;
        let land = Land {
            map: lead.map,
            centre: at,
            zoom: f32::from(ui.px(middle / AROUND / lead.map.detail())),
            side: ui.px(DISC),
            radius: ui.px(8.),
            plan: None,
        };
        let ring = |radius: f32| {
            div()
                .absolute()
                .left(ui.px(middle - radius))
                .top(ui.px(middle - radius))
                .size(ui.px(2. * radius))
                .rounded_full()
        };
        let sign = match kind.and_then(|kind| picture_of(kind.image())) {
            Some(icon) => ring(18.).child(self.label(&icon, 36.)),
            None => ring(5.).bg(theme::yellow()),
        };
        div()
            .relative()
            .flex_shrink_0()
            .size(ui.px(DISC))
            .rounded(ui.px(8.))
            .bg(rgba(0xffffff0c))
            .child(div().opacity(0.75).child(land))
            .child(ring(28.).bg(rgba(0x0000006b)))
            .child(ring(26.).border(ui.px(2.5)).border_color(theme::yellow()))
            .child(sign)
    }

    fn walk(
        &self,
        lead: &Lead,
        player: Option<Player>,
        next: &[Stop],
        [done, empty]: [&[Stop]; 2],
        elsewhere: Option<&Elsewhere>,
    ) -> Node {
        let ui = self.ui;
        let middle = DISC / 2.;
        let from = player.map_or(next[0].0, |player| lead.map.place(player.at));
        let far = lead.map.distance(from, next[0].0);
        let zoom = REACH / span(far) / lead.map.detail();
        let spot = |(at, what): &Stop| {
            let spot = [0, 1].map(|axis| (at[axis] - from[axis]) * zoom);
            (spot, what.clone())
        };
        let inside = |spot: Spot| away([0.; 2], spot) <= REACH;
        let disc = div()
            .relative()
            .flex_shrink_0()
            .size(ui.px(DISC))
            .rounded_full()
            .border_1()
            .border_color(rgba(0xffffff1c))
            .children(
                lead.land
                    .then(|| behind(lead.map, lead.plan.clone(), from, zoom, ui)),
            );
        let gathered = piles(done.iter().map(spot)).into_iter();
        let gathered = gathered.filter(|(at, ..)| inside(*at));
        let gathered = gathered.map(|(at, what, _)| {
            self.stop(what.as_ref(), at, 24., theme::green())
                .opacity(0.5)
        });
        let empty = piles(empty.iter().map(spot)).into_iter();
        let empty = empty.filter(|(at, ..)| inside(*at));
        let empty = empty.map(|(at, what, _)| self.empty(what.as_ref(), at));
        // The next one stays on the edge when it is too far.
        let mut spots: Vec<_> = next.iter().map(spot).collect();
        let out = away([0.; 2], spots[0].0);
        if out > REACH {
            spots[0].0 = spots[0].0.map(|v| v * REACH / out);
        }
        let stops = piles(spots.into_iter());
        let dots = stops.windows(2).flat_map(|ends| dots(ends[0].0, ends[1].0));
        let dots = dots.filter(|at| inside(*at)).map(|[x, y]| {
            div()
                .absolute()
                .left(ui.px(middle + x - 1.5))
                .top(ui.px(middle + y - 1.5))
                .size(ui.px(3.))
                .rounded_full()
                .bg(theme::yellow())
        });
        let first = stops[0].0;
        let [x, y] = first;
        let length = away([0.; 2], first).max(1.);
        let [aside_x, aside_y] = [-y / length * 1.6, x / length * 1.6];
        let line = [
            [aside_x, aside_y],
            [x + aside_x, y + aside_y],
            [x - aside_x, y - aside_y],
            [-aside_x, -aside_y],
        ];
        let shown = stops.iter().enumerate().rev();
        let shown = shown.filter(|(i, (at, ..))| *i == 0 || inside(*at));
        let shown = shown.map(|(i, (at, what, count))| {
            let (size, color) = match i {
                0 => (34., theme::yellow()),
                _ => (26., rgb(0xe8eaee).into()),
            };
            let count = (*count > 1).then(|| tag(*count, ui));
            let floor = elsewhere.filter(|_| i == 0);
            self.stop(what.as_ref(), *at, size, color)
                .children(count)
                .children(floor.and_then(|floor| floor_tag(floor, ui)))
        });
        let glow = div()
            .absolute()
            .left(ui.px(middle + x - 22.))
            .top(ui.px(middle + y - 22.))
            .size(ui.px(44.))
            .rounded_full()
            .bg(rgba(0xf2c94c38));
        let north = h_flex()
            .absolute()
            .left_0()
            .right_0()
            .top(ui.px(3.))
            .justify_center()
            .text_size(ui.px(11.))
            .line_height(ui.px(14.))
            .font_weight(FontWeight::BOLD)
            .text_color(theme::secondary())
            .child(self.text.map.north);
        disc.child(north)
            .children(empty)
            .children(gathered)
            .children(dots)
            .child(
                polygon(&line, 0., DISC, theme::yellow(), ui)
                    .left_0()
                    .top_0(),
            )
            .child(glow)
            .children(shown)
            .children(player.map(|player| arrow(player.facing, middle, ui)))
    }

    /// Gathered before the route: gray, with a check.
    fn empty(&self, what: Option<&Picture>, at: Spot) -> Node {
        let ui = self.ui;
        let gray = rgb(0x9a9ea8).into();
        let check = h_flex()
            .absolute()
            .right(ui.px(-4.))
            .bottom(ui.px(-4.))
            .size(ui.px(13.))
            .justify_center()
            .rounded_full()
            .bg(gray)
            .child(Child::Icon {
                icon: IconName::Check,
                color: rgb(0x111315).into(),
                size: ui.px(9.),
            });
        // Over the picture, whose colors must fade.
        let veil = div()
            .absolute()
            .left_0()
            .top_0()
            .size(ui.px(21.))
            .rounded_full()
            .bg(rgba(0x3a3d44b0));
        self.stop(what, at, 24., gray)
            .child(veil)
            .child(check)
            .opacity(0.85)
    }

    fn stop(&self, what: Option<&Picture>, [x, y]: Spot, size: f32, color: Hsla) -> Node {
        let ui = self.ui;
        let corner = |at: f32| ui.px(DISC / 2. + at - size / 2.);
        h_flex()
            .absolute()
            .left(corner(x))
            .top(corner(y))
            .size(ui.px(size))
            .justify_center()
            .rounded_full()
            .border(ui.px(1.5))
            .border_color(color)
            .bg(rgb(0x161718))
            .children(what.map(|picture| self.label(picture, size * 0.7)))
    }
}

/// At the corner of a stop: how many are there.
fn tag(count: usize, ui: Ui) -> Node {
    h_flex()
        .absolute()
        .right(ui.px(-7.))
        .top(ui.px(-6.))
        .h(ui.px(15.))
        .min_w(ui.px(15.))
        .px(ui.px(3.))
        .justify_center()
        .rounded_full()
        .bg(rgb(0x111315))
        .text_size(ui.px(10.))
        .line_height(ui.px(13.))
        .font_weight(FontWeight::BOLD)
        .child(count.to_string())
}

/// Between two stops, away from both.
fn dots(from: Spot, to: Spot) -> impl Iterator<Item = Spot> {
    let length = away(from, to);
    let count = ((length - 2. * 14.) / DOTS).max(0.) as usize;
    (0..count).map(move |i| {
        let share = (14. + DOTS * (i as f32 + 0.5)) / length;
        [0, 1].map(|axis| from[axis] + (to[axis] - from[axis]) * share)
    })
}

/// How far the disc shows, in metres, with the next stop at `far`. It only depends on this
/// distance: no limit to go back and forth across. The zoom is the one of the chests' radar.
fn span(far: f32) -> f32 {
    const ZOOM: [f32; 2] = [10., 40.];
    const CLOSEST: f32 = 18.;
    let range = (far * 1.25).clamp(RANGE[0], RANGE[1]);
    let close = 1. - ((far - ZOOM[0]) / (ZOOM[1] - ZOOM[0])).clamp(0., 1.);
    range * (CLOSEST / range).powf(close)
}

/// The map under what is drawn on the disc, darkened: that must stand out.
pub(super) fn behind(
    map: &'static Map,
    plan: Option<Arc<Plan>>,
    centre: [f32; 2],
    zoom: f32,
    ui: Ui,
) -> Node {
    let land = Land {
        map,
        centre,
        zoom: f32::from(ui.px(zoom)),
        side: ui.px(DISC),
        radius: ui.px(DISC / 2.),
        plan,
    };
    div().absolute().left_0().top_0().opacity(0.5).child(land)
}

fn line(ui: Ui) -> Node {
    h_flex().h(ui.px(LINE)).flex_shrink_0().gap(ui.px(9.))
}

fn lines(title: String, detail: String, ui: Ui) -> Node {
    v_flex()
        .flex_1()
        .min_w(px(0.))
        .overflow_hidden()
        .whitespace_nowrap()
        .child(
            div()
                .line_height(ui.px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .text_size(ui.px(12.))
                .line_height(ui.px(16.))
                .text_color(faint())
                .child(detail),
        )
}
