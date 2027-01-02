//! Under the ground: which floor the map shows, its plan, and the list to change it.

use aaru_core::map::floors::{self as core, Floor, Floors};

use super::*;

/// What is not on the plan of the floor shown, darkened.
pub(super) const SHADE: f32 = 0.66;
const AGAIN: Duration = Duration::from_millis(500);
const LIST: f32 = 280.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Level {
    #[default]
    All,
    Surface,
    Floor(u64),
}

impl Level {
    pub(super) fn of(floor: Option<u64>) -> Self {
        floor.map_or(Self::Surface, Self::Floor)
    }

    pub(super) fn has(self, floor: Option<u64>) -> bool {
        self == Self::All || self == Self::of(floor)
    }
}

#[derive(Default)]
pub(super) struct FloorView {
    /// Of the map shown, once the site has given them.
    known: Option<Arc<Floors>>,
    waiting: bool,
    /// The one that the player is on.
    here: Option<u64>,
    /// Picked by hand. Otherwise, the map follows the player.
    picked: Option<Level>,
    /// Picked for a place to go to: once the player is on it, the map follows them again.
    until_there: bool,
    pub(super) shown: Level,
    /// Its plan is there. Those before it are leaving.
    plan: Option<u64>,
    leaving: Vec<u64>,
}

/// A plan on the map, between two corners.
pub(super) struct Plan {
    pub corners: [[f32; 2]; 2],
    pub picture: Picture,
    pub on: f32,
}

impl FloorView {
    pub(super) fn follow(&mut self) {
        self.picked = None;
    }

    pub(super) fn leave(&mut self) {
        *self = Self {
            waiting: self.waiting,
            ..Self::default()
        };
    }

    pub(super) fn is_on(&self, id: u64) -> bool {
        self.plan == Some(id)
    }

    pub(super) fn of_point(&self, id: u64) -> Option<u64> {
        self.known.as_ref()?.of_point(id)
    }

    /// This one, and not all of them.
    pub(super) fn shows(&self, floor: u64) -> bool {
        self.shown == Level::Floor(floor)
    }

    pub(super) fn shows_point(&self, id: u64) -> bool {
        self.shown.has(self.of_point(id))
    }

    /// The floor of a place that the map goes to.
    pub(super) fn open(&mut self, floor: Option<u64>) {
        let covered = match self.picked {
            Some(level) => level != Level::All,
            None => self.here.is_some(),
        };
        if self.known.is_some() && (floor.is_some() || covered) {
            self.pick(Level::of(floor));
            self.until_there = true;
        }
    }

    pub(super) fn open_all(&mut self) {
        self.pick(Level::All);
    }

    fn pick(&mut self, level: Level) {
        self.picked = Some(level);
        self.until_there = false;
    }

    fn arrive(&mut self, here: Option<u64>) {
        self.here = here;
        if self.until_there && self.picked == Some(Level::of(here)) {
            self.follow();
        }
    }

    /// `playing`: on this map. `in_sight`: whether some of this floor is.
    fn choose(&self, playing: bool, in_sight: impl Fn(&Floor) -> bool) -> Level {
        let Some(known) = &self.known else {
            return Level::All;
        };
        let without = if playing { Level::Surface } else { Level::All };
        let followed = self.here.map_or(without, Level::Floor);
        match self.picked.unwrap_or(followed) {
            Level::Floor(id) if !known.get(id).is_some_and(in_sight) => without,
            level => level,
        }
    }
}

impl MapView {
    /// Before anything is drawn, once the camera is known.
    fn follow_floor(&mut self, model: &Model, camera: &Camera) {
        let playing = self.on_map().map(|glide| glide.to.at);
        let here = playing.and_then(|at| {
            let floor = self.floors.known.as_ref()?;
            let floor = floor.around(model.world.floor, self.map.place(at))?;
            Some(floor.id)
        });
        match playing {
            Some(_) => self.floors.arrive(here),
            None => self.floors.here = None,
        }
        let bounds = self.bounds.get();
        let near = camera.zoom >= PICTURES_FROM && bounds.size.width > px(0.);
        let [first, last] = camera.sight(bounds, 0.);
        let in_sight = |floor: &Floor| {
            let [left, top, right, bottom] = floor.area;
            left < last[0] && right > first[0] && top < last[1] && bottom > first[1]
        };
        self.floors.shown = match near {
            true => self.floors.choose(playing.is_some(), in_sight),
            false => Level::All,
        };
    }

    /// Whether what the game has shown there is on the floor shown.
    pub(super) fn shows_place(&self, at: [f32; 3]) -> bool {
        let shown = self.floors.shown;
        shown == Level::All || shown.has(core::at(self.map.scene, at, None))
    }

    /// Whether the floor of what the game has shown there is the one shown. `None` at the surface.
    pub(super) fn layers_at(&self, at: [f32; 3]) -> Option<bool> {
        // From afar, there is no room to tell.
        let near = self
            .camera
            .is_some_and(|camera| camera.zoom >= PICTURES_FROM);
        let floor = core::at(self.map.scene, at, None).filter(|_| near)?;
        Some(self.floors.shows(floor))
    }

