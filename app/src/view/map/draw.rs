//! What the Map page paints: background, trail, chests, challenges, player.

use super::*;

pub(super) type Picture = Arc<RenderImage>;

/// Half the size of a chest's badge, and of a dot.
const BADGE: f32 = 14.;
const DOT: f32 = 3.;
/// Of a challenge or a Seelie.
pub(super) fn icon(task: Task) -> IconName {
    match task {
        Task::Challenge => IconName::Trophy,
        Task::Seelie => IconName::Sparkles,
    }
}

pub(super) enum What {
    Chest(ChestKind),
    Task(Task),
    Puzzle,
    /// Its kind on the official map, and how many are there.
    Place(u64, usize),
}

/// What the player turned on: it must show, unlike what they may have taken.
fn is_faint(mark: &Mark) -> bool {
    mark.state.is_none() && !matches!(mark.what, What::Place(..))
}

pub(super) const PUZZLE: IconName = IconName::Puzzle;

pub(super) struct Mark {
    pub at: [f32; 2],
    pub what: What,
    /// `None`: only the official map knows it.
    pub state: Option<State>,
    pub which: Chosen,
    pub chosen: bool,
}

/// The player.
pub(super) struct Sign {
    pub at: [f32; 2],
    pub facing: f32,
}

pub(super) struct Scene {
    pub camera: Camera,
    /// Pixels of the screen for a unit of GPUI.
    pub scale: f32,
    pub tiles: Vec<(Tile, Picture)>,
    pub icons: HashMap<ChestKind, Picture>,
    /// By group of the official map.
    pub labels: HashMap<u64, Picture>,
    pub trail: Drawn,
    pub marks: Vec<Mark>,
    pub player: Option<Sign>,
}

/// What the map's own images show around the land, to go on beyond its edges.
fn sea() -> Hsla {
    rgb(0x10171f).into()
}

pub(super) fn player() -> Hsla {
    rgb(0x4cc2ff).into()
}

pub(super) fn color(state: Option<State>) -> Hsla {
    match state {
        Some(State::Opened) => theme::green(),
        Some(_) => theme::yellow(),
        None => rgb(0xc9ccd3).into(),
    }
}

/// How far from its middle a mark can be clicked.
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

impl Scene {
    pub(super) fn paint(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let mask = ContentMask { bounds };
        window.with_content_mask(Some(mask), |window| {
            window.paint_quad(fill(bounds, sea()));
            for (tile, picture) in &self.tiles {
                self.paint_tile(*tile, picture, bounds, window);
            }
            // The chests must stand out.
            window.paint_quad(fill(bounds, black().opacity(0.18)));
            self.trail.paint(&self.camera, self.scale, bounds, window);
            let badges = self.camera.zoom >= PICTURES_FROM;
            for mark in &self.marks {
                let middle = self.camera.place(mark.at, bounds, self.scale);
                if !bounds.dilate(px(2. * BADGE)).contains(&middle) {
                    continue;
                }
                if badges || mark.chosen || matches!(mark.what, What::Place(..)) {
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
            if let Some(player) = &self.player {
                paint_player(
                    player,
                    self.camera.place(player.at, bounds, self.scale),
                    window,
                );
            }
        });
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
        let radius = if left || mark.chosen {
            BADGE
        } else {
            BADGE - 3.
        };
        if left || mark.chosen {
            window.paint_quad(disc(middle, radius + 5., color.opacity(0.28)));
        }
        window.paint_quad(
            disc(middle, radius, theme::background().opacity(0.88))
                .border_widths(px(if left { 2. } else { 1.5 }))
                .border_color(color.opacity(if is_faint(mark) { 0.55 } else { 1. })),
        );
        let grey = is_faint(mark);
        let picture = match &mark.what {
            What::Chest(kind) => self.icons.get(kind),
            What::Place(label, _) => self.labels.get(label),
            _ => None,
        };
        match &mark.what {
            What::Chest(_) | What::Place(..) => {
                if let Some(icon) = picture {
                    let place = around(middle, radius * 0.68);
                    let corners = Corners::default();
                    let _ = window.paint_image(place, place, corners, icon.clone(), 0, grey);
                }
            }
            What::Task(_) | What::Puzzle => {
                let icon = match &mark.what {
                    What::Task(task) => icon(*task),
                    _ => PUZZLE,
                };
                let place = around(middle, radius * 0.55);
                let turn = TransformationMatrix::unit();
                let _ = window.paint_svg(place, icon.path(), None, turn, color, cx);
            }
        }
        if let What::Place(_, count @ 2..) = mark.what {
            paint_count(count, middle + point(px(0.), px(radius)), window, cx);
        }
        if mark.state == Some(State::Opened) {
            paint_check(middle + point(px(radius * 0.7), px(radius * 0.7)), window);
        }
    }
}

/// `behind`: the player looks for something else.
fn paint_dot(mark: &Mark, middle: Point<Pixels>, zoom: f32, behind: bool, window: &mut Window) {
    // Thousands of them: from afar, they must let the land show.
    let near = (zoom / PICTURES_FROM).min(1.).sqrt();
    let radius = match mark.state {
        None if is_faint(mark) => (DOT - 1.) * (0.4 + 0.6 * near),
        None => DOT,
        Some(State::Opened) => DOT,
        Some(_) => DOT + 1.5,
    };
    if mark.state.is_some() {
        window.paint_quad(disc(middle, radius + 1., black().opacity(0.7)));
    }
    let color = color(mark.state);
    let color = match mark.state {
        None if is_faint(mark) => {
            color.opacity((0.25 + 0.6 * near) * if behind { 0.4 } else { 1. })
        }
        _ => color,
    };
    window.paint_quad(disc(middle, radius, color));
}

fn paint_count(count: usize, middle: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let text = SharedString::from(count.to_string());
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: theme::text(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text, px(10.), &[run], None);
    let half = point(line.width / 2. + px(4.), px(7.));
    let pill = Bounds::from_corners(middle - half, middle + half);
    window.paint_quad(
        fill(pill, theme::background())
            .corner_radii(px(7.))
            .border_widths(px(1.))
            .border_color(color(None).opacity(0.6)),
    );
    let start = pill.origin + point(px(4.), px(0.));
    let _ = line.paint(start, px(14.), TextAlign::Left, None, window, cx);
}

fn paint_check(middle: Point<Pixels>, window: &mut Window) {
    window.paint_quad(disc(middle, 5.5, theme::green()));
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
