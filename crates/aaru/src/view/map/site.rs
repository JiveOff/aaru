//! Everything else that the official map has, by group: off until the player turns it on.

use aaru_core::account::achievements::TABLE;
use aaru_core::account::quests::{self, LABEL};
use aaru_core::map::camps;
use aaru_core::map::routes::{Gate, Kind as GateKind};
use aaru_core::map::wanderer::{self, Spot};
use aaru_core::map::world::Progress;
use aaru_core::map::{Group, Label, Official, PUZZLES, Place, Puzzle};

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use moves::unfold;
use side::{Sought, eye};
use state::Left;

/// Squares side by side in the list.
const ACROSS: usize = 3;
/// Kinds of puzzles always in sight.
const FIRST: usize = 5 * ACROSS;
const TILE_WIDTH: f32 = 74.;
const TILE_HEIGHT: f32 = 68.;
const GAP: f32 = 6.;
const PICTURE: f32 = 26.;
/// Side of the squares whose points make a pile, in pixels of the screen, at least.
const PILE: f32 = 48.;
/// From this zoom, no more piles.
const APART: f32 = 1.;
/// The same for the teleport points: from afar, one for each square of this side at least.
const GATE: f32 = 18.;
const GATES_APART: f32 = 0.5;

enum Places {
    Asked,
    /// Asked again when a kind of the group is clicked, or when the page is opened.
    Failed,
    /// By kind.
    Found(HashMap<u64, Vec<Place>>),
}

#[derive(Default)]
pub(super) struct Site {
    pub(super) unfolded: HashSet<u64>,
    /// By kind of puzzle: what the game has shown, left to do.
    tasks: HashMap<u64, usize>,
    /// By scene and group.
    places: HashMap<(u64, u64), Places>,
    /// Where one can teleport to, by scene.
    gates: HashMap<u64, Vec<Gate>>,
    /// The special kinds of teleport points that the player has something of here.
    special: BTreeSet<u64>,
    /// What players gave about the points chosen so far, in this language. Empty until it
    /// is there.
    pub(super) notes: HashMap<u64, maps::Note>,
}

impl Site {
    pub(super) fn special(&self) -> impl Iterator<Item = u64> {
        self.special.iter().copied()
    }

    /// Whether the list can name this kind: not a place that the player has yet to discover.
    fn can_tell(&self, label: u64) -> bool {
        let special = GateKind::of_label(label).is_some_and(GateKind::is_special);
        !special || self.special.contains(&label)
    }

    pub(super) fn forget_failures(&mut self) {
        self.places
            .retain(|_, places| !matches!(places, Places::Failed));
    }
}

impl MapView {
    pub(super) fn look_at_gates(&mut self, model: &Model) {
        let scene = self.map.scene;
        let unlocked = model.account.unlocked(scene);
        let gates = self.site.gates.get(&scene).into_iter().flatten();
        let special = gates.filter(|gate| gate.is_known(unlocked));
        let special = special.filter_map(|gate| match gate.kind {
            GateKind::Special(label) => Some(label),
            _ => None,
        });
        self.site.special = special.collect();
    }

    pub(super) fn official(&self) -> Option<&Official> {
        match self.spots.get(&self.map.scene) {
            Some(Spots::Found(official)) => Some(official),
            _ => None,
        }
    }

    fn groups(&self) -> &[Group] {
        self.official().map_or(&[], |official| &official.groups)
    }

    pub(super) fn labels_on(&self) -> impl Iterator<Item = (u64, &Label)> {
        self.labels_among(&self.filters)
    }

    pub(super) fn puzzle_kinds(&self) -> &[Label] {
        self.official()
            .map_or(&[], |official| &official.puzzle_kinds)
    }

    /// How many kinds of puzzles show, among those of this map.
    pub(super) fn puzzles_on(&self) -> usize {
        let kinds = self.puzzle_kinds();
        if kinds.is_empty() {
            return usize::from(self.filters.puzzles);
        }
        let on = kinds.iter().filter(|k| self.filters.shows_puzzle(k.id));
        on.count()
    }

    /// Challenges and Seelies that the game has shown here, not done yet.
    pub(super) fn count_tasks(&mut self, model: &Model) {
        let left = model.world.challenges.iter();
        let left = left.filter(|c| c.scene == self.map.scene && c.progress != Progress::Done);
        self.site.tasks.clear();
        for challenge in left {
            *self.site.tasks.entry(challenge.task.label()).or_default() += 1;
        }
    }

    pub(super) fn turn_puzzles(&mut self, animated: bool) {
        let before = self.filters.clone();
        self.filters.turn_puzzles(self.puzzles_on() == 0);
        let kinds = self.puzzle_kinds().iter().map(|kind| kind.id);
        let kinds = kinds.map(|id| (id, self.filters.shows_puzzle(id)));
        let changed = kinds.filter(|(id, on)| before.shows_puzzle(*id) != *on);
        for (id, on) in changed.collect::<Vec<_>>() {
            let toggle = Toggle::Layer(Layer::Puzzle(id));
            self.moves.turn(toggle, on, animated);
        }
    }