    /// The floors to pick from: those of the place in the middle of the window.
    fn floors_there(&self) -> &[Floor] {
        let camera = self.camera.filter(|c| c.zoom >= PICTURES_FROM);
        let Some((camera, known)) = camera.zip(self.floors.known.as_ref()) else {
            return &[];
        };
        match self.floors.shown {
            Level::Floor(id) => known.beside(id),
            _ => known.under(camera.centre),
        }
    }

    fn count_on(&self, floor: &Floor, model: &Model) -> usize {
        let filters = &self.filters_wanted();
        let is_there = |id| self.floors.of_point(id) == Some(floor.id);
        let holds = |at: [f32; 3]| {
            let seen = floor.has(self.map.place(at), 0.);
            seen && core::at(self.map.scene, at, None) == Some(floor.id)
        };
        let world = &model.world;
        let chests = world.chests.iter().filter(|c| c.scene == self.map.scene);
        let chests = chests.filter(|c| shows(filters, c.kind, Some(c.shown())) && holds(c.at));
        let challenges = world.challenges.iter();
        let challenges = challenges.filter(|c| c.scene == self.map.scene);
        let challenges = challenges.filter(|c| shows_challenge(filters, c) && holds(c.place()));
        let left = self.left.iter().flat_map(|left| {
            let spots = left.spots.iter();
            let spots = spots.filter(|s| shows(filters, s.kind, left.state(s.id)));
            let puzzles = left.puzzles.iter().filter(|p| {
                let on = match left.state(p.id) {
                    Some(_) => filters.shows_found(p.label),
                    None => self.only.is_none() || filters.whole.1.contains(&p.label),
                };
                on && filters.shows_puzzle(p.label)
            });
            spots.map(|s| s.id).chain(puzzles.map(|p| p.id))
        });
        let labels = self.labels_among(filters);
        let points = labels.flat_map(|(group, label)| {
            let places = self.found(group, label.id).iter().map(|p| p.id);
            let found = filters.shows_found(label.id);
            places.filter(move |id| found || !self.is_done(model, *id))
        });
        let points = left.chain(points).filter(|id| is_there(*id));
        chests.count() + challenges.count() + points.count()
    }
}

