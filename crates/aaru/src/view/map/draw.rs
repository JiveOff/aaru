//! What the Map page paints: background, trail, chests, challenges, player.

use aaru_core::map::routes::Kind as GateKind;

use super::floors::Plan;
use super::names::{Label, Shown};
use super::*;

pub(super) type Picture = Arc<RenderImage>;

const BADGE: f32 = 14.;
const DOT: f32 = 3.;
/// How far outside the window a mark can still show, in pixels of the screen.
pub(super) const OUTSIDE: f32 = 2. * BADGE;
pub(super) fn icon(task: Task) -> IconName {
    match task {
        Task::Challenge => IconName::Trophy,
        Task::Seelie => IconName::Sparkles,
    }
}

pub(super) enum What {
    Chest(ChestKind),
    Task(Task),
    /// The same for a puzzle.
    Puzzle(u64, usize),
    /// Left to take, close to each other: how many, and their kind when they share it.
    Pile(Option<Layer>, usize),
    /// Its kind on the official map, and how many are there.
    Place(u64, usize),
    /// Where one can teleport to, and whether it is locked.
    Gate(GateKind, bool),
}

/// What the player turned on: it must show, unlike what they may have taken.
fn is_faint(mark: &Mark) -> bool {
    mark.beaten
        || mark.state == Some(State::LikelyOpened)
        || (mark.state.is_none() && !matches!(mark.what, What::Place(..) | What::Gate(..)))
}

pub(super) const PUZZLE: IconName = IconName::Puzzle;

pub(super) struct Mark {
    pub at: [f32; 2],
    pub what: What,
    /// `None`: only the official map knows it.
    pub state: Option<State>,
    pub which: Chosen,
    pub chosen: bool,
    /// From 0 to 1, while it comes or leaves.
    pub size: f32,
    /// Under the ground, and whether its floor is the one shown.
    pub layers: Option<bool>,
    /// Enemies that are not there now.
    pub beaten: bool,
}

impl Mark {
    /// The game itself has shown it, and it is left to take.
    pub(super) fn is_to_take(&self) -> bool {
        let shown = matches!(self.what, What::Chest(_) | What::Task(_) | What::Pile(..));
        shown && matches!(self.state, Some(State::Ready | State::Locked))
    }
}

pub(super) struct Sign {
    pub at: [f32; 2],
    pub facing: f32,
}

pub(super) struct Scene {
    pub camera: Camera,
    pub scale: f32,
    pub tiles: Vec<(Tile, Picture)>,
    /// Of the floors under the ground: over the background, `shade` darker.
    pub plans: Vec<Plan>,
    pub shade: f32,
    pub icons: HashMap<ChestKind, Picture>,
    pub labels: HashMap<u64, Picture>,
    /// Of the puzzles, the challenges and the Seelies, by kind on the official map.
    pub puzzles: HashMap<u64, Picture>,
    pub gates: Gates,
    pub trail: Drawn,
    pub route: Option<Route>,
    pub marks: Vec<Mark>,
    /// The mark that was clicked grows, from 0 to 1.
    pub chosen: f32,
    pub player: Option<Sign>,
    pub names: Option<Rc<[Label]>>,
    /// How much of each of them.
    pub shown: Vec<Shown>,
}

/// The icons of the teleport points, and in gray for those that are locked.
pub(super) type Gates = HashMap<GateKind, [Picture; 2]>;

pub(super) struct Route {
    pub walks: Vec<Walk>,
    pub current: Option<usize>,
    pub official: bool,
}

