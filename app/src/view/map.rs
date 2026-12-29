//! Map page: the world the player is in, where they are, and the chests around.
//!
//! The background is made of small images, at several levels of detail. The view decodes
//! those in sight and drops the others: Teyvat whole would take gigabytes.

mod draw;
mod ink;
mod routes;
mod site;
mod trail;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use aaru_core::images;
use aaru_core::lang::Lang;
use aaru_core::map::{self as maps, Kind as ChestKind, MAPS, Map, Official, Puzzle, Spot};
use aaru_core::world::{Challenge, Chest, Cover, Player, Progress, State, Task};

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use crate::settings::MapFilters;

use super::*;
use crate::assets::read_image;
use crate::glide::Glide;
use draw::{Mark, Picture, Scene, Sign, What};
use routes::RouteView;
use site::Site;
use trail::{Drawn, TrailView};

/// Pixels of the screen for one of the map: the longest side of the smallest view, and the
/// largest zoom.
const SMALLEST: f32 = 920.;
const CLOSEST: f32 = 4.;
/// When the map goes to the player, in pixels of the screen for a metre.
const AROUND: f32 = 0.6;
/// From here, the chests have their picture. Below, they are dots.
const PICTURES_FROM: f32 = 0.3;
/// A press that moves less than this is a click.
const STILL: f32 = 4.;
const LISTED: usize = 6;
const CARD: f32 = 270.;
const GUARD_ROW: f32 = 24.;

/// What the middle of the window shows.
#[derive(Clone, Copy, PartialEq)]
struct Camera {
    map: &'static Map,
    centre: [f32; 2],
    zoom: f32,
}

/// The zoom that shows the whole map in a small window.
fn farthest(map: &Map) -> f32 {
    SMALLEST / map.size[0].max(map.size[1])
}

impl Camera {
    /// From the map to the screen, on whole pixels, `scale` of them for a unit. GPUI rounds
    /// each side of what it draws: the whole map moves by whole pixels, or its parts would
    /// tremble against each other while it follows the player.
    fn place(&self, at: [f32; 2], bounds: Bounds<Pixels>, scale: f32) -> Point<Pixels> {
        let snap = |v: f32| (v * scale).round() / scale;
        let middle = bounds.center();
        let on = |middle: Pixels, axis: usize| {
            let origin = snap(snap(middle.as_f32()) - self.centre[axis] * self.zoom);
            px(snap(origin + at[axis] * self.zoom))
        };
        point(on(middle.x, 0), on(middle.y, 1))
    }

    fn under(&self, at: Point<Pixels>, bounds: Bounds<Pixels>) -> [f32; 2] {
        let from = at - bounds.center();
        [
            self.centre[0] + from.x.as_f32() / self.zoom,
            self.centre[1] + from.y.as_f32() / self.zoom,
        ]
    }

    /// Whatever is under `at` stays there.
    fn zoom(&mut self, factor: f32, at: Point<Pixels>, bounds: Bounds<Pixels>) {
        let kept = self.under(at, bounds);
        self.zoom = (self.zoom * factor).clamp(farthest(self.map), CLOSEST);
        let now = self.under(at, bounds);
        self.shift([kept[0] - now[0], kept[1] - now[1]]);
    }

    fn shift(&mut self, by: [f32; 2]) {
        for ((centre, by), size) in self.centre.iter_mut().zip(by).zip(self.map.size) {
            *centre = (*centre + by).clamp(0., size);
        }
    }

    /// The level whose images are the closest to the pixels of the screen.
    fn level(&self, scale: f32) -> u32 {
        let level = (1. / (self.zoom * scale)).log2() + 0.3;
        level.clamp(0., self.map.coarsest as f32) as u32
    }

    /// Columns and rows of the images in sight, at this level.
    fn tiles(&self, level: u32, bounds: Bounds<Pixels>) -> Vec<Tile> {
        let side = maps::TILE * 2f32.powi(level as i32);
        let first = self.under(bounds.origin, bounds);
        let last = self.under(bounds.bottom_right(), bounds);
        let range = |axis: usize| {
            let count = (self.map.size[axis] / side).ceil() as u32;
            let from = (first[axis] / side).max(0.) as u32;
            let to = (last[axis] / side).max(0.) as u32 + 1;
            from..to.min(count)
        };
        let row = |y| {
            range(0).map(move |x| Tile {
                map: self.map.folder,
                level,
                x,
                y,
            })
        };
        range(1).flat_map(row).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Tile {
    /// Folder of its images.
    map: &'static str,
    level: u32,
    x: u32,
    y: u32,
}

impl Tile {
    fn name(self) -> String {
        format!("{}/{}-{}-{}", self.map, self.level, self.x, self.y)
    }
}

/// What an official map has, once asked.
enum Spots {
    Asked,
    Found(Rc<Official>),
    Failed,
}

/// On the map of the world the player is in. Nowhere for a domain.
fn spot(player: &Player) -> [f32; 2] {
    maps::of(player.scene).map_or([0.; 2], |map| map.place(player.at))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chosen {
    /// Its group and number in the game.
    Chest(u64, u64),
    Spot(u64),
    Challenge(u64, u64),
    Puzzle(u64),
    /// Its group on the official map, and its number.
    Place(u64, u64),
}

/// A challenge won is like a chest opened: nothing is left to do there.
fn state_of(challenge: &Challenge) -> State {
    match challenge.progress {
        Progress::Done => State::Opened,
        Progress::ToDo | Progress::Running => State::Ready,
    }
}

/// What the official map has besides what the game has shown.
#[derive(Clone, Default)]
struct Left {
    /// Account, world and number of chests and challenges known.
    from: (Option<u64>, u64, usize, usize),
    spots: Rc<[Spot]>,
    puzzles: Rc<[Puzzle]>,
}

/// An image of the map, painted without an element of GPUI: `crate::pictures` does not know it.
struct Decoded {
    /// `None` while it is being decoded.
    picture: Option<Picture>,
    /// Last time it was drawn.
    used: Instant,
}

/// Also leaves the memory of the graphics card.
fn forget(decoded: Decoded, cx: &mut App) {
    if let Some(picture) = decoded.picture {
        cx.drop_image(picture, None);
    }
}

pub(super) struct MapView {
    /// The one shown.
    map: &'static Map,
    /// Scene of the game where the player was last.
    scene: Option<u64>,
    camera: Option<Camera>,
    /// The camera has already gone to the player once.
    found: bool,
    follow: bool,
    /// Where the mouse was last, and how far it went since it was pressed.
    drag: Option<(Point<Pixels>, f32)>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    chosen: Option<Chosen>,
    /// Whose map it is.
    account: Option<u64>,
    /// As in the settings.
    filters: MapFilters,
    trail: TrailView,
    /// By scene, with the names of the puzzles in this language.
    spots: HashMap<u64, Spots>,
    lang: Option<Lang>,
    site: Site,
    routes: RouteView,
    left: Option<Left>,
    player: Option<Glide>,
    /// By name.
    pictures: HashMap<String, Decoded>,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            map: &MAPS[0],
            scene: None,
            camera: None,
            found: false,
            follow: true,
            drag: None,
            bounds: Rc::default(),
            chosen: None,
            account: None,
            filters: MapFilters::default(),
            trail: TrailView::default(),
            spots: HashMap::new(),
            lang: None,
            site: Site::default(),
            routes: RouteView::default(),
            left: None,
            player: None,
            pictures: HashMap::new(),
        }
    }
}

impl MapView {
    pub(super) fn new(filters: MapFilters) -> Self {
        Self {
            filters,
            ..Self::default()
        }
    }