    /// Those that go with the eye of their group: the World Quests have their own.
    pub(super) fn labels_of(&self, group: u64) -> Vec<u64> {
        let groups = self.groups().iter().filter(|known| known.id == group);
        let labels = groups.flat_map(|group| &group.labels).map(|l| l.id);
        labels.filter(|id| *id != LABEL).collect()
    }

    pub(super) fn turn_points(&mut self, group: u64, animated: bool) {
        let labels = self.labels_of(group);
        let before = self.filters.clone();
        self.filters.turn_points(&labels);
        for id in labels {
            let on = self.filters.shows_point(id);
            if before.shows_point(id) != on {
                let toggle = Toggle::Layer(Layer::Points(id));
                self.moves.turn(toggle, on, animated);
            }
        }
        self.site.forget_failures();
    }

    /// After a click on a kind: what its group had hidden does not come back over it.
    pub(super) fn choose_again(&mut self, label: u64) {
        if let Some((group, _)) = self.label(label) {
            let labels = self.labels_of(group);
            self.filters.forget_aside(&labels);
        }
    }

    pub(super) fn label(&self, id: u64) -> Option<(u64, &Label)> {
        let mut groups = self.groups().iter();
        groups.find_map(|group| {
            let label = group.labels.iter().find(|label| label.id == id)?;
            Some((group.id, label))
        })
    }

    pub(super) fn labels_among(&self, filters: &MapFilters) -> impl Iterator<Item = (u64, &Label)> {
        let groups = self.groups().iter();
        let labels = groups.flat_map(|group| group.labels.iter().map(|label| (group.id, label)));
        labels.filter(move |(_, label)| filters.shows_point(label.id))
    }

    pub(super) fn found(&self, group: u64, label: u64) -> &[Place] {
        match self.site.places.get(&(self.map.scene, group)) {
            Some(Places::Found(places)) => places.get(&label).map_or(&[], Vec::as_slice),
            _ => &[],
        }
    }

    pub(super) fn has_failed(&self, group: u64) -> bool {
        let places = self.site.places.get(&(self.map.scene, group));
        matches!(places, Some(Places::Failed))
    }

    /// What the official map has beside a chest that something unknown locks, or gave: a chest
    /// that is earned is on that map as its puzzle as often as a chest (1,270 and 1,608 of those of
    /// the old scene scripts, 25 m around). Beside another one, a puzzle gives another chest: seen
    /// on 2026-12-29 with a Mora chest.
    pub(super) fn beside(&self, chest: &Chest) -> Option<&Puzzle> {
        let hidden = chest.state == State::Locked || chest.is_earned();
        let unknown = hidden && !chest.is_explained();
        self.official().filter(|_| unknown)?.beside(self.map, chest)
    }

    /// The point of the site that tells the most about what is chosen.
    fn point(&self, model: &Model) -> Option<u64> {
        match self.chosen? {
            Chosen::Spot(id) | Chosen::Puzzle(id) | Chosen::Place(_, id) => {
                Gate::endgame_number(id).is_none().then_some(id)
            }
            Chosen::Quest(_) => self.quest_point(),
            Chosen::Challenge(..) => None,
            Chosen::Chest(group, config) => {
                let mut chests = model.world.chests.iter();
                let chest = chests.find(|c| (c.group, c.config) == (group, config))?;
                let spot = || Some(self.official()?.spot(self.map, chest)?.id);
                self.beside(chest).map(|p| p.id).or_else(spot)
            }
        }
    }

    pub(super) fn note(&self, model: &Model) -> Option<&maps::Note> {
        self.site.notes.get(&self.point(model)?)
    }

    /// The game says that its quests are finished, or the player ticked it.
    pub(super) fn is_done(&self, model: &Model, id: u64) -> bool {
        quests::is_done(id, &model.account.quests) || model.ticks.has(self.map, id)
    }

    /// Whether all of these are under the ground, then whether their floor is the one shown.
    fn layers_of(&self, ids: &[u64]) -> Option<bool> {
        let floors = ids.iter().map(|id| self.floors.of_point(*id));
        let floors: Option<Vec<_>> = floors.collect();
        Some(floors?.iter().all(|floor| self.floors.shows(*floor)))
    }

    /// The points of this kind whose enemies are not back, with when they should be.
    fn beaten(&self, model: &Model, group: u64, label: u64) -> HashMap<u64, i64> {
        if !camps::is_followed(label) {
            return HashMap::new();
        }
        let clock = model.clock(Local::now().timestamp_millis());
        let points = model
            .camps
            .points(self.map, label, self.found(group, label), clock);
        points.into_iter().collect()
    }

