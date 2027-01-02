//! What the page remembers, and what it shows of the points.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};

use aaru_core::lang::Lang;
use aaru_core::map as maps;
use aaru_core::map::world::{Challenge, Player, Progress, State};
use aaru_core::map::{Kind as ChestKind, MAPS, Map, Place, Puzzle, Spot};

use super::camera::{Camera, farthest};
use super::draw::{Mark, Picture, Scene, What};
use super::floors::FloorView;
use super::moves::{Layer, Light, Moves, Toggle};
use super::names::Names;
use super::routes::RouteView;
use super::side::Sought;
use super::site::{Site, piles};
use super::trail::TrailView;
use super::{AROUND, Chosen, PICTURES_FROM, Spots, draw, moves};
use crate::glide::Glide;
use crate::settings::MapFilters;
use crate::view::*;

/// A challenge won is like a chest opened: nothing is left to do there.
pub(super) fn state_of(challenge: &Challenge) -> State {
    match challenge.progress {
        Progress::Done => State::Opened,
        Progress::ToDo | Progress::Running => State::Ready,
    }
}

/// What the official map has besides what the game has shown.
#[derive(Clone, Default)]
pub(super) struct Left {
    /// Account, world, number of chests and challenges known, and last import.
    pub(super) from: (Option<u64>, u64, usize, usize, Option<i64>),
    pub(super) spots: Rc<[Spot]>,
    pub(super) puzzles: Rc<[Puzzle]>,
    /// By kind: how many are found, and how many there are.
    pub(super) puzzle_counts: Rc<HashMap<u64, [usize; 2]>>,
    pub(super) ticked: Rc<HashSet<u64>>,
    pub(super) likely_opened: Rc<HashSet<u64>>,
    /// How much of this world the player had been through.
    pub(super) passed: usize,
}

impl Left {
    /// What the player says of a point that the game has not shown.
    pub(super) fn state(&self, id: u64) -> Option<State> {
        let likely = || self.likely_opened.contains(&id);
        let ticked = self.ticked.contains(&id).then_some(State::Opened);
        ticked.or_else(|| likely().then_some(State::LikelyOpened))
    }
}

/// An image of the map, painted without an element of GPUI: `crate::pictures` does not know it.
pub(super) struct Decoded {
    /// `None` while it is being decoded.
    pub(super) picture: Option<Picture>,
    pub(super) used: Instant,
}

/// Also leaves the memory of the graphics card.
pub(super) fn forget(decoded: Decoded, cx: &mut App) {
    if let Some(picture) = decoded.picture {
        cx.drop_image(picture, None);
    }
}

pub(in crate::view) struct MapView {
    pub(super) map: &'static Map,
    pub(super) scene: Option<u64>,
    pub(super) camera: Option<Camera>,
    /// The camera has already gone to the player once.
    pub(super) found: bool,
    pub(super) follow: bool,
    /// Where the mouse was last, and how far it went since it was pressed.
    pub(super) drag: Option<(Point<Pixels>, f32)>,
    pub(super) bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(super) chosen: Option<Chosen>,
    /// The only things on the map, and how many, after a click on their yellow number.
    pub(super) only: Option<(Sought, usize)>,
    /// The kinds that the player added to it, in order.
    pub(super) more: Vec<Layer>,
    pub(super) aimed: Option<[f32; 2]>,
    /// Whose map it is.
    pub(super) account: Option<u64>,
    /// As in the settings.
    pub(super) filters: MapFilters,
    pub(super) trail: TrailView,
    /// By scene, with the names of the puzzles in this language.
    pub(super) spots: HashMap<u64, Spots>,
    pub(super) names: HashMap<u64, Names>,
    pub(super) lang: Option<Lang>,
    pub(super) site: Site,
    pub(super) floors: FloorView,
    pub(super) routes: RouteView,
    pub(super) left: Option<Left>,
    pub(super) player: Option<Glide>,
    pub(in crate::view) moves: Moves,
    /// By name.
    pub(super) pictures: HashMap<String, Decoded>,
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
            only: None,
            more: Vec::new(),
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
    pub(in crate::view) fn new(filters: MapFilters) -> Self {
        Self {
            filters,
            ..Self::default()
        }
    }