    /// An image, if it is decoded. It is then among those on display.
    fn picture(&mut self, name: &str, now: Instant) -> Option<Picture> {
        let decoded = self.pictures.get_mut(name)?;
        decoded.used = now;
        decoded.picture.clone()
    }

    /// Forgets the images not shown for the longest time.
    fn forget_old_ones(&mut self, cx: &mut App) {
        let known = self.pictures.iter().map(|(name, decoded)| {
            let bytes = decoded.picture.as_ref().and_then(|p| p.as_bytes(0));
            (name.clone(), decoded.used, bytes.map_or(0, <[u8]>::len))
        });
        for name in pictures::too_many(known.collect()) {
            if let Some(decoded) = self.pictures.remove(&name) {
                forget(decoded, cx);
            }
        }
    }

    /// The player has moved since the page was drawn.
    pub(super) fn is_behind(&self, player: Option<Player>) -> bool {
        self.player.map(|glide| glide.to) != player
    }

    /// Changes world.
    fn show(&mut self, map: &'static Map) {
        if self.map == map {
            return;
        }
        self.map = map;
        self.camera = None;
        self.found = false;
        self.chosen = None;
        self.left = None;
        self.routes.leave();
    }

    pub(super) fn routes_open(&self) -> bool {
        self.routes.open
    }

    /// Back to the player, in whatever world they are.
    fn go_to_player(&mut self) {
        if let Some(map) = self.player.and_then(|p| maps::of(p.to.scene)) {
            self.show(map);
        }
        self.follow = true;
    }

    fn follow_player(&mut self, player: Option<Player>, animated: bool) {
        if !self.is_behind(player) {
            return;
        }
        let arrived = player.map(|p| p.scene).filter(|s| self.scene != Some(*s));
        if let Some(scene) = arrived {
            self.scene = Some(scene);
            // A domain has no map: the last one stays.
            if let Some(map) = maps::of(scene).filter(|map| *map != self.map) {
                self.show(map);
                self.follow = true;
            }
        }
        let before = self.player.filter(|_| animated);
        self.player = player.map(|to| Glide::new(before.as_ref(), to));
    }

    fn on_map(&self) -> Option<&Glide> {
        self.player
            .as_ref()
            .filter(|p| p.to.scene == self.map.scene)
    }

    /// Where their marker is now, when they are on the map shown.
    fn marker(&self) -> Option<[f32; 2]> {
        self.on_map().map(|p| self.map.place(p.at()))
    }

    /// The camera for this frame.
    fn look(&mut self) -> Camera {
        let player = self.marker();
        let start = Camera {
            map: self.map,
            centre: player.unwrap_or(self.map.size.map(|side| side / 2.)),
            zoom: if player.is_some() {
                AROUND
            } else {
                farthest(self.map)
            },
        };
        // Opened without the game, the map jumps to the player when they come in.
        let arrives = player.is_some() && !self.found && self.follow;
        self.found |= player.is_some();
        let mut camera = self.camera.filter(|_| !arrives).unwrap_or(start);
        if let Some(player) = player.filter(|_| self.follow) {
            camera.centre = player;
        }
        self.camera = Some(camera);
        camera
    }

    /// Whether this chest is among those to show.
    fn shows(&self, kind: ChestKind, state: Option<State>) -> bool {
        let state = match state {
            Some(State::Opened) => self.filters.opened,
            Some(_) => true,
            None => self.filters.unseen,
        };
        state && !self.filters.hidden.contains(&kind)
    }

    fn shows_challenge(&self, challenge: &Challenge) -> bool {
        self.filters.challenges && (self.filters.opened || challenge.progress != Progress::Done)
    }

    /// Spots of the official map that the game has not shown.
    fn left(&mut self, model: &Model) -> Left {
        let Some(Spots::Found(official)) = self.spots.get(&self.map.scene) else {
            self.left = None;
            return Left::default();
        };
        let (chests, challenges) = (&model.world.chests, &model.world.challenges);
        let scene = self.map.scene;
        let from = (model.uid, scene, chests.len(), challenges.len());
        if let Some(left) = self.left.as_ref().filter(|left| left.from == from) {
            return left.clone();
        }
        let spots = self.map.unseen(&official.spots, chests);
        let puzzles = self.map.unmet(&official.puzzles, challenges);
        let left = Left {
            from,
            spots: spots.into_iter().copied().collect(),
            puzzles: puzzles.into_iter().copied().collect(),
        };
        self.left = Some(left.clone());
        left
    }