    /// What is known of the places of the Unusual Hilichurl.
    fn wandering(&self, model: &Model, group: u64, label: u64) -> HashMap<u64, Spot> {
        if label != wanderer::LABEL {
            return HashMap::new();
        }
        let now = Local::now().timestamp_millis();
        let places = self.found(group, label);
        let spots = model.wanderer.spots(self.map, places, now);
        spots.into_iter().collect()
    }

    /// The points of the kinds turned on. From afar, those of a kind that are close to each
    /// other make a pile.
    pub(super) fn places(
        &self,
        model: &Model,
        filters: &MapFilters,
        seen: impl Fn([f32; 2]) -> bool + Copy,
    ) -> impl Iterator<Item = Mark> {
        let zoom = self.camera.map_or(1., |camera| camera.zoom);
        let labels = self.labels_among(filters);
        let labels = labels.filter(|(_, label)| GateKind::of_label(label.id).is_none());
        let own = self.point_of_start().map(|(id, _)| id);
        labels.flat_map(move |(group, label)| {
            let is_chosen = |id| self.chosen == Some(Chosen::Place(label.id, id));
            let is_ticked = |p: &&Place| self.is_done(model, p.id);
            let places = self.found(group, label.id).iter();
            let places = places.filter(move |p| is_chosen(p.id) || self.floors.shows_point(p.id));
            // Drawn on its own.
            let places = places.filter(move |place| Some(place.id) != own);
            let (ticked, places): (Vec<&Place>, Vec<&Place>) = places.partition(is_ticked);
            let ticked = if filters.shows_found(label.id) {
                ticked
            } else {
                Vec::new()
            };
            let is_open = |p: &&Place| label.id == LABEL && quests::is_open(p.id, &model.account);
            let (open, places): (Vec<&Place>, Vec<&Place>) = places.into_iter().partition(is_open);
            let is_quest = label.id == LABEL;
            let closed = (is_quest && !filters.closed_quests).then(Vec::new);
            let places = closed.unwrap_or(places);
            let beaten = self.beaten(model, group, label.id);
            let (beaten, places): (Vec<&Place>, Vec<&Place>) =
                places.into_iter().partition(|p| beaten.contains_key(&p.id));
            let spots = self.wandering(model, group, label.id);
            let (known, places): (Vec<&Place>, Vec<&Place>) =
                places.into_iter().partition(|p| spots.contains_key(&p.id));
            let is_here = |p: &&Place| matches!(spots[&p.id], Spot::Here(_));
            let (here, empty): (Vec<&Place>, Vec<&Place>) = known.into_iter().partition(is_here);
            let all = [
                (places, None, false),
                (beaten, None, true),
                (empty, None, true),
                (here, Some(State::Ready), false),
                (open, Some(State::Ready), false),
                (ticked, Some(State::Opened), false),
            ];
            let all = all.into_iter();
            let all = all.flat_map(move |(places, state, beaten)| {
                let (chosen, places): (Vec<&Place>, Vec<&Place>) =
                    places.into_iter().partition(|p| is_chosen(p.id));
                let piles = piles(&places, zoom).into_iter();
                let chosen = chosen.into_iter().map(|p| (p.at, vec![p.id]));
                let all: Vec<_> = piles.chain(chosen).collect();
                all.into_iter()
                    .map(move |(at, ids)| (at, ids, state, beaten))
            });
            let all = all.filter(move |(at, ..)| seen(*at));
            all.map(move |(at, ids, state, beaten)| {
                let which = Chosen::Place(label.id, ids[0]);
                let of_state = match state {
                    Some(State::Opened) => Some(Layer::Opened),
                    None if label.id == LABEL => Some(Layer::ClosedQuests),
                    _ => None,
                };
                let layers = [Some(Layer::Points(label.id)), of_state];
                Mark {
                    at,
                    what: What::Place(label.id, ids.len()),
                    state,
                    which,
                    chosen: is_chosen(ids[0]),
                    size: self.moves.size(&layers, at),
                    layers: self.layers_of(&ids),
                    beaten,
                }
            })
        })
    }