pub(super) struct Walk {
    pub start: Option<([f32; 2], GateKind)>,
    /// The same as for a mark.
    pub start_layers: Option<bool>,
    /// Closer, but the player has not unlocked it.
    pub locked: Option<([f32; 2], GateKind)>,
    /// With how many things are there, and their picture.
    pub stops: Vec<([f32; 2], Stop, usize, Option<Picture>)>,
    pub over: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Stop {
    Empty,
    Done,
    Left,
}

/// Between two dots of the line from a step to the next, in pixels.
const DOTS: f32 = 9.;

/// What the map's own images show around the land, to go on beyond its edges.
fn sea() -> Hsla {
    rgb(0x10171f).into()
}

pub(super) fn player() -> Hsla {
    rgb(0x4cc2ff).into()
}

pub(super) fn color(state: Option<State>) -> Hsla {
    match state {
        Some(State::Opened | State::LikelyOpened) => theme::green(),
        Some(_) => theme::yellow(),
        None => rgb(0xc9ccd3).into(),
    }
}

pub(super) fn reach(zoom: f32) -> f32 {
    if zoom >= PICTURES_FROM {
        BADGE + 2.
    } else {
        8.
    }
}

fn around(middle: Point<Pixels>, radius: f32) -> Bounds<Pixels> {
    let radius = px(radius);
    Bounds::from_corners(
        middle - point(radius, radius),
        middle + point(radius, radius),
    )
}

fn disc(middle: Point<Pixels>, radius: f32, color: Hsla) -> PaintQuad {
    fill(around(middle, radius), color).corner_radii(px(radius))
}

fn inside(bounds: Bounds<Pixels>, window: &mut Window, paint: impl FnOnce(&mut Window)) {
    window.with_content_mask(Some(ContentMask { bounds }), paint);
}

impl Scene {
    pub(super) fn paint_ground(&self, bounds: Bounds<Pixels>, window: &mut Window, _: &mut App) {
        inside(bounds, window, |window| {
            window.paint_quad(fill(bounds, sea()));
            for (tile, picture) in &self.tiles {
                self.paint_tile(*tile, picture, bounds, window);
            }
            // The chests must stand out.
            window.paint_quad(fill(bounds, black().opacity(0.18 + self.shade)));
        });
    }

    pub(super) fn paint_plan(&self, plan: usize, bounds: Bounds<Pixels>, window: &mut Window) {
        let plan = &self.plans[plan];
        let [first, last] = plan
            .corners
            .map(|corner| self.camera.place(corner, bounds, self.scale));
        let place = Bounds::from_corners(first, last);
        inside(bounds, window, |window| {
            let picture = plan.picture.clone();
            let _ = window.paint_image(place, place, Corners::default(), picture, 0, false);
        });
    }

    pub(super) fn paint_trail(&self, bounds: Bounds<Pixels>, window: &mut Window, _: &mut App) {
        inside(bounds, window, |window| {
            self.trail.paint(&self.camera, self.scale, bounds, window);
        });
    }

    pub(super) fn paint_marks(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.paint_some(false, bounds, window, cx);
    }

    /// The teleport points under a name, as white as its letters.
    pub(super) fn paint_named(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.paint_some(true, bounds, window, cx);
    }

    fn paint_some(&self, named: bool, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let badges = self.camera.zoom >= PICTURES_FROM;
        let names: Vec<_> = self.names_in(bounds).map(|(.., place)| place).collect();
        let radius = gate_radius(self.camera.zoom) * 0.7;
        inside(bounds, window, |window| {
            for mark in &self.marks {
                let middle = self.camera.place(mark.at, bounds, self.scale);
                let under = matches!(mark.what, What::Gate(..))
                    && !mark.chosen
                    && names.iter().any(|n| n.intersects(&around(middle, radius)));
                if under != named {
                    continue;
                }
                if let What::Gate(kind, locked) = mark.what {
                    let radius = gate_radius(self.camera.zoom) * mark.size;
                    if mark.chosen {
                        let glow = color(None).opacity(0.35);
                        window.paint_quad(disc(middle, radius + 5. * self.chosen, glow));
                    }
                    paint_gate(&self.gates, middle, (kind, locked), radius, window);
                    paint_layers(mark.layers, middle, radius * 0.85, 1., window);
                } else if let What::Pile(None, count) = mark.what {
                    paint_mixed(count, middle, mark.size, window, cx);
                } else if badges
                    || mark.chosen
                    || mark.is_to_take()
                    || matches!(mark.what, What::Place(..) | What::Puzzle(..))
                {
                    self.paint_badge(mark, middle, window, cx);
                } else {
                    paint_dot(
                        mark,
                        middle,
                        self.camera.zoom,
                        !self.labels.is_empty(),
                        window,
                    );
                }
            }
        });
    }