    /// Everything to draw on the background, the most useful last: on top.
    fn marks(&mut self, model: &Model) -> Vec<Mark> {
        if self.routes.open {
            return Vec::new();
        }
        let left = self.left(model);
        let chosen = self.chosen;
        // Thousands of them: only from near.
        let near = self.camera.is_some_and(|c| c.zoom >= PICTURES_FROM);
        let puzzles = left
            .puzzles
            .iter()
            .filter(|p| self.filters.puzzles && (near || chosen == Some(Chosen::Puzzle(p.id))));
        let puzzles = puzzles.map(|p| Mark {
            at: p.at,
            what: What::Puzzle,
            state: None,
            which: Chosen::Puzzle(p.id),
            chosen: chosen == Some(Chosen::Puzzle(p.id)),
        });
        let spots = left.spots.iter().filter(|s| self.shows(s.kind, None));
        let spots = spots.map(|s| Mark {
            at: s.at,
            what: What::Chest(s.kind),
            state: None,
            which: Chosen::Spot(s.id),
            chosen: chosen == Some(Chosen::Spot(s.id)),
        });
        let chests = model.world.chests.iter();
        let chests =
            chests.filter(|c| c.scene == self.map.scene && self.shows(c.kind, Some(c.state)));
        let chests = chests.map(|c| Mark {
            at: self.map.place(c.at),
            what: What::Chest(c.kind),
            state: Some(c.state),
            which: Chosen::Chest(c.group, c.config),
            chosen: chosen == Some(Chosen::Chest(c.group, c.config)),
        });
        let challenges = model.world.challenges.iter();
        let challenges = challenges.filter(|c| c.scene == self.map.scene);
        let challenges = challenges
            .filter(|c| self.shows_challenge(c))
            .map(|c| Mark {
                at: self.map.place(c.place()),
                what: What::Task(c.task),
                state: Some(state_of(c)),
                which: Chosen::Challenge(c.group, c.config),
                chosen: chosen == Some(Chosen::Challenge(c.group, c.config)),
            });
        let mut marks: Vec<Mark> = puzzles
            .chain(self.places())
            .chain(self.gates(model))
            .chain(spots)
            .chain(chests)
            .chain(challenges)
            .collect();
        marks.sort_by_key(|mark| {
            let rank = match (mark.state, &mark.what) {
                (None, What::Gate(..)) => 1,
                (None, What::Place(..)) => 3,
                (None, _) => 0,
                (Some(State::Opened), _) => 2,
                (Some(_), _) => 4,
            };
            (mark.chosen, rank)
        });
        marks
    }
}

impl Stats {
    pub(super) fn map(
        &mut self,
        model: &Model,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let animated = self.animated();
        let view = &mut self.map_view;
        if view.account != model.uid {
            view.account = model.uid;
            view.chosen = None;
        }
        view.follow_player(model.world.player, animated);
        view.look();
        if view
            .player
            .is_some_and(|glide| glide.progress() < 1. || glide.turns())
        {
            window.request_animation_frame();
        }
        self.ask_spots(cx);
        self.ask_places(cx);
        self.map_view.look_at_gates(model);
        self.look_for_gates(cx);
        self.prepare_route(model, cx);
        let camera = self.map_view.look();
        let marks = self.map_view.marks(model);
        self.ask_note(model, cx);
        let trail = self.trail(&camera, model, window, cx);
        let route = self.map_view.drawn_route(model, Instant::now());
        let scene = self.scene(camera, marks, trail, route, window, cx);
        h_flex()
            .size_full()
            .items_start()
            .child(match self.route_side(model, cx) {
                Some(side) => side.into_any_element(),
                None => self.map_side(model, cx).into_any_element(),
            })
            .child(self.map_area(scene, model, cx))
            .into_any_element()
    }

    fn keep_filters(&mut self, cx: &mut Context<Self>) {
        self.settings.map = self.map_view.filters.clone();
        self.save();
        cx.notify();
    }

    /// Asked once for each world, the first time it is shown.
    fn ask_spots(&mut self, cx: &mut Context<Self>) {
        // The same switch as the background, which comes from the same site.
        let map = self.map_view.map;
        let lang = self.settings.language;
        if self.map_view.lang.replace(lang) != Some(lang) {
            self.map_view.spots.clear();
            self.map_view.site.notes.clear();
            self.map_view.routes.forget_names();
        }
        if !self.settings.images || self.map_view.spots.contains_key(&map.scene) {
            return;
        }
        self.map_view.spots.insert(map.scene, Spots::Asked);
        cx.spawn(async move |this, cx| {
            let asked = cx.background_executor().spawn(async move { map.ask(lang) });
            let found = asked.await;
            let _ = this.update(cx, |this, cx| {
                this.map_view.left = None;
                let spots = match found {
                    Ok(spots) => Spots::Found(spots.into()),
                    Err(e) => {
                        eprintln!("no chests for the map: {e:#}");
                        Spots::Failed
                    }
                };
                this.map_view.spots.insert(map.scene, spots);
                cx.notify();
            });
        })
        .detach();
    }