    /// Thousands of them: only from `near`, but for the kinds picked one by one, which make piles.
    pub(super) fn puzzles(
        &self,
        left: &Left,
        filters: &MapFilters,
        near: bool,
        seen: impl Fn([f32; 2]) -> bool,
    ) -> Vec<Mark> {
        let zoom = self.camera.map_or(1., |camera| camera.zoom);
        let is_chosen = |id| self.chosen == Some(Chosen::Puzzle(id));
        let mut alone = Vec::new();
        let mut picked: BTreeMap<(u64, bool), Vec<Place>> = BTreeMap::new();
        for puzzle in left.puzzles.iter() {
            let Puzzle { id, label, at } = *puzzle;
            let state = left.state(id);
            let wanted = match state {
                Some(_) => filters.shows_found(label),
                // Each kind has its own switch.
                None => self.only.is_none() || filters.whole.1.contains(&label),
            };
            let wanted = wanted && filters.shows_puzzle(label);
            if !wanted || !(is_chosen(id) || self.floors.shows_point(id)) {
                continue;
            }
            if filters.picks_puzzle(label) && !is_chosen(id) {
                let place = Place { id, at, floor: 0 };
                let kind = (label, state.is_some());
                picked.entry(kind).or_default().push(place);
            } else if near || is_chosen(id) {
                alone.push((at, vec![id], label, state.is_some()));
            }
        }
        let piles = picked.iter().flat_map(|((label, found), places)| {
            let piles = piles(&places.iter().collect::<Vec<_>>(), zoom).into_iter();
            piles.map(|(at, ids)| (at, ids, *label, *found))
        });
        let all = alone.into_iter().chain(piles);
        let marks = all
            .filter(|(at, ..)| seen(*at))
            .map(|(at, ids, label, found)| {
                let layers = [Some(Layer::Puzzle(label)), found.then_some(Layer::Opened)];
                Mark {
                    at,
                    what: What::Puzzle(label, ids.len()),
                    state: found.then_some(State::Opened),
                    which: Chosen::Puzzle(ids[0]),
                    chosen: is_chosen(ids[0]),
                    size: self.moves.size(&layers, at),
                    layers: self.layers_of(&ids),
                    beaten: false,
                }
            });
        marks.collect()
    }

    /// The teleport points turned on. `locked` is only known once Aaru has seen a login.
    pub(super) fn gates(
        &self,
        model: &Model,
        filters: &MapFilters,
        seen: impl Fn([f32; 2]) -> bool,
    ) -> impl Iterator<Item = Mark> {
        let zoom = self.camera.map_or(1., |camera| camera.zoom);
        let unlocked = model.account.unlocked(self.map.scene);
        let on: Vec<_> = self
            .labels_among(filters)
            .map(|(_, label)| label.id)
            .collect();
        let on = |kind| {
            on.iter()
                .find(move |id| GateKind::of_label(**id) == Some(kind))
        };
        let gates = self.site.gates.get(&self.map.scene).into_iter().flatten();
        let gates = gates.filter(|gate| on(gate.kind).is_some() && gate.is_known(unlocked));
        let gates = gates.filter(|gate| {
            let is_chosen = matches!(self.chosen, Some(Chosen::Place(_, id)) if id == gate.id);
            is_chosen || self.floors.shows_point(gate.id)
        });
        let gates = gates.map(|gate| (gate, gate.is_open(unlocked) == Some(false)));
        let mut shown = spread(gates.clone().collect(), zoom);
        // The one chosen stays when the map moves away.
        if let Some(Chosen::Place(_, id)) = self.chosen
            && shown.iter().all(|(gate, _)| gate.id != id)
        {
            shown.extend(gates.filter(|(gate, _)| gate.id == id));
        }
        let shown = shown.into_iter().filter(|(gate, _)| seen(gate.at));
        let marks = shown.filter_map(|(gate, locked)| {
            let label = *on(gate.kind)?;
            let which = Chosen::Place(label, gate.id);
            Some(Mark {
                at: gate.at,
                what: What::Gate(gate.kind, locked),
                state: None,
                which,
                chosen: self.chosen == Some(which),
                size: self.moves.size(&[Some(Layer::Points(label))], gate.at),
                layers: self.layers_of(&[gate.id]),
                beaten: false,
            })
        });
        marks.collect::<Vec<_>>().into_iter()
    }

    fn is_locked_gate(&self, model: &Model, id: u64) -> bool {
        let unlocked = model.account.unlocked(self.map.scene);
        let mut gates = self.site.gates.get(&self.map.scene).into_iter().flatten();
        gates.any(|gate| gate.id == id && gate.is_open(unlocked) == Some(false))
    }
}

/// From afar, only one teleport point for each square of the map: a statue or a special one if
/// there is one, then what the player has. The others come when the map gets closer.
fn spread(mut gates: Vec<(&Gate, bool)>, zoom: f32) -> Vec<(&Gate, bool)> {
    if zoom < GATES_APART {
        let side = GATE / 2f32.powf(zoom.log2().floor());
        let square = |gate: &Gate| gate.at.map(|v| (v / side).floor() as i32);
        gates.sort_by_key(|(gate, locked)| {
            (
                square(gate),
                gate.kind != GateKind::Statue && !gate.kind.is_special(),
                *locked,
                gate.id,
            )
        });
        gates.dedup_by_key(|(gate, _)| square(gate));
    }
    gates
}