    pub(super) fn paint_route(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        if let Some(route) = &self.route {
            inside(bounds, window, |window| {
                route.paint(&self.gates, &self.camera, self.scale, bounds, window, cx);
            });
        }
    }

    pub(super) fn paint_player(&self, bounds: Bounds<Pixels>, window: &mut Window, _: &mut App) {
        if let Some(player) = &self.player {
            let at = self.camera.place(player.at, bounds, self.scale);
            inside(bounds, window, |window| paint_player(player, at, window));
        }
    }

    fn paint_tile(
        &self,
        tile: Tile,
        picture: &Picture,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) {
        let side = maps::TILE * 2f32.powi(tile.level as i32);
        let corner = |x: u32, y: u32| {
            let at = [x as f32 * side, y as f32 * side];
            self.camera.place(at, bounds, self.scale)
        };
        let place = Bounds::from_corners(corner(tile.x, tile.y), corner(tile.x + 1, tile.y + 1));
        // Their border is outside.
        let whole = place.dilate(place.size.width / maps::TILE);
        let picture = picture.clone();
        let _ = window.paint_image(place, whole, Corners::default(), picture, 0, false);
    }

    fn paint_badge(&self, mark: &Mark, middle: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let color = color(mark.state);
        let left = matches!(mark.state, Some(State::Locked | State::Ready));
        let lit = match mark.chosen {
            true => self.chosen,
            false => 0.,
        };
        let lit = if left { 1. } else { lit };
        let radius = (BADGE - 3. + 3. * lit) * mark.size;
        if lit > 0. {
            let around = radius + 5. * lit * mark.size;
            window.paint_quad(disc(middle, around, color.opacity(0.28)));
        }
        window.paint_quad(
            disc(middle, radius, theme::background().opacity(0.88))
                .border_widths(px(if left { 2. } else { 1.5 }))
                .border_color(color.opacity(if is_faint(mark) { 0.55 } else { 1. })),
        );
        // The colours of the puzzles tell them apart.
        let grey = is_faint(mark) && !matches!(mark.what, What::Puzzle(..));
        let picture = match &mark.what {
            What::Chest(kind) => self.icons.get(kind),
            What::Place(label, _) => self.labels.get(label),
            What::Task(task) => self.puzzles.get(&task.label()),
            What::Puzzle(kind, _) | What::Pile(Some(Layer::Puzzle(kind)), _) => {
                self.puzzles.get(kind)
            }
            What::Pile(Some(Layer::Chests(kind)), _) => self.icons.get(kind),
            What::Pile(..) | What::Gate(..) => None,
        };
        match (&mark.what, picture) {
            (_, Some(icon)) => {
                let place = around(middle, radius * 0.68);
                let corners = Corners::default();
                let _ = window.paint_image(place, place, corners, icon.clone(), 0, grey);
            }
            (What::Task(_) | What::Puzzle(..) | What::Pile(Some(Layer::Puzzle(_)), _), None) => {
                let icon = match &mark.what {
                    What::Task(task) => icon(*task),
                    _ => PUZZLE,
                };
                let place = around(middle, radius * 0.55);
                let turn = TransformationMatrix::unit();
                let _ = window.paint_svg(place, icon.path(), None, turn, color, cx);
            }
            _ => {}
        }
        // The rest comes once there is room for it.
        if mark.size < 0.8 {
            return;
        }
        if let What::Place(_, count @ 2..) | What::Puzzle(_, count @ 2..) = mark.what {
            paint_count(count, middle + point(px(0.), px(radius)), window, cx);
        }
        if let What::Pile(_, count) = mark.what {
            let under = middle + point(px(0.), px(radius));
            paint_label(count.to_string(), under, on_yellow(), window, cx);
        }
        let corner = middle + point(px(radius * 0.7), px(radius * 0.7));
        match mark.state {
            _ if mark.beaten => paint_check(corner, theme::secondary(), window),
            Some(State::Opened) => paint_check(corner, theme::green(), window),
            Some(State::LikelyOpened) => {
                let colors = [theme::background(), theme::green()];
                paint_label("?".to_owned(), corner, colors, window, cx);
            }
            _ => {}
        }
        let alone = matches!(mark.what, What::Chest(_) | What::Task(_))
            || matches!(mark.what, What::Place(_, 1) | What::Puzzle(_, 1));
        let is_free = alone
            && !mark.beaten
            && !matches!(mark.state, Some(State::Opened | State::LikelyOpened));
        let side = if is_free { 1. } else { -1. };
        paint_layers(mark.layers, middle, radius, side, window);
    }
}

/// `behind`: the player looks for something else.
fn paint_dot(mark: &Mark, middle: Point<Pixels>, zoom: f32, behind: bool, window: &mut Window) {
    // Thousands of them: from afar, they must let the land show.
    let near = (zoom / PICTURES_FROM).min(1.).sqrt();
    let radius = match mark.state {
        None if is_faint(mark) => (DOT - 1.) * (0.4 + 0.6 * near),
        None => DOT,
        Some(State::Opened | State::LikelyOpened) => DOT * (0.4 + 0.6 * near),
        Some(_) => DOT + 1.5,
    } * mark.size;
    // What is left to take always stands out, not what is done.
    let likely = mark.state == Some(State::LikelyOpened);
    let done = likely || mark.state == Some(State::Opened);
    let strength = if done { near * near } else { 1. };
    if mark.state.is_some() {
        window.paint_quad(disc(middle, radius + 1., black().opacity(0.7 * strength)));
    }
    let color = color(mark.state);
    let color = match mark.state {
        None if is_faint(mark) => {
            color.opacity((0.25 + 0.6 * near) * if behind { 0.4 } else { 1. })
        }
        _ if done => color.opacity(0.35 + 0.65 * near),
        _ => color,
    };
    // Hollow: not sure.
    window.paint_quad(if likely {
        disc(middle, radius, theme::background().opacity(color.a))
            .border_widths(px(1.))
            .border_color(color)
    } else {
        disc(middle, radius, color)
    });
}

/// Stops closer than this on the screen are drawn as one.
const TOGETHER: f32 = 24.;

type Pile = (Point<Pixels>, usize, usize, Stop, Option<Picture>);

impl Route {
    fn paint(
        &self,
        gates: &Gates,
        camera: &Camera,
        scale: f32,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let place = |at| camera.place(at, bounds, scale);
        let walks = self.walks.iter().enumerate();
        let others = walks.clone().filter(|(i, _)| Some(*i) != self.current);
        let current = walks.filter(|(i, _)| Some(*i) == self.current);
        let near = camera.zoom >= PICTURES_FROM;
        // Under the rest: the way that a locked teleport point would give.
        for (i, walk) in self.walks.iter().enumerate() {
            let first = walk.stops.first().filter(|_| !walk.over);
            if let Some(((gate, _), (stop, ..))) = walk.locked.zip(first) {
                let current = Some(i) == self.current;
                paint_dashes(place(gate), place(*stop), current, window);
            }
        }
        // Then what is not walked: from the end of a step to the teleport point of the next.
        for (i, pair) in self.walks.windows(2).enumerate() {
            let [from, to] = pair else { continue };
            let start = to.start.map(|(at, _)| at);
            let to = start.or_else(|| to.stops.first().map(|stop| stop.0));
            if let Some(((from, ..), to)) = from.stops.last().zip(to) {
                paint_dots(place(*from), place(to), self.color(i + 1), bounds, window);
            }
        }
        for (i, walk) in others.chain(current) {
            let current = Some(i) == self.current;
            let color = self.color(i);
            // Each pile: where, how many are left, how many in all, the best of them, and its
            // picture.
            let mut piles: Vec<Pile> = Vec::new();
            let mut path: Vec<Point<Pixels>> = Vec::new();
            path.extend(walk.start.map(|(at, _)| place(at)));
            for (at, stop, count, picture) in &walk.stops {
                let at = place(*at);
                let same = piles.iter_mut().find(|pile| away(pile.0, at) < TOGETHER);
                let pile = match same {
                    Some(pile) => pile,
                    None => {
                        piles.push((at, 0, 0, *stop, picture.clone()));
                        piles.last_mut().expect("just added")
                    }
                };
                pile.1 += if *stop == Stop::Left { *count } else { 0 };
                if *stop > pile.3 {
                    pile.3 = *stop;
                    pile.4.clone_from(picture);
                }
                pile.2 += count;
                if path.last() != Some(&pile.0) {
                    path.push(pile.0);
                }
            }
            let width = if current { 3. } else { 2. };
            paint_line(&path, width + 2.5, black().opacity(0.45), window);
            paint_line(&path, width, color, window);
            for ends in path.windows(2) {
                if away(ends[0], ends[1]) > 46. {
                    paint_arrow(ends[0], ends[1], width * 2., color, window);
                }
            }
            for (at, left, all, state, picture) in piles {
                if !bounds.dilate(px(BADGE)).contains(&at) {
                    continue;
                }
                let color = match state {
                    Stop::Empty => locked_color(),
                    Stop::Done => theme::green(),
                    Stop::Left => color,
                };
                if near || current {
                    let count = (state == Stop::Left).then_some((left, all));
                    paint_pile(at, count, picture, (color, current), window, cx);
                } else {
                    window.paint_quad(disc(at, 4., black().opacity(0.6)));
                    window.paint_quad(disc(at, 3., color));
                }
            }
        }
        self.paint_starts(gates, &place, window, cx);
    }