    /// Gathers what the page draws, and asks for the pictures that are missing.
    fn scene(
        &mut self,
        camera: Camera,
        marks: Vec<Mark>,
        trail: Drawn,
        route: Option<draw::Route>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Scene {
        let bounds = self.map_view.bounds.get();
        let mut tiles = Vec::new();
        let now = Instant::now();
        // Nothing is known of the window before the first frame.
        if bounds.size.width > px(0.) {
            let level = camera.level(window.scale_factor());
            // The coarser levels are under the others: they show until those are there.
            for under in (level..=camera.map.coarsest).rev() {
                let needed = under == level || under == camera.map.coarsest;
                for tile in camera.tiles(under, bounds) {
                    let name = tile.name();
                    if needed {
                        self.want(&name, cx);
                    }
                    if let Some(picture) = self.map_view.picture(&name, now) {
                        tiles.push((tile, picture));
                    }
                }
            }
        }
        let mut icons = HashMap::new();
        let oculi = ChestKind::OCULI.map(|(item, ..)| ChestKind::Oculus(item));
        for kind in ChestKind::ALL.into_iter().chain(oculi) {
            let (folder, name) = kind.image();
            let name = format!("{folder}/{name}");
            self.want(&name, cx);
            if let Some(picture) = self.map_view.picture(&name, now) {
                icons.insert(kind, picture);
            }
        }
        let labels = self.label_pictures(now, cx);
        self.map_view.forget_old_ones(cx);
        let player = self.map_view.on_map();
        Scene {
            camera,
            scale: window.scale_factor(),
            tiles,
            icons,
            labels,
            gates: self.map_view.routes.gates.clone(),
            trail,
            route,
            marks,
            player: player.map(|p| Sign {
                at: camera.map.place(p.at()),
                facing: p.facing(),
            }),
        }
    }

    /// Reads a picture away from the window's thread, once it is on this computer.
    fn want(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.map_view.pictures.contains_key(name) || !has_image(name) {
            return;
        }
        let name = name.to_owned();
        let decoding = Decoded {
            picture: None,
            used: Instant::now(),
        };
        self.map_view.pictures.insert(name.clone(), decoding);
        cx.spawn(async move |this, cx| {
            let read = {
                let name = name.clone();
                let edge = MAPS.iter().any(|map| name.starts_with(map.folder));
                let read = async move { images::decode(&read_image(&name)?, edge) };
                cx.background_executor().spawn(read).await
            };
            let _ = this.update(cx, |this, cx| {
                // An unreadable one stays marked as being decoded: never asked again.
                // The page may have been left since.
                if let Some(frame) = read
                    && let Some(decoded) = this.map_view.pictures.get_mut(&name)
                {
                    decoded.picture = Some(Arc::new(RenderImage::new([frame])));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The page is left: its images are read again next time, in a few milliseconds.
    pub(super) fn close_map(&mut self, cx: &mut App) {
        self.map_view.site.forget_failures();
        self.map_view.routes.forget_failures();
        for picture in self.map_view.pictures.drain() {
            forget(picture.1, cx);
        }
        self.map_view.trail.close(cx);
    }

    fn map_area(&self, scene: Scene, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let kept = self.map_view.bounds.clone();
        let this = cx.weak_entity();
        let card = self.chosen_card(&scene.camera, scene.scale, model);
        let rights = match &scene.route {
            Some(route) if route.official => self.text().routes.rights,
            _ => text.rights,
        };
        let measure = move |bounds, _: &mut Window, cx: &mut App| {
            if kept.replace(bounds) != bounds {
                // The images in sight are not the same.
                let this = this.clone();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |_, cx| cx.notify());
                });
            }
        };
        let paint =
            move |bounds, (), window: &mut Window, cx: &mut App| scene.paint(bounds, window, cx);
        let warning = match self.map_view.spots.get(&self.map_view.map.scene) {
            _ if !self.settings.images => Some(text.no_images),
            Some(Spots::Failed) => Some(text.failed),
            _ => None,
        };
        let dragged = self.map_view.drag.is_some_and(|(_, moved)| moved > STILL);
        div()
            .id("map")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .when(dragged, |this| this.cursor_grabbing())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_map))
            .on_mouse_move(cx.listener(Self::drag_map))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_map))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.map_view.drag = None),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let by = event.delta.pixel_delta(px(40.)).y.as_f32();
                this.zoom_map(2f32.powf(by / 120.), Some(event.position), cx);
                cx.stop_propagation();
            }))
            .child(canvas(measure, paint).absolute().size_full())
            .child(self.where_am_i(model, cx))
            .child(self.beta())
            .children(warning.map(|warning| {
                floating()
                    .left_4()
                    .bottom_4()
                    .max_w(px(360.))
                    .p_3()
                    .text_color(theme::secondary())
                    .child(warning)
            }))
            .children(card)
            .child(self.map_buttons(cx))
            .child(
                div()
                    .absolute()
                    .right(px(10.))
                    .bottom(px(6.))
                    .text_size(px(11.))
                    .text_color(theme::secondary())
                    .child(rights),
            )
    }

    fn press_map(&mut self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        self.map_view.drag = Some((event.position, 0.));
    }

    fn drag_map(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((last, moved)) = self.map_view.drag else {
            return;
        };
        // Released outside the window.
        if event.pressed_button != Some(MouseButton::Left) {
            self.map_view.drag = None;
            return;
        }
        let by = event.position - last;
        let [x, y] = [by.x.as_f32(), by.y.as_f32()];
        let moved = moved + x.hypot(y);
        self.map_view.drag = Some((event.position, moved));
        if moved > STILL
            && let Some(camera) = &mut self.map_view.camera
        {
            camera.shift([-x / camera.zoom, -y / camera.zoom]);
            self.map_view.follow = false;
            cx.notify();
        }
    }

    fn release_map(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let drag = self.map_view.drag.take();
        cx.notify();
        let Some(camera) = self.map_view.camera else {
            return;
        };
        if drag.is_none_or(|(_, moved)| moved > STILL) {
            return;
        }
        let engine = self.engine.clone();
        let bounds = self.map_view.bounds.get();
        let scale = window.scale_factor();
        let reach = draw::reach(camera.zoom);
        if self.map_view.routes.open {
            let near = |at| {
                let away = camera.place(at, bounds, scale) - event.position;
                let away = away.x.as_f32().hypot(away.y.as_f32());
                (away <= reach).then_some(away)
            };
            let step = self.map_view.step_at(&engine.model(), near);
            if let Some(step) = step {
                self.choose_step(step, cx);
            }
            return;
        }
        let marks = self.map_view.marks(&engine.model());
        // The last ones are above.
        let under = marks.iter().rev().filter_map(|mark| {
            let away = camera.place(mark.at, bounds, scale) - event.position;
            let away = away.x.as_f32().hypot(away.y.as_f32());
            // Shown with its picture from any height.
            let reach = match mark.what {
                What::Place(..) => draw::reach(PICTURES_FROM),
                What::Gate(..) => draw::gate_radius(camera.zoom),
                _ => reach,
            };
            (away <= reach).then_some((mark, away))
        });
        let nearest = under.min_by(|a, b| a.1.total_cmp(&b.1));
        let chosen = nearest.map(|(mark, _)| (mark.which, mark.at, &mark.what));
        if let Some((_, at, What::Place(_, 2..))) = chosen
            && let Some(camera) = &mut self.map_view.camera
        {
            camera.centre = at;
            camera.zoom *= 2.;
            self.map_view.follow = false;
            return;
        }
        self.map_view.chosen = chosen.map(|(which, ..)| which);
    }

    /// `None`: around the middle, as with the buttons.
    fn zoom_map(&mut self, factor: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let bounds = self.map_view.bounds.get();
        // The player stays in the middle when the map follows them.
        let at = at.filter(|_| !self.map_view.follow || self.map_view.on_map().is_none());
        if let Some(camera) = &mut self.map_view.camera {
            camera.zoom(factor, at.unwrap_or(bounds.center()), bounds);
            cx.notify();
        }
    }

    fn map_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let view = &self.map_view;
        let here = view.player.is_some_and(|p| maps::of(p.to.scene).is_some());
        let following = view.follow && view.on_map().is_some();
        let button = |id, icon, tip: &'static str, active| {
            press(id, tip)
                .size(px(34.))
                .justify_center()
                .hover(|style| style.bg(theme::selected()))
                .child(Icon::new(icon).size(px(16.)).text_color(if active {
                    draw::player()
                } else {
                    theme::text()
                }))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        };
        floating()
            .right_4()
            .bottom(px(30.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(here, |this| {
                this.child(
                    button("map-follow", IconName::LocateFixed, text.follow, following).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.map_view.go_to_player();
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(
                button("map-in", IconName::Plus, text.zoom_in, false)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_map(1.6, None, cx))),
            )
            .child(
                button("map-out", IconName::Minus, text.zoom_out, false)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_map(1. / 1.6, None, cx))),
            )
    }

    /// The world shown, which can be another than the player's.
    fn world_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().map;
        let stats = cx.entity();
        let shown = self.map_view.map;
        Button::new("map-world")
            .ghost()
            .small()
            .label(text.world(shown))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                MAPS.iter().fold(menu, |menu, map| {
                    let stats = stats.clone();
                    menu.item(
                        PopupMenuItem::new(text.world(map))
                            .checked(map == shown)
                            .on_click(move |_, _, cx| {
                                stats.update(cx, |this, cx| {
                                    this.map_view.show(map);
                                    cx.notify();
                                });
                            }),
                    )
                })
            })
    }

    fn where_am_i(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let zone = model.place.as_ref().map(|place| place.details.clone());
        let (color, label, detail) = match self.map_view.player {
            Some(_) if self.map_view.on_map().is_some() => (draw::player(), text.here, zone),
            Some(_) => (theme::muted(), text.elsewhere, None),
            None => (theme::muted(), text.not_playing, None),
        };
        floating().top_4().left_4().pl_1().pr_3().py_1().child(
            h_flex()
                .gap_2()
                .child(self.world_menu(cx))
                .child(dot(color))
                .child(label)
                .children(detail.map(|zone| div().text_color(theme::muted()).child(zone))),
        )
    }

    /// The points of the map come from several places, and can be wrong.
    fn beta(&self) -> impl IntoElement {
        let text = self.text().map;
        let page = format!("{}/issues/new/choose", updates::REPOSITORY);
        // The label is as far from the left as from the top, in corners with the same centre.
        const AROUND: f32 = 4.;
        const ROUND: f32 = 4.;
        let frame = floating().top_4().right_4().p(px(AROUND)).pr(px(10.));
        frame.rounded(px(ROUND + AROUND + 1.)).child(
            h_flex()
                .gap_2()
                .text_size(px(12.))
                .child(
                    h_flex()
                        .h(px(20.))
                        .px(px(6.))
                        .rounded(px(ROUND))
                        .text_size(px(11.))
                        .text_color(theme::accent())
                        .bg(theme::accent().opacity(0.14))
                        .child(text.beta),
                )
                .child(
                    press("map-report", text.report)
                        .text_color(theme::secondary())
                        .hover(|style| style.underline())
                        .on_click(move |_, _, cx| cx.open_url(&page))
                        .child(text.report),
                ),
        )
    }

    /// Beside the chest that was clicked.
    fn chosen_card(&self, camera: &Camera, scale: f32, model: &Model) -> Option<AnyElement> {
        let text = self.text().map;
        let note = self.map_view.note(model);
        let note = note.map(|note| small_text(note).whitespace_normal());
        let (at, kind, chest) = match self.map_view.chosen? {
            Chosen::Challenge(group, config) => {
                let mut challenges = model.world.challenges.iter();
                let found = challenges.find(|c| (c.group, c.config) == (group, config))?;
                return self.challenge_card(camera, scale, found);
            }
            Chosen::Chest(group, config) => {
                let mut chests = model.world.chests.iter();
                let chest = chests.find(|c| (c.group, c.config) == (group, config))?;
                (self.map_view.map.place(chest.at), chest.kind, Some(chest))
            }
            Chosen::Puzzle(id) => return self.puzzle_card(camera, scale, id, note),
            Chosen::Place(label, id) => {
                return self.place_card(model, camera, scale, label, id, note);
            }
            Chosen::Spot(id) => {
                let left = self.map_view.left.as_ref()?;
                let spot = left.spots.iter().find(|s| s.id == id)?;
                (spot.at, spot.kind, None)
            }
        };
        let state = chest.map(|c| c.state);
        if !self.map_view.shows(kind, state) {
            return None;
        }
        let guards = self.guards(chest);
        let challenge = chest.is_some_and(|c| c.challenge);
        let cover = chest.and_then(|c| c.cover).map(|cover| match cover {
            Cover::Rocks => text.under_rocks,
            Cover::Brambles => text.under_brambles,
            Cover::Ice => text.frozen,
        });
        let detail = match state {
            Some(State::Locked) if cover.is_some() => cover,
            Some(State::Locked) if challenge => Some(text.challenge),
            Some(State::Locked) if guards.is_empty() => Some(text.locked),
            Some(State::Locked) => Some(text.guarded),
            None if matches!(kind, ChestKind::Oculus(_)) => Some(text.oculus_detail),
            None => Some(text.unseen_detail),
            _ => None,
        };
        let facts = self.facts(at, chest.map(|c| (c.at[1], c.opened, c.seen)));
        let unknown = detail == Some(text.locked);
        let detail = detail.map(|d| div().text_color(theme::secondary()).child(d));
        let beside = chest.filter(|_| unknown).and_then(|chest| {
            let puzzle = self.map_view.beside(chest)?;
            let name = self.map_view.official()?.name(puzzle);
            Some(div().child(format!("{} {name}", text.beside)))
        });
        let rows = guards.len() + usize::from(beside.is_some()) + note_rows(note.is_some());
        let body = detail
            .into_iter()
            .chain(beside)
            .chain(note)
            .chain(guards)
            .chain(facts.map(small_text));
        let name = self.kind_name(kind);
        let head = (name, text.state(kind, state), draw::color(state));
        Some(self.card(
            camera.place(at, self.map_view.bounds.get(), scale),
            at,
            head,
            rows,
            body,
        ))
    }

    fn kind_name(&self, kind: ChestKind) -> SharedString {
        match kind {
            ChestKind::Oculus(item) => self
                .names
                .material(item)
                .unwrap_or_default()
                .to_owned()
                .into(),
            _ => self.text().map.chest(kind).into(),
        }
    }

    /// Only the official map knows it: nothing says whether it is solved.
    fn puzzle_card(
        &self,
        camera: &Camera,
        scale: f32,
        id: u64,
        note: Option<Div>,
    ) -> Option<AnyElement> {
        let view = &self.map_view;
        let puzzles = &view.left.as_ref().filter(|_| view.filters.puzzles)?.puzzles;
        let puzzle = puzzles.iter().find(|p| p.id == id)?;
        let text = self.text().map;
        let name = view.official()?.name(puzzle).to_owned().into();
        let detail = div()
            .text_color(theme::secondary())
            .child(text.puzzle_detail);
        let facts = self.facts(puzzle.at, None).map(small_text);
        let rows = note_rows(note.is_some());
        let body = std::iter::once(detail).chain(note).chain(facts);
        let head = (name, text.puzzle, draw::color(None));
        let place = camera.place(puzzle.at, view.bounds.get(), scale);
        Some(self.card(place, puzzle.at, head, rows, body))
    }

    fn challenge_card(
        &self,
        camera: &Camera,
        scale: f32,
        challenge: &Challenge,
    ) -> Option<AnyElement> {
        if !self.map_view.shows_challenge(challenge) {
            return None;
        }
        let text = self.text().map;
        let at = self.map_view.map.place(challenge.place());
        let detail = (challenge.progress != Progress::Done).then(|| {
            div()
                .text_color(theme::secondary())
                .child(text.reward(challenge.task))
        });
        let facts = self.facts(at, Some((challenge.place()[1], None, challenge.seen)));
        let body = detail.into_iter().chain(facts.map(small_text));
        let color = draw::color(Some(state_of(challenge)));
        let head = (
            text.task(challenge.task).into(),
            text.progress(challenge.progress),
            color,
        );
        Some(self.card(
            camera.place(at, self.map_view.bounds.get(), scale),
            at,
            head,
            0,
            body,
        ))
    }

    /// Beside `place`, which is `at` on the map. `head`: its title, then its badge.
    fn card(
        &self,
        place: Point<Pixels>,
        at: [f32; 2],
        (title, badge, color): (SharedString, &'static str, Hsla),
        rows: usize,
        body: impl Iterator<Item = Div>,
    ) -> AnyElement {
        let bounds = self.map_view.bounds.get();
        let place = place - bounds.origin;
        // On the side with room, and rather not over the player.
        let player = self.map_view.marker();
        let beside = player.is_none_or(|p| p[0] < at[0]) || place.x < px(24. + CARD);
        let right = beside && place.x + px(24. + CARD) < bounds.size.width;
        let x = place.x + px(if right { 24. } else { -24. - CARD });
        let lowest = (bounds.size.height - px(130. + GUARD_ROW * rows as f32)).max(px(0.));
        floating()
            .left(x)
            .top((place.y - px(30.)).clamp(px(0.), lowest))
            .w(px(CARD))
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(6.))
                            .rounded(px(4.))
                            .text_size(px(11.))
                            .text_color(color)
                            .bg(color.opacity(0.14))
                            .child(badge),
                    ),
            )
            .children(body)
            .into_any_element()
    }

    /// A row for each kind of monster around a locked chest.
    fn guards(&self, chest: Option<&Chest>) -> Vec<Div> {
        let guards = chest.map(Chest::guards).unwrap_or_default().into_iter();
        // Several numbers can be the same monster, for the player.
        let kinds = guards.map(|(id, n)| ((self.names.monster(id), gear::monster_icon(id)), n));
        let row = |((name, icon), count): ((String, Option<&'static str>), usize)| {
            let icon = icon.filter(|icon| has_image(&format!("monsters/{icon}")));
            let icon = icon.map_or_else(
                || menu_icon(IconName::Swords).into_any_element(),
                |icon| {
                    picture("monsters", icon)
                        .size(px(20.))
                        .rounded_full()
                        .into_any_element()
                },
            );
            let count = (count > 1).then(|| small_text(format!("× {count}")));
            h_flex()
                .h(px(GUARD_ROW))
                .gap_2()
                .child(h_flex().size(px(20.)).justify_center().child(icon))
                .child(div().min_w_0().truncate().child(name))
                .children(count)
        };
        most_numerous(kinds).into_iter().map(row).collect()
    }

    /// Such as "103 m · 12 m higher · seen 01:27".
    /// `known`: its height, then when it was opened and seen.
    fn facts(&self, at: [f32; 2], known: Option<(f32, Option<i64>, i64)>) -> Option<String> {
        let text = self.text().map;
        let mut facts = Vec::new();
        if let Some(player) = self.map_view.on_map() {
            let away = self.map_view.map.distance(spot(&player.to), at);
            facts.push(format!("{away:.0} m"));
            let climb = known.map_or(0., |(height, ..)| height - player.to.at[1]);
            if climb.abs() >= 10. {
                let way = if climb > 0. { text.higher } else { text.lower };
                facts.push(format!("{:.0} m {way}", climb.abs()));
            }
        }
        if let Some((_, opened, seen)) = known {
            let (label, at) = match opened {
                Some(at) => (text.opened_at, at),
                None => (text.seen_at, seen),
            };
            let today = day_of(at) == Some(Local::now().date_naive());
            let format = if today { "%H:%M" } else { "%d/%m %H:%M" };
            facts.push(format!("{label} {}", clock(at, format)));
        }
        (!facts.is_empty()).then(|| facts.join(" · "))
    }

    fn map_side(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let query = self.query(cx);
        let routes = self.map_view.routes.open;
        let rows = if routes {
            self.material_rows(model, &query, cx)
        } else if query.is_empty() {
            let mut rows = self.kept_rows(model, cx);
            let site = self.site_rows("", cx);
            if !site.is_empty() {
                rows.push(menu_heading(text.official).into_any_element());
                rows.extend(site);
            }
            rows
        } else {
            let found = self.site_rows(&query, cx);
            if found.is_empty() {
                vec![
                    div()
                        .p_2()
                        .child(small(text.nothing_found))
                        .into_any_element(),
                ]
            } else {
                found
            }
        };
        v_flex()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme::border())
            .child(self.search_box())
            .child(self.map_tabs(cx))
            .children(
                (!routes && model.linked())
                    .then(|| self.in_game(cx))
                    .flatten(),
            )
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .p(px(6.))
                        .children(rows)
                        .overflow_y_scrollbar(),
                ),
            )
    }

    /// The switch of the overlay's radar. Without the game, it is only in the settings.
    fn in_game(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let detail = text.chests_here_detail(self.settings.overlay_chests.range);
        let row = h_flex()
            .px_4()
            .py_2()
            .gap_2()
            .justify_between()
            .border_b_1()
            .border_color(theme::border())
            .child(
                v_flex()
                    .min_w_0()
                    .child(div().child(text.overlay.chests_here))
                    .child(small_text(detail)),
            )
            .child(self.chests_switch(cx));
        (overlay::AVAILABLE || self.settings.streaming.on).then_some(row)
    }

    /// What Aaru follows by itself: the chests to take, then the filters.
    fn kept_rows(&self, model: &Model, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text().map;
        let from = self.map_view.on_map().map(|p| spot(&p.to));
        let left = self.map_view.map.to_take(&model.world.chests, from);
        let left = left.into_iter();
        let left = left.filter(|(c, _)| self.map_view.shows(c.kind, Some(c.state)));
        let left = left.take(LISTED);
        let left = left.map(|(c, away)| self.chest_row(c, away, cx).into_any_element());
        let left: Vec<_> = left.collect();
        let mut rows = Vec::new();
        // They are seen while playing: without the game, only those already saved.
        if model.linked() || !left.is_empty() {
            rows.push(menu_heading(text.nearest).into_any_element());
        }
        if model.linked() && left.is_empty() {
            let nothing = v_flex()
                .px_2()
                .gap_1()
                .child(div().text_color(theme::secondary()).child(text.none_left))
                .child(small(text.none_left_detail));
            rows.push(nothing.into_any_element());
        }
        rows.extend(left);
        rows.push(self.trail_rows(cx).into_any_element());
        rows.push(menu_heading(text.kinds).into_any_element());
        let chests = ChestKind::ALL.into_iter();
        rows.extend(chests.filter_map(|kind| self.kind_row(kind, model, cx)));
        let oculi = ChestKind::OCULI.into_iter();
        let oculi =
            oculi.filter_map(|(item, ..)| self.kind_row(ChestKind::Oculus(item), model, cx));
        let oculi: Vec<_> = oculi.collect();
        if !oculi.is_empty() {
            rows.push(menu_heading(text.oculi).into_any_element());
            rows.extend(oculi);
        }
        rows.push(menu_heading(text.states).into_any_element());
        rows.extend(self.state_rows(model, cx));
        rows
    }

    fn state_rows(&self, model: &Model, cx: &mut Context<Self>) -> [AnyElement; 4] {
        let text = self.text().map;
        let view = &self.map_view;
        let puzzles = view.left.as_ref().map(|left| left.puzzles.len() as f64);
        [
            filter_row(
                "map-challenges",
                menu_icon(draw::icon(Task::Challenge)),
                text.challenges,
                self.challenges_left(model),
                view.filters.challenges,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.map_view.filters.challenges ^= true;
                    this.keep_filters(cx);
                }),
            )
            .into_any_element(),
            filter_row(
                "map-puzzles",
                menu_icon(draw::PUZZLE),
                text.puzzles,
                puzzles.map(|left| self.text().number(left)),
                view.filters.puzzles,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.map_view.filters.puzzles ^= true;
                    this.keep_filters(cx);
                }),
            )
            .into_any_element(),
            filter_row(
                "map-opened",
                dot(draw::color(Some(State::Opened))),
                text.opened,
                None,
                view.filters.opened,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.map_view.filters.opened ^= true;
                    this.keep_filters(cx);
                }),
            )
            .into_any_element(),
            filter_row(
                "map-unseen",
                dot(draw::color(None)),
                text.unseen,
                None,
                view.filters.unseen,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.map_view.filters.unseen ^= true;
                    this.keep_filters(cx);
                }),
            )
            .into_any_element(),
        ]
    }

    fn challenges_left(&self, model: &Model) -> Option<String> {
        let left = model
            .world
            .challenges
            .iter()
            .filter(|c| c.scene == self.map_view.map.scene && c.progress != Progress::Done);
        Some(self.text().number(left.count() as f64))
    }

    fn kind_row(
        &self,
        kind: ChestKind,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let seen = model.world.chests.iter();
        let seen = seen.filter(|c| c.kind == kind && c.scene == self.map_view.map.scene);
        let left = self
            .map_view
            .left
            .as_ref()
            .map_or(&[][..], |left| &left.spots);
        let count = seen.count() + left.iter().filter(|s| s.kind == kind).count();
        // Each world has its oculi, and nothing on the official map is an unknown chest.
        if matches!(kind, ChestKind::Other | ChestKind::Oculus(_)) && count == 0 {
            return None;
        }
        let row = filter_row(
            format!("map-{kind:?}"),
            kind_picture(kind),
            self.kind_name(kind),
            Some(self.text().number(count as f64)),
            !self.map_view.filters.hidden.contains(&kind),
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.map_view.filters.hidden.remove(&kind) {
                    this.map_view.filters.hidden.insert(kind);
                }
                this.keep_filters(cx);
            }),
        );
        Some(row.into_any_element())
    }

    /// A chest left to take. A click goes to it.
    fn chest_row(
        &self,
        chest: &Chest,
        away: Option<f32>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (at, which) = (
            self.map_view.map.place(chest.at),
            Chosen::Chest(chest.group, chest.config),
        );
        menu_row(
            SharedString::from(format!("chest-{}-{}", chest.group, chest.config)),
            self.kind_name(chest.kind),
            kind_picture(chest.kind),
            self.map_view.chosen == Some(which),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(self.kind_name(chest.kind)),
        )
        .children(away.map(|away| small_text(format!("{away:.0} m"))))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.map_view.chosen = Some(which);
            this.map_view.follow = false;
            if let Some(camera) = &mut this.map_view.camera {
                camera.centre = at;
                camera.zoom = camera.zoom.max(AROUND);
            }
            cx.notify();
        }))
    }
}