/// The points of each square of the map, and where to show them. A square covers `PILE` to
/// twice that on the screen: the same ones when the map moves.
pub(super) fn piles(places: &[&Place], zoom: f32) -> Vec<([f32; 2], Vec<u64>)> {
    if zoom >= APART {
        return places.iter().map(|p| (p.at, vec![p.id])).collect();
    }
    let side = PILE / 2f32.powf(zoom.log2().floor());
    let mut squares: BTreeMap<[i32; 2], Vec<&Place>> = BTreeMap::new();
    for place in places {
        let square = place.at.map(|v| (v / side).floor() as i32);
        squares.entry(square).or_default().push(place);
    }
    let pile = |(square, places): ([i32; 2], Vec<&Place>)| {
        let at = [0, 1].map(|axis| {
            let sum: f32 = places.iter().map(|p| p.at[axis]).sum();
            let middle = sum / places.len() as f32;
            if places.len() == 1 {
                return middle;
            }
            // Not over the pile of the next square.
            let start = square[axis] as f32 * side;
            middle.clamp(start + side * 0.3, start + side * 0.7)
        });
        (at, places.iter().map(|p| p.id).collect())
    };
    squares.into_iter().map(pile).collect()
}

impl Stats {
    pub(super) fn ask_note(&mut self, model: &Model, cx: &mut Context<Self>) {
        let map = self.map_view.map;
        let lang = self.settings.language;
        let point = self.map_view.point(model).filter(|_| self.settings.images);
        let Some(id) = point.filter(|id| !self.map_view.site.notes.contains_key(id)) else {
            return;
        };
        let empty = maps::Note::default();
        self.map_view.site.notes.insert(id, empty);
        cx.spawn(async move |this, cx| {
            let asked = cx
                .background_executor()
                .spawn(async move { map.ask_note(id, lang) });
            let found = asked.await;
            let _ = this.update(cx, |this, cx| match found {
                Ok(note) if this.settings.language == lang => {
                    this.map_view.site.notes.insert(id, note);
                    cx.notify();
                }
                Ok(_) => {}
                Err(e) => eprintln!("no note for the map: {e:#}"),
            });
        })
        .detach();
    }

