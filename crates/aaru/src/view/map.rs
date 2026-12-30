//! Map page: the world the player is in, where they are, and the chests around.
//!
//! The background is made of small images, at several levels of detail. The view decodes
//! those in sight and drops the others: Teyvat whole would take gigabytes.

mod draw;
mod floors;
mod import;
mod ink;
mod moves;
mod names;
mod players;
mod quest;
mod routes;
mod site;
mod trail;

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};

use aaru_core::lang::Lang;
use aaru_core::map::world::{Challenge, Chest, Cover, Player, Progress, State, Task};
use aaru_core::map::{self as maps, Kind as ChestKind, MAPS, Map, Official, Puzzle, Spot};
use aaru_core::online::images;

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use crate::settings::MapFilters;

use super::achievements::check;
use super::motion::slide;
use super::*;
use crate::assets::read_image;
use crate::glide::Glide;
use draw::{Mark, Picture, Scene, Sign, What};
use floors::FloorView;
pub(super) use import::ImportWindow;
use moves::{Layer, Light, Moves, Toggle};
use names::Names;
use routes::{RouteView, label_picture};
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
/// A zoom smaller than this, in powers of two, is done at once.
const SMALL_STEP: f32 = 0.15;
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

    /// The part of the map in sight, `margin` pixels of the screen wider.
    fn sight(&self, bounds: Bounds<Pixels>, margin: f32) -> [[f32; 2]; 2] {
        let bounds = bounds.dilate(px(margin));
        [
            self.under(bounds.origin, bounds),
            self.under(bounds.bottom_right(), bounds),
        ]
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
    /// Opened from another page, by its number in the game.
    Quest(u64),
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
    /// Account, world, number of chests and challenges known, and last import.
    from: (Option<u64>, u64, usize, usize, Option<i64>),
    spots: Rc<[Spot]>,
    puzzles: Rc<[Puzzle]>,
    /// Those that the player ticked on the official map, or marked here.
    ticked: Rc<HashSet<u64>>,
    likely_opened: Rc<HashSet<u64>>,
    /// How much of this world the player had been through.
    passed: usize,
}