    pub(super) fn picture(&mut self, name: &str, now: Instant) -> Option<Picture> {
        let decoded = self.pictures.get_mut(name)?;
        decoded.used = now;
        decoded.picture.clone()
    }

    /// Forgets the images not shown for the longest time.
    pub(super) fn forget_old_ones(&mut self, cx: &mut App) {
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
    pub(in crate::view) fn is_behind(&self, player: Option<Player>) -> bool {
        self.player.map(|glide| glide.to) != player
    }

    pub(super) fn show(&mut self, map: &'static Map) {
        if self.map == map {
            return;
        }
        self.map = map;
        self.camera = None;
        self.found = false;
        self.chosen = None;
        self.only = None;
        self.left = None;
        self.floors.leave();
        self.routes.leave();
        self.moves.leave();
    }

    pub(in crate::view) fn players_open(&self) -> bool {
        self.routes.open && self.routes.players.open
    }

    pub(in crate::view) fn close_players(&mut self) {
        self.routes.close_players();
    }

    pub(in crate::view) fn routes_open(&self) -> bool {
        self.routes.open
    }

    /// Moves the camera there, or puts it there at once.
    pub(super) fn go(&mut self, to: Camera, length: f32, animated: bool) {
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

    pub(super) fn go_to_player(&mut self, animated: bool) {
        if let Some(map) = self.player.and_then(|p| maps::of(p.to.scene)) {
            self.show(map);
        }
        self.floors.follow();
        self.follow = true;
        if let (Some(camera), Some(centre)) = (self.camera, self.marker()) {
            self.go(Camera { centre, ..camera }, moves::FLIGHT, animated);
        }
    }

    pub(super) fn follow_player(&mut self, player: Option<Player>, animated: bool) {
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

    pub(super) fn on_map(&self) -> Option<&Glide> {
        self.player
            .as_ref()
            .filter(|p| p.to.scene == self.map.scene)
    }

    pub(super) fn marker(&self) -> Option<[f32; 2]> {
        self.on_map().map(|p| self.map.place(p.at()))
    }

    pub(super) fn look(&mut self) -> Camera {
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

    pub(super) fn shows(&self, kind: ChestKind, state: Option<State>) -> bool {
        shows(&self.filters_drawn(), kind, state)
    }

    pub(super) fn shows_challenge(&self, challenge: &Challenge) -> bool {
        shows_challenge(&self.filters_drawn(), challenge)
    }

    pub(super) fn is_on(&self, toggle: Toggle) -> bool {
        let filters = &self.filters;
        match toggle {
            Toggle::Puzzles => self.puzzles_on() > 0,
            Toggle::Points(group) => {
                let labels = self.labels_of(group);
                labels.iter().any(|label| filters.shows_point(*label))
            }
            Toggle::Trail => filters.trail,
            Toggle::Official => self.official().is_some(),
            Toggle::Floor(id) => self.floors.is_on(id),
            Toggle::Group(id) => self.site.unfolded.contains(&id),
            Toggle::Materials(id) => self.is_unfolded(id),
            Toggle::Layer(layer) => match layer {
                Layer::Chests(kind) => filters.shows_kind(kind),
                Layer::Points(id) => filters.shows_point(id),
                Layer::Puzzle(kind) => filters.shows_puzzle(kind),
                Layer::Opened => filters.opened,
                Layer::LikelyOpened => filters.likely_opened,
                Layer::Unseen => filters.unseen,
                Layer::ClosedQuests => filters.closed_quests,
            },
        }
    }

    /// On the map. While a yellow number is on, only the kinds added to it are there whole.
    pub(super) fn is_shown(&self, toggle: Toggle) -> bool {
        if self.only.is_none() {
            return self.is_on(toggle);
        }
        let mut more = self.more.iter();
        match toggle {
            Toggle::Layer(Layer::Opened | Layer::LikelyOpened | Layer::Unseen) | Toggle::Trail => {
                false
            }
            Toggle::Layer(Layer::ClosedQuests) => self.is_on(toggle),
            Toggle::Layer(layer) => self.more.contains(&layer),
            Toggle::Puzzles => more.any(|layer| matches!(layer, Layer::Puzzle(_))),
            Toggle::Points(group) => {
                let labels = self.labels_of(group);
                more.any(|layer| matches!(layer, Layer::Points(id) if labels.contains(id)))
            }
            _ => self.is_on(toggle),
        }
    }

    /// What a click adds to a yellow number, or takes away. `None` for what goes with no kind.
    pub(super) fn kinds_of(&self, toggle: Toggle) -> Option<Vec<Layer>> {
        match toggle {
            Toggle::Layer(layer @ (Layer::Chests(_) | Layer::Points(_) | Layer::Puzzle(_))) => {
                Some(vec![layer])
            }
            Toggle::Puzzles => {
                let kinds = self.puzzle_kinds().iter();
                Some(kinds.map(|kind| Layer::Puzzle(kind.id)).collect())
            }
            Toggle::Points(group) => {
                let filters = &self.filters;
                let chosen =
                    |id: &u64| filters.shows_point(*id) || filters.points_aside.contains(id);
                let labels = self.labels_of(group).into_iter().filter(chosen);
                Some(labels.map(Layer::Points).collect())
            }
            _ => None,
        }
    }

    /// Without touching the settings.
    pub(super) fn turn_more(&mut self, toggle: Toggle, kinds: &[Layer], animated: bool) {
        let on = !self.is_shown(toggle);
        self.moves.turn(toggle, on, animated);
        self.more.retain(|layer| !kinds.contains(layer));
        if on {
            self.more.extend(kinds);
        }
        self.site.forget_failures();
    }

    pub(super) fn light(&self, toggle: Toggle) -> Light {
        self.moves.light(toggle, self.is_shown(toggle))
    }

    /// What has something to show on the map, for its points to come in once they are known.
    pub(super) fn layers(&self) -> HashSet<Layer> {
        if self.routes.open {
            return HashSet::new();
        }
        let chests = ChestKind::ALL.into_iter();
        let oculi = ChestKind::OCULI.map(|(item, ..)| ChestKind::Oculus(item));
        let kinds = chests.chain(oculi).map(Layer::Chests);
        let official = self.official().map(|_| Layer::Unseen);
        let puzzles = self
            .puzzle_kinds()
            .iter()
            .map(|kind| Layer::Puzzle(kind.id));
        let official = official.into_iter().chain(puzzles);
        let points = self.labels_on().filter(|m| self.has_places(*m));
        let points = points.map(|(_, label)| Layer::Points(label.id));
        kinds
            .chain([Layer::Opened, Layer::LikelyOpened])
            .chain([Layer::ClosedQuests])
            .chain(official)
            .filter(|layer| self.is_on(Toggle::Layer(*layer)))
            .chain(points)
            .collect()
    }

    pub(super) fn room(&self) -> f32 {
        self.bounds.get().size.height.as_f32()
    }

    /// Starts what moves since the last frame.
    pub(super) fn follow_changes(&mut self, camera: &Camera, animated: bool) {
        let size = self.bounds.get().size;
        let corner = size.width.as_f32().hypot(size.height.as_f32()) / 2.;
        let from = (camera.centre, corner / camera.zoom);
        self.moves.follow(self.layers(), from, animated);
        self.moves.follow_card(self.chosen, animated);
        let route = self.routes.on_display();
        self.moves.follow_route(route, animated);
    }

    /// Those of the player, or what a yellow number leaves and the kinds added to it.
    pub(super) fn filters_wanted(&self) -> MapFilters {
        let Some((only, _)) = self.only else {
            return self.filters.clone();
        };
        let mut filters = MapFilters {
            gates_off: self.gate_labels(),
            ..only.filters(self.filters.clone())
        };
        for layer in &self.more {
            match layer {
                Layer::Chests(kind) => filters.add_kind(*kind),
                Layer::Points(id) => filters.add_point(*id),
                Layer::Puzzle(kind) => filters.add_puzzle(*kind),
                _ => {}
            }
        }
        filters
    }

    /// All the kinds of teleport points, on or not.
    fn gate_labels(&self) -> BTreeSet<u64> {
        let on = self.labels_on().map(|(_, label)| label.id);
        on.chain(self.filters.gates_off.iter().copied()).collect()
    }

    pub(super) fn filters_drawn(&self) -> MapFilters {
        let mut filters = self.filters_wanted();
        if self.routes.open {
            let oculi = ChestKind::OCULI.map(|(item, ..)| ChestKind::Oculus(item));
            filters = MapFilters {
                opened: false,
                unseen: false,
                puzzles: false,
                puzzles_apart: BTreeSet::new(),
                trail: false,
                points: BTreeSet::new(),
                gates_off: self.gate_labels(),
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
                Layer::Puzzle(kind) => {
                    if !filters.shows_puzzle(kind) {
                        filters.turn_puzzle(kind);
                    }
                }
                Layer::Opened => filters.opened = true,
                Layer::LikelyOpened => filters.likely_opened = true,
                Layer::Unseen => filters.unseen = true,
                Layer::ClosedQuests => filters.closed_quests = true,
            }
        }
        filters
    }

    /// Spots of the official map that the game has not shown.
    pub(super) fn left(&mut self, model: &Model) -> Left {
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
            let spots = map.likely_opened(spots, &official.puzzles, chests, &model.passed);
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
        let ticked: HashSet<u64> = ids.filter(|id| model.has_point(self.map, *id)).collect();
        let mut puzzle_counts: HashMap<u64, [usize; 2]> = HashMap::new();
        for puzzle in &puzzles {
            let [found, all] = puzzle_counts.entry(puzzle.label).or_default();
            *found += usize::from(ticked.contains(&puzzle.id));
            *all += 1;
        }
        let spots: Rc<[Spot]> = spots.into_iter().copied().collect();
        let left = Left {
            from,
            likely_opened: likely_opened(&spots),
            passed,
            ticked: Rc::new(ticked),
            puzzle_counts: Rc::new(puzzle_counts),
            spots,
            puzzles: puzzles.into_iter().copied().collect(),
        };
        self.left = Some(left.clone());
        left
    }

    /// Everything in sight to draw on the background, the most useful last: on top.
    pub(super) fn marks(&mut self, model: &Model) -> Vec<Mark> {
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
            layers: self.floors.of_point(s.id).map(|f| self.floors.shows(f)),
            beaten: false,
        });
        let chests = model.world.chests.iter();
        let chests = chests
            .filter(|c| c.scene == self.map.scene && shows(&filters, c.kind, Some(c.shown())));
        let chests = chests.map(|c| (c, self.map.place(c.at)));
        // Those left to take make piles, the same ones when the map moves.
        let chests = chests.filter(|(c, at)| !c.shown().is_opened() || seen(*at));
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
                layers: seen(at).then(|| self.layers_at(c.at)).flatten(),
                beaten: false,
            }
        });
        let zoom = self.camera.map_or(1., |camera| camera.zoom);
        let shown = chests.chain(self.challenges(model, &filters, seen));
        let left_to_take = pile_up(shown.filter(|mark| mark.size > 0.).collect(), zoom);
        let left_to_take = left_to_take.into_iter().filter(|mark| seen(mark.at));
        let mut marks: Vec<Mark> = self
            .puzzles(&left, &filters, near, seen)
            .into_iter()
            .chain(self.places(model, &filters, seen))
            .chain(self.gates(model, &filters, seen))
            .chain(spots)
            .chain(left_to_take)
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