    fn color(&self, step: usize) -> Hsla {
        match () {
            () if Some(step) == self.current => theme::yellow(),
            () if self.walks[step].over => theme::green().opacity(0.6),
            () => white().opacity(if self.current.is_some() { 0.6 } else { 0.9 }),
        }
    }

    fn paint_starts(
        &self,
        gates: &Gates,
        place: &impl Fn([f32; 2]) -> Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut locked: Vec<(Point<Pixels>, GateKind, bool)> = Vec::new();
        for (i, walk) in self.walks.iter().enumerate() {
            let Some((at, kind)) = walk.locked else {
                continue;
            };
            let (at, current) = (place(at), self.current == Some(i));
            match locked.iter_mut().find(|other| away(other.0, at) < 14.) {
                Some(other) => other.2 |= current,
                None => locked.push((at, kind, current)),
            }
        }
        for (at, kind, current) in locked {
            paint_gate(gates, at, (kind, true), start_radius(current), window);
        }
        let mut starts: Vec<(Point<Pixels>, GateKind, Vec<usize>)> = Vec::new();
        for (i, walk) in self.walks.iter().enumerate() {
            let Some((at, kind)) = walk.start else {
                continue;
            };
            let at = place(at);
            match starts.iter_mut().find(|start| away(start.0, at) < 14.) {
                Some(start) => start.2.push(i),
                None => starts.push((at, kind, vec![i])),
            }
        }
        for (at, kind, steps) in starts {
            let layers = self.walks[steps[0]].start_layers;
            let current = steps.iter().any(|step| self.current == Some(*step));
            paint_gate(gates, at, (kind, false), start_radius(current), window);
            paint_layers(layers, at, start_radius(current) * 0.85, 1., window);
            let shown = steps.iter().take(3).enumerate();
            for (slot, step) in shown {
                let at = at + point(px(15. + 19. * slot as f32), px(-13.));
                let current = self.current == Some(*step);
                let colors = if current {
                    [theme::yellow(), theme::background()]
                } else {
                    [theme::background(), theme::text()]
                };
                paint_label((step + 1).to_string(), at, colors, window, cx);
            }
        }
    }
}

/// `count`: how many are left, out of how many. `None`: it is over.
fn paint_pile(
    at: Point<Pixels>,
    count: Option<(usize, usize)>,
    picture: Option<Picture>,
    (color, current): (Hsla, bool),
    window: &mut Window,
    cx: &mut App,
) {
    let radius = if current { BADGE } else { BADGE - 3. };
    window.paint_quad(
        disc(at, radius, theme::background().opacity(0.88))
            .border_widths(px(if current { 2. } else { 1.5 }))
            .border_color(color),
    );
    if let Some(picture) = picture {
        let place = around(at, radius * 0.7);
        let corners = Corners::default();
        let _ = window.paint_image(place, place, corners, picture, 0, count.is_none());
    } else {
        window.paint_quad(disc(at, radius * 0.3, color));
    }
    let Some((left, all)) = count else {
        let corner = at + point(px(radius * 0.7), px(radius * 0.7));
        paint_check(corner, color, window);
        return;
    };
    if all > 1 {
        paint_count(
            left,
            at + point(px(radius * 0.8), px(-radius * 0.8)),
            window,
            cx,
        );
    }
}

fn start_radius(current: bool) -> f32 {
    if current { 19. } else { 16. }
}

/// Smaller from afar, where they are many.
pub(super) fn gate_radius(zoom: f32) -> f32 {
    8. + 9. * (zoom / PICTURES_FROM).min(1.)
}

/// The game's own icon. A dot until it is there.
fn paint_gate(
    gates: &Gates,
    at: Point<Pixels>,
    (kind, locked): (GateKind, bool),
    radius: f32,
    window: &mut Window,
) {
    let Some(pictures) = gates.get(&kind) else {
        let color = if locked { locked_color() } else { white() };
        window.paint_quad(disc(at, radius.min(6.), black().opacity(0.6)));
        window.paint_quad(disc(at, radius.min(6.) * 0.75, color));
        return;
    };
    // The statue's leaves less room around it.
    let radius = if kind == GateKind::Statue {
        radius * 0.9
    } else {
        radius
    };
    let picture = pictures[usize::from(locked)].clone();
    let place = around(at, radius);
    let _ = window.paint_image(place, place, Corners::default(), picture, 0, false);
}

fn away(a: Point<Pixels>, b: Point<Pixels>) -> f32 {
    let by = a - b;
    by.x.as_f32().hypot(by.y.as_f32())
}

fn paint_line(path: &[Point<Pixels>], width: f32, color: Hsla, window: &mut Window) {
    let mut line = PathBuilder::stroke(px(width));
    for (i, at) in path.iter().enumerate() {
        if i == 0 {
            line.move_to(*at);
        } else {
            line.line_to(*at);
        }
    }
    if path.len() > 1
        && let Ok(line) = line.build()
    {
        window.paint_path(line, color);
    }
}

/// From a locked teleport point: not a way that the player can take yet.
fn paint_dashes(from: Point<Pixels>, to: Point<Pixels>, current: bool, window: &mut Window) {
    let shown = if current { 1. } else { 0.85 };
    for (width, color) in [(4.5, black().opacity(0.4)), (2., locked_color())] {
        let mut line = PathBuilder::stroke(px(width)).dash_array(&[px(7.), px(5.)]);
        line.move_to(from);
        line.line_to(to);
        if let Ok(line) = line.build() {
            window.paint_path(line, color.opacity(shown));
        }
    }
}

fn paint_dots(
    from: Point<Pixels>,
    to: Point<Pixels>,
    color: Hsla,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let length = away(from, to);
    let Some([first, last]) = in_sight(from, to, bounds.dilate(px(DOTS))) else {
        return;
    };
    // Counted from the start of the line, so that they do not slide when the map moves.
    let steps = |part: f32| part * length / DOTS;
    for dot in steps(first).ceil() as usize..=steps(last) as usize {
        let at = from + (to - from) * (dot as f32 * DOTS / length.max(1.));
        window.paint_quad(disc(at, 2.9, black().opacity(0.45)));
        window.paint_quad(disc(at, 1.8, color));
    }
    if length > 60. {
        paint_arrow(from, to, 4.5, color, window);
    }
}

/// The part of a line that is in these bounds, from 0 to 1: up close, most of it is far away.
fn in_sight(from: Point<Pixels>, to: Point<Pixels>, bounds: Bounds<Pixels>) -> Option<[f32; 2]> {
    let (corner, end, by) = (bounds.origin, bounds.bottom_right(), to - from);
    let mut part = [0_f32, 1.];
    for (from, by, low, high) in [
        (from.x, by.x, corner.x, end.x),
        (from.y, by.y, corner.y, end.y),
    ] {
        let (by, low, high) = (by.as_f32(), (low - from).as_f32(), (high - from).as_f32());
        if by == 0. {
            if low > 0. || high < 0. {
                return None;
            }
            continue;
        }
        let (a, b) = (low / by, high / by);
        part = [part[0].max(a.min(b)), part[1].min(a.max(b))];
    }
    (part[0] <= part[1]).then_some(part)
}

fn locked_color() -> Hsla {
    rgb(0xa9adb8).into()
}

fn paint_arrow(
    from: Point<Pixels>,
    to: Point<Pixels>,
    size: f32,
    color: Hsla,
    window: &mut Window,
) {
    let by = to - from;
    let length = away(from, to).max(1.);
    let (x, y) = (by.x.as_f32() / length, by.y.as_f32() / length);
    let middle = from + by / 2.;
    let corner = |ahead: f32, aside: f32| {
        let (ahead, aside) = (ahead * size, aside * size);
        middle + point(px(x * ahead - y * aside), px(y * ahead + x * aside))
    };
    for (grow, color) in [(1.35, black().opacity(0.45)), (1., color)] {
        let mut path = PathBuilder::fill();
        let corners = [
            corner(grow, 0.),
            corner(-0.7 * grow, 0.85 * grow),
            corner(-0.7 * grow, -0.85 * grow),
        ];
        path.add_polygon(&corners, true);
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
}

/// Behind, then the text.
fn on_yellow() -> [Hsla; 2] {
    [theme::yellow(), theme::background()]
}

/// Several kinds left to take: a yellow number, as in the list.
fn paint_mixed(count: usize, at: Point<Pixels>, size: f32, window: &mut Window, cx: &mut App) {
    let halo = theme::yellow().opacity(0.28);
    window.paint_quad(disc(at, BADGE * size, halo));
    if size >= 0.8 {
        paint_label(count.to_string(), at, on_yellow(), window, cx);
    }
}

fn paint_count(count: usize, middle: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let colors = [theme::background(), theme::text()];
    paint_label(count.to_string(), middle, colors, window, cx);
}

/// `colors`: behind, then of the text.
fn paint_label(
    text: String,
    middle: Point<Pixels>,
    colors: [Hsla; 2],
    window: &mut Window,
    cx: &mut App,
) {
    let text = SharedString::from(text);
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: colors[1],
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text, px(10.), &[run], None);
    let half = point(line.width / 2. + px(4.), px(7.));
    let pill = Bounds::from_corners(middle - half, middle + half);
    window.paint_quad(
        fill(pill, colors[0])
            .corner_radii(px(7.))
            .border_widths(px(1.))
            .border_color(color(None).opacity(0.6)),
    );
    let start = pill.origin + point(px(4.), px(0.));
    let _ = line.paint(start, px(14.), TextAlign::Left, None, window, cx);
}

/// As in the game: two sheets on a disc, blue when their floor is the one shown, at the right
/// of what is under the ground. `side`: 1 for the bottom, -1 for the top.
fn paint_layers(
    layers: Option<bool>,
    middle: Point<Pixels>,
    radius: f32,
    side: f32,
    window: &mut Window,
) {
    let Some(shown) = layers else { return };
    let size = (radius * 0.55).clamp(4.5, 8.5);
    let away = radius * 0.72;
    let at = middle + point(px(away), px(away * side));
    let behind = if shown {
        rgb(0x1e9be6).into()
    } else {
        rgb(0x2b2f38).into()
    };
    window.paint_quad(disc(at, size + 1., black().opacity(0.55)));
    window.paint_quad(disc(at, size, behind));
    let place = |x: f32, y: f32| at + point(px(x * size), px(y * size));
    let mut sheet = PathBuilder::fill();
    let corners = [
        place(0., -0.58),
        place(0.64, -0.2),
        place(0., 0.18),
        place(-0.64, -0.2),
    ];
    sheet.add_polygon(&corners, true);
    let mut under = PathBuilder::stroke(px(size * 0.2));
    under.move_to(place(-0.6, 0.18));
    under.line_to(place(0., 0.52));
    under.line_to(place(0.6, 0.18));
    for path in [sheet.build(), under.build()].into_iter().flatten() {
        window.paint_path(path, white());
    }
}

fn paint_check(middle: Point<Pixels>, color: Hsla, window: &mut Window) {
    window.paint_quad(disc(middle, 5.5, color));
    let mut path = PathBuilder::stroke(px(1.5));
    path.move_to(middle + point(px(-2.4), px(0.2)));
    path.line_to(middle + point(px(-0.6), px(2.)));
    path.line_to(middle + point(px(2.5), px(-1.8)));
    if let Ok(path) = path.build() {
        window.paint_path(path, theme::background());
    }
}

/// An arrowhead towards what the character faces: the north is at the top.
fn paint_player(sign: &Sign, middle: Point<Pixels>, window: &mut Window) {
    window.paint_quad(disc(middle, 20., player().opacity(0.22)));
    let (sin, cos) = sign.facing.to_radians().sin_cos();
    let shape = |grow: f32| {
        let corner = |x: f32, y: f32| {
            let (x, y) = (x * grow, y * grow);
            middle + point(px(x * cos - y * sin), px(x * sin + y * cos))
        };
        let mut path = PathBuilder::fill();
        let corners = [
            corner(0., -10.),
            corner(7.5, 8.),
            corner(0., 4.),
            corner(-7.5, 8.),
        ];
        path.add_polygon(&corners, true);
        path.build().ok()
    };
    for (grow, color) in [(1.35, white()), (1., player())] {
        if let Some(path) = shape(grow) {
            window.paint_path(path, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{bounds, point, px, size};

    use super::in_sight;

    #[test]
    fn dots_only_what_is_in_sight() {
        let window = bounds(point(px(100.), px(100.)), size(px(200.), px(100.)));
        let sight = |from: [f32; 2], to: [f32; 2]| {
            let [from, to] = [from, to].map(|[x, y]| point(px(x), px(y)));
            in_sight(from, to, window)
        };
        assert_eq!(sight([0., 150.], [400., 150.]), Some([0.25, 0.75]));
        assert_eq!(sight([150., 150.], [200., 180.]), Some([0., 1.]));
        assert_eq!(sight([0., 50.], [400., 50.]), None);
        assert_eq!(sight([0., 150.], [50., 150.]), None);
    }
}