impl Left {
    /// What the player says of a point that the game has not shown.
    fn state(&self, id: u64) -> Option<State> {
        let likely = || self.likely_opened.contains(&id);
        let ticked = self.ticked.contains(&id).then_some(State::Opened);
        ticked.or_else(|| likely().then_some(State::LikelyOpened))
    }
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
    /// Where the map went for the quest chosen.
    aimed: Option<[f32; 2]>,
    /// Whose map it is.
    account: Option<u64>,
    /// As in the settings.
    filters: MapFilters,
    trail: TrailView,
    /// By scene, with the names of the puzzles in this language.
    spots: HashMap<u64, Spots>,
    names: HashMap<u64, Names>,
    lang: Option<Lang>,
    site: Site,
    floors: FloorView,
    routes: RouteView,
    left: Option<Left>,
    player: Option<Glide>,
    pub(super) moves: Moves,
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
            aimed: None,
            account: None,
            filters: MapFilters::default(),
            trail: TrailView::default(),
            spots: HashMap::new(),
            names: HashMap::new(),
            lang: None,
            site: Site::default(),
            floors: FloorView::default(),
            routes: RouteView::default(),
            left: None,
            player: None,
            moves: Moves::default(),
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
        self.floors.leave();
        self.routes.leave();
        self.moves.leave();
    }

    /// The routes of players are listed.
    pub(super) fn players_open(&self) -> bool {
        self.routes.open && self.routes.players.open
    }

    pub(super) fn close_players(&mut self) {
        self.routes.close_players();
    }

    pub(super) fn routes_open(&self) -> bool {
        self.routes.open
    }

    /// Moves the camera there, or puts it there at once.
    fn go(&mut self, to: Camera, length: f32, animated: bool) {
        match self.camera {
            Some(from) if animated => {
                let window = self.bounds.get().size;
                self.moves.fly(from, to, length, window);
            }
            _ => self.moves.land(),
        }
        if self.moves.aim().is_none() {
            self.camera = Some(to);
        }
    }

    /// Back to the player, in whatever world they are.
    fn go_to_player(&mut self, animated: bool) {
        if let Some(map) = self.player.and_then(|p| maps::of(p.to.scene)) {
            self.show(map);
        }
        self.floors.follow();
        self.follow = true;
        if let (Some(camera), Some(centre)) = (self.camera, self.marker()) {
            self.go(Camera { centre, ..camera }, moves::FLIGHT, animated);
        }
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
        let followed = player.filter(|_| self.follow);
        if arrives {
            self.moves.land();
        }
        if let Some(flying) = self.moves.camera(followed) {
            camera = flying;
        } else if let Some(player) = followed {
            camera.centre = player;
        }
        self.camera = Some(camera);
        camera
    }

    /// Whether this chest is among those to show.
    fn shows(&self, kind: ChestKind, state: Option<State>) -> bool {
        shows(&self.filters, kind, state)
    }

    fn shows_challenge(&self, challenge: &Challenge) -> bool {
        shows_challenge(&self.filters, challenge)
    }

    /// Whether this is on in the list.
    fn is_on(&self, toggle: Toggle) -> bool {
        let filters = &self.filters;
        match toggle {
            Toggle::Trail => filters.trail,
            Toggle::Names => filters.names,
            Toggle::Official => self.official().is_some(),
            Toggle::Floor(id) => self.floors.is_on(id),
            Toggle::Group(id) => self.site.unfolded.contains(&id),
            Toggle::Materials(id) => self.is_unfolded(id),
            Toggle::Layer(layer) => match layer {
                Layer::Chests(kind) => filters.shows_kind(kind),
                Layer::Points(id) => filters.shows_point(id),
                Layer::Challenges => filters.challenges,
                Layer::Puzzles => filters.puzzles,
                Layer::Opened => filters.opened,
                Layer::LikelyOpened => filters.likely_opened,
                Layer::Unseen => filters.unseen,
                Layer::ClosedQuests => filters.closed_quests,
            },
        }
    }

    /// The same, little by little when it has just changed.
    fn light(&self, toggle: Toggle) -> Light {
        self.moves.light(toggle, self.is_on(toggle))
    }

    /// What has something to show on the map, for its points to come in once they are known.
    fn layers(&self) -> HashSet<Layer> {
        if self.routes.open {
            return HashSet::new();
        }
        let chests = ChestKind::ALL.into_iter();
        let oculi = ChestKind::OCULI.map(|(item, ..)| ChestKind::Oculus(item));
        let kinds = chests.chain(oculi).map(Layer::Chests);
        let official = [Layer::Puzzles, Layer::Unseen];
        let official = official.into_iter().filter(|_| self.official().is_some());
        let points = self.labels_on().filter(|m| self.has_places(*m));
        let points = points.map(|(_, label)| Layer::Points(label.id));
        kinds
            .chain([Layer::Challenges, Layer::Opened, Layer::LikelyOpened])
            .chain([Layer::ClosedQuests])
            .chain(official)
            .filter(|layer| self.is_on(Toggle::Layer(*layer)))
            .chain(points)
            .collect()
    }

    /// Height of the window, for what unfolds in the list.
    fn room(&self) -> f32 {
        self.bounds.get().size.height.as_f32()
    }

    /// Starts what moves since the last frame.
    fn follow_changes(&mut self, camera: &Camera, animated: bool) {
        let size = self.bounds.get().size;
        let corner = size.width.as_f32().hypot(size.height.as_f32()) / 2.;
        let from = (camera.centre, corner / camera.zoom);
        self.moves.follow(self.layers(), from, animated);
        self.moves.follow_card(self.chosen, animated);
        let route = self.routes.on_display();
        self.moves.follow_route(route, animated);
    }

    /// The filters, with what is still leaving the map.
    fn filters_drawn(&self) -> MapFilters {
        let mut filters = self.filters.clone();
        if self.routes.open {
            let oculi = ChestKind::OCULI.map(|(item, ..)| ChestKind::Oculus(item));
            filters = MapFilters {
                opened: false,
                unseen: false,
                challenges: false,
                puzzles: false,
                trail: false,
                points: BTreeSet::new(),
                gates_off: self.labels_on().map(|(_, label)| label.id).collect(),
                hidden: ChestKind::ALL.into_iter().chain(oculi).collect(),
                mora: false,
                ..filters
            };
        }
        for layer in self.moves.leaving() {
            match layer {
                Layer::Chests(kind) => {
                    if !filters.shows_kind(kind) {
                        filters.turn_kind(kind);
                    }
                }
                Layer::Points(id) => {
                    if !filters.shows_point(id) {
                        filters.turn_point(id);
                    }
                }
                Layer::Challenges => filters.challenges = true,
                Layer::Puzzles => filters.puzzles = true,
                Layer::Opened => filters.opened = true,
                Layer::LikelyOpened => filters.likely_opened = true,
                Layer::Unseen => filters.unseen = true,
                Layer::ClosedQuests => filters.closed_quests = true,
            }
        }
        filters
    }

    /// Spots of the official map that the game has not shown.
    fn left(&mut self, model: &Model) -> Left {
        let Some(Spots::Found(official)) = self.spots.get(&self.map.scene) else {
            self.left = None;
            return Left::default();
        };
        let (chests, challenges) = (&model.world.chests, &model.world.challenges);
        let scene = self.map.scene;
        let imported = model.ticks.of(self.map).map(|ticked| ticked.at);
        let from = (model.uid, scene, chests.len(), challenges.len(), imported);
        let (map, passed) = (self.map, model.passed.count(scene));
        let likely_opened = |spots: &[Spot]| {
            let spots = map.likely_opened(spots, &model.passed);
            Rc::new(spots.map(|s| s.id).collect::<HashSet<u64>>())
        };
        if let Some(left) = self.left.as_ref().filter(|left| left.from == from) {
            if left.passed == passed {
                return left.clone();
            }
            let likely_opened = likely_opened(&left.spots);
            let left = Left {
                likely_opened,
                passed,
                ..left.clone()
            };
            self.left = Some(left.clone());
            return left;
        }
        let spots = self.map.unseen(&official.spots, chests);
        let puzzles = self.map.unmet(&official.puzzles, challenges);
        let ids = spots.iter().map(|s| s.id);
        let ids = ids.chain(puzzles.iter().map(|p| p.id));
        let ticked = ids.filter(|id| model.has_point(self.map, *id)).collect();
        let spots: Rc<[Spot]> = spots.into_iter().copied().collect();
        let left = Left {
            from,
            likely_opened: likely_opened(&spots),
            passed,
            ticked: Rc::new(ticked),
            spots,
            puzzles: puzzles.into_iter().copied().collect(),
        };
        self.left = Some(left.clone());
        left
    }

    /// Everything in sight to draw on the background, the most useful last: on top.
    fn marks(&mut self, model: &Model) -> Vec<Mark> {
        let left = self.left(model);
        let chosen = self.chosen;
        let filters = self.filters_drawn();
        // Thousands of them: only from near.
        let near = self.camera.is_some_and(|c| c.zoom >= PICTURES_FROM);
        let bounds = self.bounds.get();
        // Nothing is known of the window before the first frame.
        let camera = self.camera.filter(|_| bounds.size.width > px(0.));
        let sight = camera.map(|camera| camera.sight(bounds, draw::OUTSIDE));
        let seen = |at: [f32; 2]| {
            sight.is_none_or(|[first, last]| {
                [0, 1]
                    .iter()
                    .all(|i| (first[*i]..=last[*i]).contains(&at[*i]))
            })
        };
        let moves = &self.moves;
        let point = |id, which| chosen == Some(which) || self.floors.shows_point(id);
        let there = |at, which| chosen == Some(which) || self.shows_place(at);
        let opened = |opened: bool| opened.then_some(Layer::Opened);
        let puzzles = left
            .puzzles
            .iter()
            .filter(|p| filters.puzzles && (near || chosen == Some(Chosen::Puzzle(p.id))));
        let puzzles = puzzles.map(|p| (p, left.state(p.id)));
        let puzzles = puzzles.filter(|(_, state)| filters.opened || state.is_none());
        let puzzles = puzzles.filter(|(p, _)| seen(p.at) && point(p.id, Chosen::Puzzle(p.id)));
        let puzzles = puzzles.map(|(p, state)| Mark {
            at: p.at,
            what: What::Puzzle,
            state,
            which: Chosen::Puzzle(p.id),
            chosen: chosen == Some(Chosen::Puzzle(p.id)),
            size: moves.size(&[Some(Layer::Puzzles), opened(state.is_some())], p.at),
        });
        let spots = left.spots.iter().map(|s| (s, left.state(s.id)));
        let spots = spots.filter(|(s, state)| shows(&filters, s.kind, *state));
        let spots = spots.filter(|(s, _)| seen(s.at) && point(s.id, Chosen::Spot(s.id)));
        let spots = spots.map(|(s, state)| Mark {
            at: s.at,
            what: What::Chest(s.kind),
            state,
            which: Chosen::Spot(s.id),
            chosen: chosen == Some(Chosen::Spot(s.id)),
            size: moves.size(&[Some(Layer::Chests(s.kind)), Layer::of(state)], s.at),
        });
        let chests = model.world.chests.iter();
        let chests = chests
            .filter(|c| c.scene == self.map.scene && shows(&filters, c.kind, Some(c.shown())));
        let chests = chests.map(|c| (c, self.map.place(c.at)));
        let chests = chests.filter(|(_, at)| seen(*at));
        let chests = chests.filter(|(c, _)| there(c.at, Chosen::Chest(c.group, c.config)));
        let chests = chests.map(|(c, at)| {
            let state = Some(c.shown());
            let layers = [Some(Layer::Chests(c.kind)), Layer::of(state)];
            Mark {
                at,
                what: What::Chest(c.kind),
                state,
                which: Chosen::Chest(c.group, c.config),
                chosen: chosen == Some(Chosen::Chest(c.group, c.config)),
                size: moves.size(&layers, at),
            }
        });
        let mut marks: Vec<Mark> = puzzles
            .chain(self.places(model, &filters, seen))
            .chain(self.gates(model, &filters, seen))
            .chain(spots)
            .chain(chests)
            .chain(self.challenges(model, &filters, seen))
            .chain(self.quest_mark(model))
            .filter(|mark| mark.size > 0.)
            .collect();
        marks.sort_by_key(|mark| {
            let rank = match (mark.state, &mark.what) {
                (None, What::Gate(..)) => 1,
                (None, What::Place(..)) => 3,
                (None, _) => 0,
                (Some(State::Opened | State::LikelyOpened), _) => 2,
                (Some(_), _) => 4,
            };
            (mark.chosen, rank)
        });
        marks
    }

    fn challenges(
        &self,
        model: &Model,
        filters: &MapFilters,
        seen: impl Fn([f32; 2]) -> bool,
    ) -> Vec<Mark> {
        let chosen = self.chosen;
        let challenges = model.world.challenges.iter();
        let challenges = challenges.filter(|c| c.scene == self.map.scene);
        let challenges = challenges
            .filter(|c| shows_challenge(filters, c))
            .map(|c| (c, self.map.place(c.place())));
        let challenges = challenges.filter(|(_, at)| seen(*at));
        let challenges = challenges.filter(|(c, _)| {
            let which = Chosen::Challenge(c.group, c.config);
            chosen == Some(which) || self.shows_place(c.place())
        });
        let challenges = challenges.map(|(c, at)| {
            let layers = [
                Some(Layer::Challenges),
                (c.progress == Progress::Done).then_some(Layer::Opened),
            ];
            Mark {
                at,
                what: What::Task(c.task),
                state: Some(state_of(c)),
                which: Chosen::Challenge(c.group, c.config),
                chosen: chosen == Some(Chosen::Challenge(c.group, c.config)),
                size: self.moves.size(&layers, at),
            }
        });
        challenges.collect()
    }
}