    pub(super) fn challenges(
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
        let challenges = challenges.filter(|(c, at)| c.progress != Progress::Done || seen(*at));
        let challenges = challenges.filter(|(c, _)| {
            let which = Chosen::Challenge(c.group, c.config);
            chosen == Some(which) || self.shows_place(c.place())
        });
        let challenges = challenges.map(|(c, at)| {
            let layers = [
                Some(Layer::Puzzle(c.task.label())),
                (c.progress == Progress::Done).then_some(Layer::Opened),
            ];
            Mark {
                at,
                what: What::Task(c.task),
                state: Some(state_of(c)),
                which: Chosen::Challenge(c.group, c.config),
                chosen: chosen == Some(Chosen::Challenge(c.group, c.config)),
                size: self.moves.size(&layers, at),
                layers: seen(at).then(|| self.layers_at(c.place())).flatten(),
                beaten: false,
            }
        });
        challenges.collect()
    }
}

/// One mark for those left to take that would cover each other.
fn pile_up(marks: Vec<Mark>, zoom: f32) -> Vec<Mark> {
    let (left, mut all): (Vec<_>, Vec<_>) = marks
        .into_iter()
        .partition(|mark| mark.is_to_take() && !mark.chosen);
    let places = left.iter().enumerate();
    let places = places.map(|(i, mark)| Place {
        id: i as u64,
        at: mark.at,
        floor: 0,
    });
    let places: Vec<_> = places.collect();
    let mut left: Vec<_> = left.into_iter().map(Some).collect();
    for (at, ids) in piles(&places.iter().collect::<Vec<_>>(), zoom) {
        let same = ids.iter().filter_map(|i| left[*i as usize].take());
        let same: Vec<_> = same.collect();
        if same.len() < 2 {
            all.extend(same);
            continue;
        }
        let kind = |mark: &Mark| match mark.what {
            What::Chest(kind) => Some(Layer::Chests(kind)),
            What::Task(task) => Some(Layer::Puzzle(task.label())),
            _ => None,
        };
        let first = kind(&same[0]);
        all.push(Mark {
            at,
            what: What::Pile(
                first.filter(|_| same.iter().all(|m| kind(m) == first)),
                same.len(),
            ),
            state: Some(State::Ready),
            which: same[0].which,
            chosen: false,
            beaten: false,
            size: same.iter().map(|m| m.size).fold(0., f32::max),
            layers: same[0]
                .layers
                .filter(|_| same.iter().all(|m| m.layers == same[0].layers)),
        });
    }
    all
}