    /// Asks for the points of the kinds turned on, a group at a time, once for each world.
    pub(super) fn ask_places(&mut self, cx: &mut Context<Self>) {
        if !self.settings.images {
            return;
        }
        let map = self.map_view.map;
        let searching = !self.query(cx).is_empty();
        let route = self.map_view.chosen_material();
        let filters = self.map_view.filters_wanted();
        let on = self.map_view.labels_on();
        let on = on.chain(self.map_view.labels_among(&filters)).chain(route);
        let missing = on
            .map(|(group, _)| group)
            .chain(self.map_view.listed_groups(searching))
            .chain(self.map_view.quest_group())
            .filter(|id| !self.map_view.site.places.contains_key(&(map.scene, *id)));
        for id in missing.collect::<HashSet<_>>() {
            let key = (map.scene, id);
            self.map_view.site.places.insert(key, Places::Asked);
            cx.spawn(async move |this, cx| {
                let asked = cx
                    .background_executor()
                    .spawn(async move { map.ask_places(id) });
                let found = asked.await;
                let _ = this.update(cx, |this, cx| {
                    let site = &mut this.map_view.site;
                    match found {
                        Ok(places) => {
                            let gates = Gate::among(map, &places);
                            if !gates.is_empty() {
                                site.gates.insert(map.scene, gates);
                            }
                            site.places.insert(key, Places::Found(places));
                        }
                        Err(e) => {
                            eprintln!("no points for the map: {e:#}");
                            site.places.insert(key, Places::Failed);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn label_pictures(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> HashMap<u64, Picture> {
        let route = self.map_view.chosen_material();
        let filters = self.map_view.filters_drawn();
        let on = self.map_view.labels_among(&filters).chain(route);
        let on = on.chain(self.map_view.quest_label());
        // The teleport points have their own.
        let on = on.filter(|(_, label)| GateKind::of_label(label.id).is_none());
        let on = on.filter_map(|(_, label)| Some((label.id, label.image.clone()?)));
        self.pictures_of(on.collect(), now, cx)
    }

    /// Of the kinds shown, and of what the game sends: the challenges and the Seelies.
    pub(super) fn puzzle_pictures(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> HashMap<u64, Picture> {
        let filters = self.map_view.filters_drawn();
        let kinds = self.map_view.puzzle_kinds().iter();
        let kinds = kinds.filter(|kind| filters.shows_puzzle(kind.id));
        let kinds = kinds.filter_map(|kind| Some((kind.id, kind.image.clone()?)));
        let tasks = [Task::Challenge, Task::Seelie].map(|task| {
            let (folder, name) = task.image();
            (task.label(), format!("{folder}/{name}"))
        });
        self.pictures_of(kinds.chain(tasks).collect(), now, cx)
    }

    fn pictures_of(
        &mut self,
        names: Vec<(u64, String)>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> HashMap<u64, Picture> {
        let mut pictures = HashMap::new();
        for (id, name) in names {
            self.want(&name, cx);
            if let Some(picture) = self.map_view.picture(&name, now) {
                pictures.insert(id, picture);
            }
        }
        pictures
    }

    pub(super) fn place_card(
        &self,
        model: &Model,
        camera: &Camera,
        scale: f32,
        label: u64,
        id: u64,
        note: Note,
    ) -> Option<AnyElement> {
        let view = &self.map_view;
        let filters = view.filters_wanted();
        let (group, label) = view
            .labels_among(&filters)
            .find(|(_, known)| known.id == label)?;
        let mut gates = view.site.gates.get(&view.map.scene).into_iter().flatten();
        let mut places = view.found(group, label.id).iter();
        let at = match gates.find(|gate| gate.id == id) {
            Some(gate) => gate.at,
            None => places.find(|place| place.id == id)?.at,
        };
        let rows = note.rows;
        let finished = quests::is_done(id, &model.account.quests);
        let ticked = finished || model.ticks.has(view.map, id);
        if ticked && !filters.shows_found(label.id) {
            return None;
        }
        let open = quests::is_open(id, &model.account);
        if !(ticked || open || label.id != LABEL || view.filters.closed_quests) {
            return None;
        }
        let text = self.text();
        let back = view.beaten(model, group, label.id).get(&id).copied();
        let spot = view.wandering(model, group, label.id).remove(&id);
        let words = match () {
            () if finished => Some(secondary(text.quests.point_done)),
            () if ticked => self.ticked_words(model),
            () => back.map(|at| secondary(format!("{} {}.", text.map.back_at, clock(at, "%H:%M")))),
        };
        let words = words.or_else(|| {
            let (words, at) = text.map.wanderer.words(spot?);
            Some(secondary(format!("{words} {}.", clock(at, "%H:%M"))))
        });
        let facts = self.facts(at, None).map(small_text);
        let quests = self.quest_lines(model, id);
        let count = (label.id == wanderer::LABEL).then(|| self.times_beaten(model));
        let rows = rows + quests.len() + usize::from(count.is_some());
        let body = words
            .into_iter()
            .chain(count.flatten())
            .chain(quests)
            .chain(note.body)
            .chain(facts);
        let badge = if view.is_locked_gate(model, id) {
            text.map.is_locked
        } else if finished {
            text.quests.is_done
        } else if ticked {
            text.map.import.ticked
        } else if back.is_some() || matches!(spot, Some(Spot::Beaten(_))) {
            text.map.beaten
        } else if let Some(spot) = spot {
            text.map.wanderer.badge(spot)
        } else if open {
            text.quests.is_open
        } else {
            text.map.official
        };
        let name = Gate::endgame_number(id).and_then(|number| text.routes.endgame(number));
        let name = name.map_or_else(|| label.name.clone().into(), SharedString::from);
        let state = match () {
            () if ticked => Some(State::Opened),
            () => (open || matches!(spot, Some(Spot::Here(_)))).then_some(State::Ready),
        };
        let head = (name, badge, draw::color(state));
        let on_screen = camera.place(at, view.bounds.get(), scale);
        Some(self.card(on_screen, at, head, rows, body))
    }

    /// The achievement for beating the Unusual Hilichurl, and how far the player is.
    fn times_beaten(&self, model: &Model) -> Option<Div> {
        let all = wanderer::ACHIEVEMENTS.iter();
        let mut all = all.filter_map(|id| TABLE.achievements.iter().find(|a| a.id == *id));
        let progress = |id| model.account.achievements.get(&id);
        let next = all.find(|a| !progress(a.id).is_some_and(|p| p.done))?;
        let current = progress(next.id)?.current.min(next.progress);
        let title = self.achievement_texts.title(next.id);
        Some(small_text(format!(
            "{title} · {current} / {}",
            next.progress
        )))
    }

    pub(super) fn site_rows(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let groups = self.map_view.groups().iter();
        if !query.is_empty() {
            let labels = groups.flat_map(|group| &group.labels);
            let labels = labels.filter(|label| self.map_view.site.can_tell(label.id));
            let labels = self.map_view.puzzle_kinds().iter().chain(labels);
            let found = labels.filter(|label| label.name.to_lowercase().contains(query));
            let found: Vec<&Label> = found.collect();
            let lines = self.tiles(&found, cx);
            return (!lines.is_empty())
                .then(|| tile_block(lines))
                .into_iter()
                .collect();
        }
        let mut rows = Vec::new();
        for group in groups {
            let toggle = Toggle::Group(group.id);
            let light = self.map_view.light(toggle);
            rows.push(self.group_row(group, light, cx));
            if light.on > 0. || light.moves() {
                let labels = group.labels.iter();
                let labels = labels.filter(|label| self.is_listed(label));
                rows.push(self.unfolding(&labels.collect::<Vec<_>>(), light, cx));
            }
        }
        rows
    }

    fn unfolding(&self, labels: &[&Label], light: Light, cx: &mut Context<Self>) -> AnyElement {
        let lines = self.tiles(labels, cx);
        let full = lines.len() as f32 * (TILE_HEIGHT + GAP) + GAP;
        let lines = lines.into_iter().enumerate();
        let lines = lines.map(|(i, line)| slide(light.line(i), line));
        let block = tile_block(lines.map(IntoElement::into_any_element).collect());
        unfold(light, block, (full, self.map_view.room()))
    }

    /// The most common kinds, then all of them. The eye turns them all on or off.
    pub(super) fn puzzle_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text().map;
        let mut kinds: Vec<&Label> = self.map_view.puzzle_kinds().iter().collect();
        if kinds.is_empty() {
            return Vec::new();
        }
        let left = self.map_view.left.as_ref();
        let count = left.map(|left| {
            let ids = left.puzzles.iter().map(|p| p.id);
            let ticked = ids.filter(|id| left.ticked.contains(id)).count();
            self.found_among(ticked, left.puzzles.len())
        });
        let eye = self.eye_button(Toggle::Puzzles, cx);
        let end = h_flex().gap_1().children(count.map(small_text)).child(eye);
        let heading = heading_with(text.puzzles, end);
        kinds.sort_by_key(|kind| std::cmp::Reverse(kind.count));
        let (first, others) = kinds.split_at(kinds.len().min(FIRST));
        let mut rows = vec![heading.into_any_element()];
        rows.push(tile_block(self.tiles(first, cx)));
        if others.is_empty() {
            return rows;
        }
        let toggle = Toggle::Group(PUZZLES);
        let light = self.map_view.light(toggle);
        if light.on > 0. || light.moves() {
            rows.push(self.unfolding(others, light, cx));
        }
        let all = match self.map_view.is_on(toggle) {
            true => text.fewer_puzzles.to_owned(),
            false => format!("{} ({})", text.all_puzzles, kinds.len()),
        };
        let more = menu_row("map-puzzles-all", all.clone(), chevron(light), false)
            .child(div().text_color(theme::secondary()).child(all))
            .on_click(cx.listener(move |this, _, _, cx| this.switch(toggle, cx)));
        rows.push(more.into_any_element());
        rows
    }

    /// In its group. The World Quests have their own row, above the chests.
    fn is_listed(&self, label: &Label) -> bool {
        self.map_view.site.can_tell(label.id) && label.id != quests::LABEL
    }

    fn group_row(&self, group: &Group, light: Light, cx: &mut Context<Self>) -> AnyElement {
        let id = group.id;
        let name = SharedString::from(group.name.clone());
        let filters = &self.map_view.filters;
        let listed = group.labels.iter().filter(|label| self.is_listed(label));
        let on = listed.clone().filter(|l| filters.shows_point(l.id));
        let aside = listed.filter(|l| filters.points_aside.contains(&l.id));
        let count = match on.count() {
            0 => aside.count(),
            on => on,
        };
        menu_row(format!("group-{id}"), name.clone(), chevron(light), false)
            .child(div().flex_1().min_w_0().truncate().child(name))
            .children((count > 0).then(|| {
                let toggle = Toggle::Points(id);
                let count = small_text(self.text().number(count as f64));
                h_flex()
                    .gap_1()
                    .child(count.opacity(0.45 + 0.55 * self.map_view.light(toggle).on))
                    .child(self.eye_button(toggle, cx))
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.switch(Toggle::Group(id), cx)))
            .into_any_element()
    }

    /// Of a whole category, in a line that does something else.
    fn eye_button(&self, toggle: Toggle, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tip = self.text().map.turn_category;
        press(format!("eye-{toggle:?}"), tip)
            .p(px(4.))
            .mr(px(-4.))
            .rounded(px(4.))
            .hover(|style| style.bg(theme::selected()))
            .child(eye(self.map_view.light(toggle).on))
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.switch(toggle, cx);
            }))
    }

    pub(super) fn unfold_group(&mut self, id: u64, cx: &mut Context<Self>) {
        let unfolded = &mut self.map_view.site.unfolded;
        if !unfolded.remove(&id) {
            unfolded.insert(id);
        }
        cx.notify();
    }

    /// The kinds as small squares, in lines of `ACROSS`.
    fn tiles(&self, labels: &[&Label], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let lines = labels.chunks(ACROSS).map(|line| {
            let tiles: Vec<_> = line.iter().map(|label| self.tile(label, cx)).collect();
            h_flex().gap(px(GAP)).children(tiles).into_any_element()
        });
        lines.collect()
    }

    fn tile(&self, label: &Label, cx: &mut Context<Self>) -> AnyElement {
        let id = label.id;
        let view = &self.map_view;
        let is_puzzle = view.puzzle_kinds().iter().any(|kind| kind.id == id);
        let toggle = Toggle::Layer(match is_puzzle {
            true => Layer::Puzzle(id),
            false => Layer::Points(id),
        });
        let left = view.left.as_ref().filter(|_| is_puzzle);
        let count = match left.map(|left| left.puzzle_counts.get(&id)) {
            Some(counts) => {
                let [found, all] = counts.copied().unwrap_or_default();
                self.found_among(found, all)
            }
            None => self.text().number(label.count as f64),
        };
        let on = self.map_view.is_shown(toggle);
        let light = self.map_view.light(toggle);
        // It grows into place when it is turned on.
        let side = px((PICTURE * (0.72 + 0.28 * light.pop())).round());
        let image = label.image.as_ref().and_then(|name| name.split_once('/'));
        let image = image.map_or_else(
            || {
                menu_icon(IconName::MapPin)
                    .size(side * 0.6)
                    .into_any_element()
            },
            |(folder, name)| picture(folder, name).size(side).into_any_element(),
        );
        let hint = format!("{} · {count}", label.name);
        let to_take = view.site.tasks.get(&id).filter(|_| is_puzzle);
        let to_take = to_take.map(|count| {
            let corner = div().absolute().top(px(-6.)).right(px(-4.));
            corner.child(self.to_take_pill(*count, Sought::Puzzle(id), cx))
        });
        let border = match is_puzzle {
            true => theme::border(),
            false => theme::border().blend(theme::accent().opacity(light.on)),
        };
        let tile = press_column(format!("label-{id}"), label.name.clone())
            .selected(on)
            .w(px(TILE_WIDTH))
            .flex_shrink_0()
            .h(px(TILE_HEIGHT))
            .p(px(4.))
            .gap(px(4.))
            .justify_center()
            .rounded(px(6.))
            .border_1()
            .border_color(border)
            // All of them are on at first: only what is off stands out.
            .when(is_puzzle, |this| this.opacity(0.4 + 0.6 * light.on))
            .bg(theme::selected().opacity(light.on))
            .text_color(theme::secondary().blend(theme::text().opacity(light.on)))
            .hover(|style| style.bg(theme::hover()))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .child(h_flex().h(px(26.)).justify_center().child(image))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(10.))
                    .line_height(px(12.))
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(label.name.clone()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.switch(toggle, cx)));
        // Beside it: a border is painted over what is inside.
        let tile = div().relative().flex_shrink_0().child(tile);
        tile.children(to_take).into_any_element()
    }
}

fn secondary(words: impl Into<SharedString>) -> Div {
    div().text_color(theme::secondary()).child(words.into())
}

fn tile_block(lines: Vec<AnyElement>) -> AnyElement {
    let lines = v_flex()
        .flex_shrink_0()
        .gap(px(GAP))
        .py(px(4.))
        .children(lines);
    lines.into_any_element()
}

/// Of a group: it turns when the group unfolds.
pub(super) fn chevron(light: Light) -> Div {
    let turned = radians(light.on * std::f32::consts::FRAC_PI_2);
    let icon = menu_icon(IconName::ChevronRight).rotate(turned);
    h_flex().size(px(20.)).justify_center().child(icon)
}

#[cfg(test)]
mod tests {
    use super::{APART, Gate, GateKind, Place, piles, spread};
    use aaru_core::map::MAPS;
    use std::collections::HashMap;

    #[test]
    fn close_points_make_a_pile_until_the_map_is_near() {
        let place = |id, x| Place {
            id,
            at: [x, 10.],
            floor: 0,
        };
        let places = [place(1, 10.), place(2, 30.), place(3, 900.)];
        let places: Vec<&Place> = places.iter().collect();
        let count = |zoom| {
            let piles = piles(&places, zoom);
            piles.iter().map(|(_, ids)| ids.len()).collect::<Vec<_>>()
        };
        assert_eq!(count(0.02), [3]);
        assert_eq!(count(0.5), [2, 1]);
        assert_eq!(count(APART), [1, 1, 1]);
        // Alone, a point is where it is.
        assert_eq!(piles(&places, 0.5)[1].0, [900., 10.]);
    }

    #[test]
    fn from_afar_one_teleport_point_stands_for_its_neighbours() {
        let place = |id, x| Place {
            id,
            at: [x, 10.],
            floor: 0,
        };
        let places = HashMap::from([
            (3, vec![place(1, 10.), place(2, 20.), place(4, 9000.)]),
            (2, vec![place(3, 30.)]),
            (32, vec![place(5, 40.)]),
        ]);
        let mut gates = Gate::among(&MAPS[0], &places);
        gates.retain(|gate| Gate::endgame_number(gate.id).is_none());
        let shown = |locked: &[u64], zoom| {
            let gates = gates.iter().map(|gate| (gate, locked.contains(&gate.id)));
            let shown = spread(gates.collect(), zoom);
            let mut shown: Vec<_> = shown.iter().map(|(gate, _)| gate.id).collect();
            shown.sort_unstable();
            shown
        };
        // Not the plant.
        assert_eq!(shown(&[], 1.), [1, 2, 3, 4]);
        // The statue, even locked.
        assert_eq!(shown(&[3], 0.05), [3, 4]);
        let gates: Vec<_> = gates
            .iter()
            .filter(|g| g.kind != GateKind::Statue)
            .collect();
        let first = spread(vec![(gates[0], true), (gates[1], false)], 0.05);
        assert_eq!(first.len(), 1);
        assert!(!first[0].1);
    }
}