/// Over the map.
/// Room that the words of a player take on a card, at most, in rows of `GUARD_ROW`.
fn note_rows(some: bool) -> usize {
    if some { 5 } else { 0 }
}

fn floating() -> Div {
    div()
        .absolute()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::background())
        .shadow_lg()
        // A click here is never for the map behind.
        .block_mouse_except_scroll()
}

fn kind_picture(kind: ChestKind) -> Arriving {
    let (folder, name) = kind.image();
    picture(folder, name).size(px(20.))
}

fn filter_row(
    id: impl Into<SharedString>,
    lead: impl IntoElement,
    label: impl Into<SharedString>,
    count: Option<String>,
    on: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let lead = h_flex().size(px(20.)).justify_center().child(lead);
    let label = label.into();
    menu_row(id.into(), label.clone(), lead, false)
        .when(!on, |this| this.opacity(0.45))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .children(count.map(small_text))
        .child(
            Icon::new(if on { IconName::Eye } else { IconName::EyeOff })
                .size(px(14.))
                .text_color(theme::muted()),
        )
        .on_click(click)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aaru_core::map::MAPS;
    use aaru_core::world::Player;
    use gpui_kit::{Bounds, Pixels, point, px, size};

    use super::{CLOSEST, Camera, MapView, Tile, farthest};

    fn window() -> Bounds<Pixels> {
        Bounds::new(point(px(100.), px(50.)), size(px(800.), px(600.)))
    }

    #[test]
    fn zooming_keeps_what_is_under_the_mouse() {
        let mut camera = Camera {
            map: &MAPS[0],
            centre: [15000., 12000.],
            zoom: 0.5,
        };
        let mouse = point(px(200.), px(500.));
        let before = camera.under(mouse, window());
        camera.zoom(2., mouse, window());
        assert!(MAPS[0].distance(before, camera.under(mouse, window())) < 0.1);
        let back = camera.place(before, window(), 1.);
        assert!((back.x - mouse.x).abs() <= px(1.) && (back.y - mouse.y).abs() <= px(1.));
        camera.zoom(1000., mouse, window());
        assert_eq!(camera.zoom, CLOSEST);
    }

    #[test]
    fn everything_moves_together() {
        let marks = [[15010.3, 12020.8], [14980.1, 11990.6], [15200.7, 12100.2]];
        let from = |step: u16| {
            let camera = Camera {
                map: &MAPS[0],
                centre: [15000. + f32::from(step) * 0.13, 12000.],
                zoom: 0.6,
            };
            let first = camera.place(marks[0], window(), 1.25);
            marks.map(|mark| {
                let away = camera.place(mark, window(), 1.25) - first;
                [away.x, away.y].map(|v| (v.as_f32() * 1.25).round())
            })
        };
        assert!((1..200).all(|step| from(step) == from(0)));
    }

    #[test]
    fn the_arrow_turns_little_by_little() {
        let mut view = MapView::default();
        let player = |facing| Player {
            scene: 3,
            at: [0.; 3],
            facing,
        };
        view.follow_player(Some(player(350.)), true);
        view.follow_player(Some(player(20.)), true);
        let glide = view.player.as_mut().unwrap();
        // Through the north, not the long way round.
        assert!((349. ..360.).contains(&glide.facing()));
        glide.since -= Duration::from_secs(5);
        assert!((glide.facing() - 380.).abs() < 0.1);
    }

    #[test]
    fn stays_zoomed_out_while_following() {
        let mut view = MapView::default();
        assert_eq!(view.look().zoom, farthest(&MAPS[0]));
        let player = Player {
            scene: 3,
            at: [1324., 497., 5888.],
            facing: 0.,
        };
        view.follow_player(Some(player), false);
        assert!(view.look().zoom > farthest(&MAPS[0]));
        view.camera = view.camera.map(|c| Camera {
            zoom: farthest(&MAPS[0]),
            ..c
        });
        assert_eq!(view.look().zoom, farthest(&MAPS[0]));
    }

    #[test]
    fn changes_world_with_the_player() {
        let mut view = MapView::default();
        let mut arrive = |scene| {
            let player = Player {
                scene,
                at: [0.; 3],
                facing: 0.,
            };
            view.follow_player(Some(player), true);
            view.look();
            let shown = view.map.scene;
            // The player then looks at Teyvat by hand.
            view.show(&MAPS[0]);
            view.follow = false;
            shown
        };
        assert_eq!(arrive(103), 103);
        // Moving inside this world changes nothing to what was chosen.
        assert_eq!(arrive(103), 3);
        assert_eq!(arrive(102), 102);
        // A domain.
        assert_eq!(arrive(20001), 3);
    }

    #[test]
    fn asks_for_the_images_in_sight_only() {
        let camera = |centre, zoom| Camera {
            map: &MAPS[0],
            centre,
            zoom,
        };
        let close = camera([15000., 12000.], 1.);
        assert_eq!((close.level(1.), close.level(2.)), (0, 0));
        // 800 by 600 metres.
        assert!((12..=20).contains(&close.tiles(0, window()).len()));
        let far = camera([0., 0.], farthest(&MAPS[0]));
        assert_eq!(far.level(1.), 4);
        // Never outside the map.
        let tiles = far.tiles(4, window());
        assert!(tiles.iter().all(|t| t.x < 9 && t.y < 8));
        assert!(tiles.contains(&Tile {
            map: MAPS[0].folder,
            level: 4,
            x: 0,
            y: 0
        }));
    }
}