impl Stats {
    pub(super) fn look_at_floors(
        &mut self,
        model: &Model,
        camera: &Camera,
        cx: &mut Context<Self>,
    ) {
        let (map, lang) = (camera.map, self.settings.language);
        let known = self.settings.images.then(|| core::of(map, lang)).flatten();
        let view = &mut self.map_view;
        let missing = self.settings.images && known.is_none();
        view.floors.known = known;
        view.follow_floor(model, camera);
        if missing && !view.floors.waiting {
            view.floors.waiting = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(AGAIN).await;
                let _ = this.update(cx, |this, cx| {
                    this.map_view.floors.waiting = false;
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn plans(&mut self, now: Instant, cx: &mut Context<Self>) -> Vec<Plan> {
        let animated = self.animated();
        let known = self.map_view.floors.known.clone();
        let image = |id| Some(known.as_ref()?.get(id)?.image.clone());
        // Already there when the player picks it, or comes back to it.
        let wanted = match self.map_view.floors.shown {
            Level::Floor(id) => Some(id),
            _ => None,
        };
        if let Some(name) = wanted.and_then(image) {
            self.want(&name, cx);
        }
        let view = &mut self.map_view;
        let ready = wanted.filter(|id| image(*id).is_some_and(|n| view.picture(&n, now).is_some()));
        if view.floors.plan != ready {
            let before = view.floors.plan;
            view.floors.plan = ready;
            if let Some(id) = before {
                view.moves.turn(Toggle::Floor(id), false, animated);
                view.floors.leaving.push(id);
            }
            if let Some(id) = ready {
                view.moves.turn(Toggle::Floor(id), true, animated);
                view.floors.leaving.retain(|gone| *gone != id);
            }
        }
        let leaving = std::mem::take(&mut view.floors.leaving);
        view.floors.leaving = leaving
            .into_iter()
            .filter(|id| view.light(Toggle::Floor(*id)).on > 0.)
            .collect();
        let shown = view.floors.leaving.iter().copied().chain(ready);
        let mut plans = Vec::new();
        for id in shown.collect::<Vec<_>>() {
            let floor = known.as_ref().and_then(|known| known.get(id));
            let Some(floor) = floor else { continue };
            if let Some(picture) = view.picture(&floor.image, now) {
                let [left, top, right, bottom] = floor.area;
                plans.push(Plan {
                    corners: [[left, top], [right, bottom]],
                    picture,
                    on: view.light(Toggle::Floor(id)).on,
                });
            }
        }
        plans
    }

    pub(super) fn shade(&self, plans: &[Plan]) -> f32 {
        // From one floor to another, it stays dark.
        let steady = self.map_view.floors.plan.is_some() && plans.len() > 1;
        let on = plans.iter().map(|plan| plan.on).fold(0., f32::max);
        SHADE * if steady { 1. } else { on }
    }

    /// Where the player is, such as "Crystal-Tree Grotto · B2".
    pub(super) fn floor_name(&self) -> Option<String> {
        let floors = &self.map_view.floors;
        let floor = floors.known.as_ref()?.get(floors.here?)?;
        Some(format!("{} · {}", floor.name, floor.label))
    }

    pub(super) fn floor_list(&self, model: &Model, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = &self.map_view;
        let floors = view.floors_there();
        if floors.is_empty() {
            return None;
        }
        let text = self.text().map;
        let head = h_flex()
            .h(px(24.))
            .px_2()
            .gap_2()
            .justify_between()
            .text_size(px(12.))
            .text_color(theme::muted())
            .child(text.floors)
            .children(view.on_map().map(|_| {
                match view.floors.picked {
                    None => h_flex()
                        .gap(px(6.))
                        .text_color(theme::accent())
                        .child(dot(theme::accent()))
                        .child(text.follows)
                        .into_any_element(),
                    Some(_) => press("floor-follow", text.follow_floor)
                        .text_color(theme::secondary())
                        .hover(|style| style.underline())
                        .child(text.follow_floor)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.map_view.floors.follow();
                            cx.notify();
                        }))
                        .into_any_element(),
                }
            }));
        let rows = floors.iter().map(|floor| {
            let count = view.count_on(floor, model);
            let count = (count > 0).then(|| self.text().number(count as f64));
            let level = Level::Floor(floor.id);
            self.floor_row(level, floor.label.clone(), floor.name.clone(), count, cx)
        });
        let rows: Vec<_> = rows.collect();
        let list = floating()
            .right_4()
            .top(px(58.))
            .w(px(LIST))
            .p_1()
            .flex()
            .flex_col()
            .child(head)
            .child(self.floor_row(Level::All, String::new(), text.all_floors, None, cx))
            .child(self.floor_row(Level::Surface, "0".into(), text.surface, None, cx))
            .children(rows);
        Some(list.into_any_element())
    }

    fn floor_row(
        &self,
        level: Level,
        label: String,
        name: impl Into<SharedString>,
        count: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let floors = &self.map_view.floors;
        let on = floors.shown == level;
        let id = match level {
            Level::All => "floor-all".to_owned(),
            Level::Surface => "floor-surface".to_owned(),
            Level::Floor(id) => format!("floor-{id}"),
        };
        let is_here = self.map_view.on_map().is_some() && level == Level::of(floors.here);
        let name = name.into();
        let color = if on { theme::accent() } else { theme::muted() };
        press(SharedString::from(id), name.clone())
            .selected(on)
            .h(px(30.))
            .px_2()
            .gap_2()
            .rounded(px(5.))
            .when(on, |this| this.bg(theme::selected()))
            .hover(|style| style.bg(theme::hover()))
            .child(
                div()
                    .w(px(22.))
                    .flex_shrink_0()
                    .text_color(color)
                    .child(label),
            )
            .child(div().flex_1().min_w_0().truncate().child(name))
            .children(is_here.then(|| dot(draw::player())))
            .children(count.map(small_text))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.map_view.floors.pick(level);
                cx.notify();
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, FloorView, Floors, Level};

    #[test]
    fn follows_the_player_until_a_floor_is_picked() {
        let mut view = FloorView::default();
        // The site has not answered.
        assert_eq!(view.choose(true, |_| true), Level::All);
        view.known = Some(Arc::new(Floors::default()));
        assert_eq!(view.choose(true, |_| true), Level::Surface);
        assert_eq!(view.choose(false, |_| true), Level::All);
        view.open(None);
        assert_eq!(view.picked, None);
        view.picked = Some(Level::All);
        assert_eq!(view.choose(true, |_| true), Level::All);
        // Unknown, or out of sight.
        view.open(Some(1));
        assert_eq!(view.choose(true, |_| true), Level::Surface);
        view.follow();
        assert_eq!(view.choose(true, |_| true), Level::Surface);
    }

    #[test]
    fn shows_the_floor_of_a_place_until_the_player_is_there() {
        let mut view = FloorView {
            known: Some(Arc::new(Floors::default())),
            ..FloorView::default()
        };
        view.open(Some(1));
        view.arrive(None);
        assert_eq!(view.picked, Some(Level::Floor(1)));
        view.arrive(Some(1));
        assert_eq!(view.picked, None);
        // Back to the surface, from under the ground.
        view.open(None);
        assert_eq!(view.picked, Some(Level::Surface));
        // Picked in the list, it stays.
        view.pick(Level::Floor(1));
        view.arrive(Some(1));
        assert_eq!(view.picked, Some(Level::Floor(1)));
    }

    #[test]
    fn a_floor_only_has_its_own_points() {
        assert!(Level::All.has(None) && Level::All.has(Some(1)));
        assert!(Level::Surface.has(None) && !Level::Surface.has(Some(1)));
        assert!(Level::Floor(1).has(Some(1)));
        assert!(!Level::Floor(1).has(None) && !Level::Floor(1).has(Some(2)));
    }
}