pub(super) fn plan_layers(scene: &Rc<Scene>) -> Vec<Div> {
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

pub(super) fn shows(filters: &MapFilters, kind: ChestKind, state: Option<State>) -> bool {
    if filters.whole.0.contains(&kind) {
        return true;
    }
    let state = match state {
        Some(State::Opened) => filters.opened,
        Some(State::LikelyOpened) => filters.likely_opened,
        Some(_) => true,
        None => filters.unseen,
    };
    state && filters.shows_kind(kind)
}

pub(super) fn shows_challenge(filters: &MapFilters, challenge: &Challenge) -> bool {
    let wanted = filters.shows_puzzle(challenge.task.label());
    let found = filters.shows_found(challenge.task.label());
    wanted && (found || challenge.progress != Progress::Done)
}

#[cfg(test)]
mod tests {
    use super::{ChestKind, Chosen, Layer, Mark, State, What, pile_up};

    #[test]
    fn what_is_left_to_take_makes_piles_from_afar() {
        let mark = |x: f32, kind, state, chosen| Mark {
            at: [x, 10.],
            what: What::Chest(kind),
            state: Some(state),
            which: Chosen::Chest(x as u64, 1),
            chosen,
            size: 1.,
            layers: None,
            beaten: false,
        };
        let marks = || {
            vec![
                mark(10., ChestKind::Common, State::Ready, false),
                mark(12., ChestKind::Common, State::Locked, false),
                mark(14., ChestKind::Common, State::Opened, false),
                mark(16., ChestKind::Common, State::Ready, true),
                mark(5000., ChestKind::Common, State::Ready, false),
                mark(5002., ChestKind::Precious, State::Ready, false),
                mark(9000., ChestKind::Precious, State::Ready, false),
            ]
        };
        let piles = |zoom| {
            let marks = pile_up(marks(), zoom).into_iter();
            let piles = marks.filter_map(|mark| match mark.what {
                What::Pile(kind, count) => Some((kind, count)),
                _ => None,
            });
            piles.collect::<Vec<_>>()
        };
        let common = Some(Layer::Chests(ChestKind::Common));
        assert_eq!(piles(0.1), [(common, 2), (None, 2)]);
        assert_eq!(pile_up(marks(), 0.1).len(), 5);
        assert_eq!(piles(1.), []);
        assert_eq!(pile_up(marks(), 1.).len(), 7);
    }
}