/// Each apart, for its opacity.
fn plan_layers(scene: &Rc<Scene>) -> Vec<Div> {
    let layers = (0..scene.plans.len()).map(|i| {
        let scene = scene.clone();
        let on = scene.plans[i].on;
        let paint = move |bounds, (), window: &mut Window, _: &mut App| {
            scene.paint_plan(i, bounds, window);
        };
        let canvas = canvas(|_, _, _| (), paint).size_full();
        // It ignores its own opacity.
        div().absolute().size_full().opacity(on).child(canvas)
    });
    layers.collect()
}

fn shows(filters: &MapFilters, kind: ChestKind, state: Option<State>) -> bool {
    let state = match state {
        Some(State::Opened) => filters.opened,
        Some(State::LikelyOpened) => filters.likely_opened,
        Some(_) => true,
        None => filters.unseen,
    };
    state && filters.shows_kind(kind)
}

fn shows_challenge(filters: &MapFilters, challenge: &Challenge) -> bool {
    filters.challenges && (filters.opened || challenge.progress != Progress::Done)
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
        self.ask_names(cx);
        self.ask_places(cx);
        self.map_view.look_at_gates(model);
        self.map_view.aim_at_quest(animated);
        self.look_for_gates(cx);
        self.prepare_route(model, cx);
        let camera = self.map_view.look();
        self.map_view.follow_changes(&camera, animated);
        self.look_at_floors(model, &camera, cx);
        if self.map_view.moves.moving() {
            window.request_animation_frame();
        }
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

    /// A click on something of the list that is on or off.
    fn switch(&mut self, toggle: Toggle, cx: &mut Context<Self>) {
        let animated = self.animated();
        let view = &mut self.map_view;
        view.moves.turn(toggle, !view.is_on(toggle), animated);
        let filters = &mut view.filters;
        match toggle {
            Toggle::Group(id) => return self.unfold_group(id, cx),
            Toggle::Materials(id) => return self.unfold_materials(id, cx),
            // They come by themselves.
            Toggle::Official | Toggle::Floor(_) => return,
            Toggle::Trail => filters.trail ^= true,
            Toggle::Names => filters.names ^= true,
            Toggle::Layer(layer) => match layer {
                Layer::Chests(kind) => filters.turn_kind(kind),
                Layer::Points(id) => {
                    filters.turn_point(id);
                    view.site.forget_failures();
                }
                Layer::Challenges => filters.challenges ^= true,
                Layer::Puzzles => filters.puzzles ^= true,
                // They go with the opened ones, or alone.
                Layer::Opened => {
                    filters.opened ^= true;
                    if filters.likely_opened != filters.opened {
                        filters.likely_opened = filters.opened;
                        view.moves.turn(
                            Toggle::Layer(Layer::LikelyOpened),
                            filters.opened,
                            animated,
                        );
                    }
                }
                Layer::LikelyOpened => filters.likely_opened ^= true,
                Layer::Unseen => filters.unseen ^= true,
                Layer::ClosedQuests => filters.closed_quests ^= true,
            },
        }
        self.keep_filters(cx);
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
            self.map_view.names.clear();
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
                    Ok(spots) => {
                        let animated = this.animated();
                        this.map_view.moves.turn(Toggle::Official, true, animated);
                        Spots::Found(spots.into())
                    }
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Scene {
        let bounds = self.map_view.bounds.get();
        let mut tiles = Vec::new();
        let now = Instant::now();
        // Nothing is known of the window before the first frame.
        if bounds.size.width > px(0.) {
            let level = camera.level(window.scale_factor());
            // Not those that a flight only goes over.
            let end = self.map_view.moves.aim().unwrap_or(camera);
            for level in [camera.map.coarsest, end.level(window.scale_factor())] {
                for tile in end.tiles(level, bounds) {
                    let name = tile.name();
                    self.want(&name, cx);
                    self.map_view.picture(&name, now);
                }
            }
            // The coarser levels are under the others: they show until those are there.
            for under in (level..=camera.map.coarsest).rev() {
                for tile in camera.tiles(under, bounds) {
                    let name = tile.name();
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
        let plans = self.plans(now, cx);
        let shade = self.shade(&plans);
        self.map_view.forget_old_ones(cx);
        let names = self.map_view.names(window);
        let player = self.map_view.on_map();
        Scene {
            names,
            camera,
            scale: window.scale_factor(),
            tiles,
            plans,
            shade,
            icons,
            labels,
            gates: self.map_view.routes.gates.clone(),
            trail,
            route,
            marks,
            chosen: self.map_view.moves.card(),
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
        self.map_view.moves.leave();
    }

    fn map_area(&self, scene: Scene, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let kept = self.map_view.bounds.clone();
        let this = cx.weak_entity();
        let card = self.chosen_card(&scene.camera, scene.scale, model, cx);
        let author = self.map_view.routes.author();
        let rights: SharedString = match &scene.route {
            Some(_) if author.is_some() => {
                self.text().route_rights(author.unwrap_or_default()).into()
            }
            Some(route) if route.official => self.text().routes.rights.into(),
            _ => text.rights.into(),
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
        // Apart, for each to have its opacity.
        let scene = Rc::new(scene);
        let part = |part: fn(&Scene, Bounds<Pixels>, &mut Window, &mut App)| {
            let scene = scene.clone();
            let paint = move |bounds, (), window: &mut Window, cx: &mut App| {
                part(&scene, bounds, window, cx)
            };
            // A canvas ignores its own opacity.
            let canvas = canvas(|_, _, _| (), paint).size_full();
            div().absolute().size_full().child(canvas)
        };
        let trail = self.map_view.light(Toggle::Trail).on;
        // Those of the surface: not over a floor.
        let surface = 1. - scene.shade / floors::SHADE;
        let names = self.map_view.light(Toggle::Names).on * surface;
        let parts = div()
            .absolute()
            .size_full()
            .child(part(Scene::paint_ground))
            .children(plan_layers(&scene))
            .child(part(Scene::paint_trail).opacity(trail))
            .child(part(Scene::paint_marks))
            .child(part(Scene::paint_names).opacity(names))
            .child(part(Scene::paint_route).opacity(self.map_view.moves.path()))
            .child(part(Scene::paint_player));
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
            .child(canvas(measure, |_, (), _, _| ()).absolute().size_full())
            .child(parts)
            .child(self.where_am_i(model, cx))
            .child(self.beta())
            .children(self.floor_list(model, cx))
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
            self.map_view.moves.land();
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
        if let Some((_, at, What::Place(_, 2..))) = chosen {
            let zoom = (camera.zoom * 2.).min(CLOSEST);
            self.map_view.follow = false;
            let to = Camera {
                centre: at,
                zoom,
                ..camera
            };
            let animated = self.animated();
            self.map_view.go(to, moves::FLIGHT, animated);
            return;
        }
        self.map_view.chosen = chosen.map(|(which, ..)| which);
    }

    /// `None`: around the middle, as with the buttons.
    fn zoom_map(&mut self, factor: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let bounds = self.map_view.bounds.get();
        // The player stays in the middle when the map follows them.
        let at = at.filter(|_| !self.map_view.follow || self.map_view.on_map().is_none());
        let animated = self.animated();
        let view = &mut self.map_view;
        let Some(camera) = view.camera else {
            return;
        };
        // From where the last turn of the wheel leads.
        let end = view.moves.aim();
        let mut to = end.unwrap_or(camera);
        to.zoom(factor, at.unwrap_or(bounds.center()), bounds);
        // A touchpad already sends small steps.
        let small = end.is_none() && factor.log2().abs() < SMALL_STEP;
        view.go(to, moves::ZOOM, animated && !small);
        cx.notify();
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
                            let animated = this.animated();
                            this.map_view.go_to_player(animated);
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
            .quiet()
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
                                    this.change_blocks();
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
            Some(_) if self.map_view.on_map().is_some() => {
                let detail = self.floor_name().or(zone);
                (draw::player(), text.here, detail)
            }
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
                        .on_click(|_, _, cx| settings::open_report(cx))
                        .child(text.report),
                ),
        )
    }

    /// Beside the chest that was clicked.
    fn chosen_card(
        &self,
        camera: &Camera,
        scale: f32,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let text = self.text().map;
        let note = self.map_view.note(model);
        let note = note.map(|note| small_text(note).whitespace_normal());
        let mut ticked = None;
        let (at, kind, chest) = match self.map_view.chosen? {
            Chosen::Challenge(group, config) => {
                let mut challenges = model.world.challenges.iter();
                let found = challenges.find(|c| (c.group, c.config) == (group, config))?;
                return self.challenge_card(camera, scale, found, cx);
            }
            Chosen::Chest(group, config) => {
                let mut chests = model.world.chests.iter();
                let chest = chests.find(|c| (c.group, c.config) == (group, config))?;
                (self.map_view.map.place(chest.at), chest.kind, Some(chest))
            }
            Chosen::Puzzle(id) => return self.puzzle_card(model, camera, scale, id, note, cx),
            Chosen::Place(label, id) => {
                return self.place_card(model, camera, scale, label, id, note);
            }
            Chosen::Quest(_) => return self.quest_card(model, camera, scale, note),
            Chosen::Spot(id) => {
                let left = self.map_view.left.as_ref()?;
                let spot = left.spots.iter().find(|s| s.id == id)?;
                ticked = left.state(id);
                (spot.at, spot.kind, None)
            }
        };
        let told = ticked.filter(|state| *state == State::Opened);
        let state = chest.map(|c| c.shown()).or(ticked);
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
            Some(State::LikelyOpened) => Some(text.likely_opened_detail),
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
        let which = self.map_view.chosen?;
        let mark = match chest {
            Some(chest) => {
                let marked = chest.marked.is_some();
                (marked || chest.state != State::Opened).then_some(marked)
            }
            None => self.can_mark(model, which),
        };
        let by_hand = chest.and_then(|c| c.marked).map(|_| self.marked_words());
        let mark = mark.map(|marked| self.mark_button(which, marked, cx));
        let rows = guards.len()
            + usize::from(beside.is_some())
            + note_rows(note.is_some())
            + mark_rows(mark.is_some());
        let body = detail
            .into_iter()
            .chain(told.and_then(|_| self.words_on(model, which)))
            .chain(by_hand)
            .chain(beside)
            .chain(note)
            .chain(guards)
            .chain(facts.map(small_text))
            .chain(mark);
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
        model: &Model,
        camera: &Camera,
        scale: f32,
        id: u64,
        note: Option<Div>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = &self.map_view;
        let left = view.left.as_ref().filter(|_| view.filters.puzzles)?;
        let puzzle = left.puzzles.iter().find(|p| p.id == id)?;
        let state = left.state(id);
        if state.is_some() && !view.filters.opened {
            return None;
        }
        let text = self.text().map;
        let name = view.official()?.name(puzzle).to_owned().into();
        let which = Chosen::Puzzle(id);
        let can_mark = self.can_mark(model, which);
        let ticked = state.and_then(|_| self.words_on(model, which));
        let badge = match state {
            Some(_) if can_mark.is_some() => text.found,
            Some(_) => text.import.ticked,
            None => text.puzzle,
        };
        let mark = can_mark.map(|marked| self.mark_button(which, marked, cx));
        let detail = ticked.unwrap_or_else(|| {
            div()
                .text_color(theme::secondary())
                .child(text.puzzle_detail)
        });
        let facts = self.facts(puzzle.at, None).map(small_text);
        let rows = note_rows(note.is_some()) + mark_rows(mark.is_some());
        let body = std::iter::once(detail).chain(note).chain(facts).chain(mark);
        let head = (name, badge, draw::color(state));
        let place = camera.place(puzzle.at, view.bounds.get(), scale);
        Some(self.card(place, puzzle.at, head, rows, body))
    }

    fn challenge_card(
        &self,
        camera: &Camera,
        scale: f32,
        challenge: &Challenge,
        cx: &mut Context<Self>,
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
        let marked = challenge.marked.is_some();
        let can_mark = marked || challenge.progress != Progress::Done;
        let which = Chosen::Challenge(challenge.group, challenge.config);
        let mark = can_mark.then(|| self.mark_button(which, marked, cx));
        let rows = mark_rows(mark.is_some());
        let body = detail
            .into_iter()
            .chain(marked.then(|| self.marked_words()))
            .chain(facts.map(small_text))
            .chain(mark);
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
            rows,
            body,
        ))
    }

    /// Whether a point of the official map can be marked, and already is. One ticked on the
    /// official map is left alone.
    fn can_mark(&self, model: &Model, which: Chosen) -> Option<bool> {
        let (Chosen::Spot(id) | Chosen::Puzzle(id)) = which else {
            return None;
        };
        let map = self.map_view.map;
        (!model.ticks.has(map, id)).then(|| model.found.has(map, id))
    }

    /// Why a point of the official map shows as found.
    fn words_on(&self, model: &Model, which: Chosen) -> Option<Div> {
        if self.can_mark(model, which) == Some(true) {
            Some(self.marked_words())
        } else {
            self.ticked_words(model)
        }
    }

    fn marked_words(&self) -> Div {
        div()
            .text_color(theme::secondary())
            .child(self.text().map.marked)
    }

    fn mark_button(&self, which: Chosen, marked: bool, cx: &mut Context<Self>) -> Div {
        let text = self.text().map;
        let label = if marked { text.unmark } else { text.mark };
        let button = Button::new("map-mark")
            .framed()
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mark_found(which, !marked);
                cx.notify();
            }));
        div().pt_1().child(button)
    }

    fn mark_found(&mut self, which: Chosen, found: bool) {
        let map = self.map_view.map;
        let mut model = self.engine.model();
        match which {
            Chosen::Chest(group, config) => {
                model.mark_seen(|world| world.mark_chest(group, config, found));
            }
            Chosen::Challenge(group, config) => {
                model.mark_seen(|world| world.mark_challenge(group, config, found));
            }
            Chosen::Spot(id) | Chosen::Puzzle(id) => model.mark_point(map, id, found),
            Chosen::Place(..) | Chosen::Quest(_) => {}
        }
        drop(model);
        self.map_view.left = None;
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
        let shown = self.map_view.moves.card();
        // From the point that was clicked.
        let away = (1. - shown) * if right { -12. } else { 12. };
        floating()
            .opacity(shown)
            .left(x + px(away))
            .top((place.y - px(30.)).clamp(px(0.), lowest))
            .w(px(CARD))
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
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
        let players = routes && self.map_view.routes.players.open && self.has_players();
        let rows = if players && self.settings.images {
            self.player_rows(model, &query, cx)
        } else if routes {
            self.material_rows(model, &query, cx)
        } else if query.is_empty() {
            let mut rows = self.kept_rows(model, cx);
            let site = self.arriving(self.site_rows("", cx));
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
        let blocks = self.blocks();
        let rows = rows.into_iter().enumerate();
        let rows = rows.map(|(i, row)| slide(blocks.step(i), row));
        v_flex()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme::border())
            .child(self.map_tabs(cx))
            .children(routes.then(|| self.makers(cx)).flatten())
            .child(self.search_box())
            .children((!routes).then(|| self.import_row(model, cx)).flatten())
            .children(model.linked().then(|| self.in_game(cx)).flatten())
            .children(self.guide_row(model, cx))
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

    /// The switch of what guides over the game: the chests and the routes. Without the game, it
    /// is only in the settings.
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
            .child(self.chests_switch(cx).alone(text.overlay.chests));
        (overlay::AVAILABLE || self.settings.streaming.on).then_some(row)
    }

    /// What Aaru follows by itself: the chests to take, then the filters.
    fn kept_rows(&self, model: &Model, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text().map;
        let from = self.map_view.on_map().map(|p| spot(&p.to));
        let left = self.map_view.map.to_take(&model.world.chests, from);
        let left = left.into_iter();
        let left = left.filter(|(c, _)| self.map_view.shows(c.kind, Some(c.shown())));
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
        let oculi = self.arriving(oculi.collect());
        if !oculi.is_empty() {
            rows.push(menu_heading(text.oculi).into_any_element());
            rows.extend(oculi);
        }
        rows.extend(self.arriving(self.quest_rows(model, cx)));
        rows.push(menu_heading(text.states).into_any_element());
        rows.extend(self.state_rows(model, cx));
        rows
    }

    /// Rows that come with the official map.
    fn arriving(&self, rows: Vec<AnyElement>) -> Vec<AnyElement> {
        let light = self.map_view.light(Toggle::Official);
        let rows = rows.into_iter().enumerate();
        rows.map(|(i, row)| slide(light.line(i), row).into_any_element())
            .collect()
    }

    fn state_rows(&self, model: &Model, cx: &mut Context<Self>) -> [AnyElement; 6] {
        let text = self.text().map;
        let view = &self.map_view;
        let puzzles = view.left.as_ref().map(|left| {
            let ids = left.puzzles.iter().map(|p| p.id);
            let ticked = ids.filter(|id| left.ticked.contains(id)).count();
            self.found_among(ticked, left.puzzles.len())
        });
        [
            self.filter_row(
                "map-challenges",
                Toggle::Layer(Layer::Challenges),
                menu_icon(draw::icon(Task::Challenge)),
                text.challenges,
                self.challenges_left(model),
                cx,
            ),
            self.filter_row(
                "map-puzzles",
                Toggle::Layer(Layer::Puzzles),
                menu_icon(draw::PUZZLE),
                text.puzzles,
                puzzles,
                cx,
            ),
            self.filter_row(
                "map-opened",
                Toggle::Layer(Layer::Opened),
                dot(draw::color(Some(State::Opened))),
                text.opened,
                None,
                cx,
            ),
            self.filter_row(
                "map-likely-opened",
                Toggle::Layer(Layer::LikelyOpened),
                hollow_dot(draw::color(Some(State::LikelyOpened))),
                text.likely_opened,
                self.likely_opened(model),
                cx,
            ),
            self.filter_row(
                "map-unseen",
                Toggle::Layer(Layer::Unseen),
                dot(draw::color(None)),
                text.unseen,
                None,
                cx,
            ),
            self.filter_row(
                "map-names",
                Toggle::Names,
                menu_icon(IconName::Type),
                text.names,
                None,
                cx,
            ),
        ]
    }

    /// How many there are on this map.
    fn likely_opened(&self, model: &Model) -> Option<String> {
        let view = &self.map_view;
        let chests = model.world.chests.iter();
        let chests = chests.filter(|c| c.scene == view.map.scene);
        let chests = chests.filter(|c| c.shown() == State::LikelyOpened).count();
        let spots = view.left.as_ref().map_or(0, |left| {
            let likely = left.likely_opened.iter();
            likely.filter(|id| !left.ticked.contains(id)).count()
        });
        let all = chests + spots;
        (all > 0).then(|| self.text().number(all as f64))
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
        let opened = seen.clone().filter(|c| c.state == State::Opened).count();
        let left = self.map_view.left.as_ref();
        let spots = left.map_or(&[][..], |left| &left.spots);
        let spots = spots.iter().filter(|s| s.kind == kind);
        let ticked = spots
            .clone()
            .filter(|s| left.is_some_and(|l| l.ticked.contains(&s.id)));
        let found = opened + ticked.count();
        let count = seen.count() + spots.count();
        // Each world has its oculi, and nothing on the official map is an unknown chest.
        if matches!(kind, ChestKind::Other | ChestKind::Oculus(_)) && count == 0 {
            return None;
        }
        Some(self.filter_row(
            format!("map-{kind:?}"),
            Toggle::Layer(Layer::Chests(kind)),
            kind_picture(kind),
            self.kind_name(kind),
            Some(self.found_among(found, count)),
            cx,
        ))
    }

    /// Such as "569 / 1,131", or only the second number when nothing is found.
    fn found_among(&self, found: usize, all: usize) -> String {
        let number = |count: usize| self.text().number(count as f64);
        match found {
            0 => number(all),
            _ => format!("{} / {}", number(found), number(all)),
        }
    }

    fn filter_row(
        &self,
        id: impl Into<SharedString>,
        toggle: Toggle,
        lead: impl IntoElement,
        label: impl Into<SharedString>,
        count: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = self.map_view.light(toggle).on;
        let lead = h_flex().size(px(20.)).justify_center().child(lead);
        let label = label.into();
        // One eye goes away, then the other one comes.
        let (icon, seen) = if on > 0.5 {
            (IconName::Eye, 2. * on - 1.)
        } else {
            (IconName::EyeOff, 1. - 2. * on)
        };
        menu_row(id.into(), label.clone(), lead, false)
            .opacity(0.45 + 0.55 * on)
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(count.map(small_text))
            .child(
                Icon::new(icon)
                    .size(px(14.))
                    .text_color(theme::muted().opacity(0.3 + 0.7 * seen)),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.switch(toggle, cx)))
            .into_any_element()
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
        let (scene, inside) = (chest.scene, chest.at);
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
            let floor = aaru_core::map::floors::at(scene, inside, None);
            this.map_view.floors.open(floor);
            if let Some(camera) = this.map_view.camera {
                let to = Camera {
                    centre: at,
                    zoom: camera.zoom.max(AROUND),
                    ..camera
                };
                let animated = this.animated();
                this.map_view.go(to, moves::FLIGHT, animated);
            }
            cx.notify();
        }))
    }
}

/// Over the map.
/// The same for the button that marks a point.
fn mark_rows(some: bool) -> usize {
    if some { 2 } else { 0 }
}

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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aaru_core::map::MAPS;
    use aaru_core::map::world::Player;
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
