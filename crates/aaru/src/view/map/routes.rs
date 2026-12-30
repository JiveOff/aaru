//! Farming routes: which material, its steps, and the guide over the game.

use std::collections::BTreeMap;
use std::sync::Arc;

use aaru_core::map::guide::{Guide, Need, Source, Target};
use aaru_core::map::routes::{self as core, Atlas, Kind as GateKind, ORES, SPECIALTIES, Step};
use aaru_core::map::water::{self, Water};
use aaru_core::map::{Label, Place};
use aaru_core::online::images::LABELS;
use gpui_kit::component::Disableable as _;

use super::players::{Players, main_image};
use super::*;
use crate::assets::get_image;
use crate::view::settings::choices;
use moves::unfold;

/// Of the site: other plants, food and wood.
const OTHERS: [u64; 2] = [60, 173];
const GROUPS: [u64; 4] = [SPECIALTIES, ORES, OTHERS[0], OTHERS[1]];
pub(super) const ROW: f32 = 44.;
const NUMBER: f32 = 22.;
/// Around a route shown whole, in pixels of the screen.
const MARGIN: f32 = 70.;
/// A step is not shown from closer than this.
const NEAREST: f32 = 1.4;

pub(super) enum Answer<T> {
    Asked,
    Failed,
    Found(T),
}

impl<T> Answer<T> {
    pub(super) fn new(found: anyhow::Result<T>, what: &str) -> Self {
        match found {
            Ok(found) => Self::Found(found),
            Err(e) => {
                eprintln!("no {what}: {e:#}");
                Self::Failed
            }
        }
    }

    pub(super) fn found(&self) -> Option<&T> {
        match self {
            Self::Found(found) => Some(found),
            _ => None,
        }
    }
}

/// The stops of each step.
type Official = Arc<Vec<Vec<Place>>>;

/// What a route depends on.
#[derive(Clone, PartialEq, Eq)]
struct Key {
    scene: u64,
    source: Source,
    /// Aaru's own, and not the site's.
    complete: bool,
    /// How many teleport points the player has here.
    unlocked: Option<usize>,
    /// Whether it goes around the water.
    water: bool,
}

#[derive(Default)]
pub(super) struct RouteView {
    /// Shown instead of the chests.
    pub(super) open: bool,
    /// Groups turned from what they are by default: the first two unfolded, the others not.
    turned: HashSet<u64>,
    /// By scene.
    atlases: HashMap<u64, Answer<Arc<Atlas>>>,
    /// By scene and kind of points.
    official: HashMap<(u64, u64), Answer<Official>>,
    /// The one that is open.
    chosen: Option<Source>,
    pub(super) players: Players,
    /// Of Teyvat. `None` until a route needs it.
    water: Option<Answer<Arc<Water>>>,
    /// `None` while it is being made.
    made: Option<(Key, Option<Rc<[Step]>>)>,
    step: Option<usize>,
    /// The map has to move to the route.
    aim: bool,
    /// The kinds of points that the player has no teleport point for yet.
    locked: Option<(Reach, HashSet<u64>)>,
    /// The stops of the route that have not grown back.
    growing: HashSet<u64>,
    /// The icons of the teleport points, in color then in gray.
    pub(super) gates: HashMap<GateKind, [draw::Picture; 2]>,
}

/// What `RouteView::locked` depends on: scene, teleport points and groups known.
type Reach = (u64, usize, Vec<u64>);

impl RouteView {
    /// Another world: its materials are not the same.
    pub(super) fn close(&mut self) {
        self.open = false;
    }

    pub(super) fn leave(&mut self) {
        self.chosen = None;
        self.players.chosen = None;
        self.made = None;
        self.step = None;
    }

    pub(super) fn forget_failures(&mut self) {
        self.atlases.retain(|_, a| !matches!(a, Answer::Failed));
        self.official.retain(|_, a| !matches!(a, Answer::Failed));
        self.water.take_if(|water| matches!(water, Answer::Failed));
        self.players.forget_failures();
        self.close_forgotten();
    }

    /// Names of floors are in a language.
    pub(super) fn forget_names(&mut self) {
        self.atlases.clear();
        self.players.forget_names();
        self.close_forgotten();
    }

    /// Back to the list when nothing is known any more of the player's route on display.
    fn close_forgotten(&mut self) {
        if matches!(self.chosen, Some(Source::Notebook(_))) && self.players.chosen.is_none() {
            self.leave();
        }
    }

    /// Their site must not be asked any more.
    pub(super) fn close_players(&mut self) {
        self.players.open = false;
        self.players.chosen = None;
        self.close_forgotten();
    }

    pub(super) fn choose(&mut self, route: Source) {
        self.leave();
        self.chosen = Some(route);
        self.aim = true;
    }

    pub(super) fn chosen(&self) -> Option<Source> {
        self.chosen.clone()
    }

    pub(super) fn has_chosen(&self) -> bool {
        self.chosen.is_some()
    }

    pub(super) fn is_chosen(&self, route: &Source) -> bool {
        self.chosen.as_ref() == Some(route)
    }

    /// Of the route on display, when a player made it.
    pub(super) fn author(&self) -> Option<&str> {
        let chosen = self.players.chosen.as_ref().filter(|_| self.open)?;
        Some(chosen.0.author())
    }

    /// The route that is drawn.
    pub(super) fn on_display(&self) -> Option<Source> {
        self.chosen()
            .filter(|_| self.open && self.made.as_ref().is_some_and(|made| made.1.is_some()))
    }

    fn atlas(&self, scene: u64) -> Option<&Arc<Atlas>> {
        self.atlases.get(&scene)?.found()
    }

    fn steps(&self) -> Option<&Rc<[Step]>> {
        self.made.as_ref()?.1.as_ref()
    }
}

/// The route on display.
struct Open<'a> {
    source: Source,
    name: &'a str,
    image: Option<String>,
    /// How many points there are before the steps are known.
    count: usize,
    /// What the stops of a player's route are.
    targets: Option<&'a Arc<HashMap<u64, Target>>>,
    steps: &'a [Step],
    step: Option<usize>,
    /// When it is the one that guides the player.
    guide: Option<&'a Guide>,
    growing: &'a HashSet<u64>,
}

impl Open<'_> {
    fn is_over(&self, step: usize) -> bool {
        match self.guide {
            Some(guide) => guide.is_over(step),
            None => self.steps[step]
                .stops
                .iter()
                .all(|stop| !self.is_left(stop)),
        }
    }

    fn image_at(&self, stop: u64) -> Option<&str> {
        match self.targets {
            Some(targets) => targets.get(&stop)?.image.as_deref(),
            None => self.image.as_deref(),
        }
    }

    /// How many things are there.
    fn size(&self, stop: &Place) -> usize {
        let target = self.targets.and_then(|targets| targets.get(&stop.id));
        match target.map(|target| target.need) {
            Some(Need::Gather(_, count) | Need::Pass(count)) => count,
            Some(Need::Reach) => 0,
            None => 1,
        }
    }

    /// The same, without those already gathered.
    fn left(&self, stop: &Place) -> usize {
        match self.guide {
            Some(guide) if guide.is_left(stop.id) => guide.left(stop.id),
            _ => self.size(stop),
        }
    }

    /// There are only things to gather.
    fn is_harvest(&self) -> bool {
        self.targets.is_none_or(|targets| {
            let mut all = targets.values();
            all.all(|target| !matches!(target.need, Need::Pass(_)))
        })
    }

    fn state(&self, stop: &Place) -> draw::Stop {
        match self.guide {
            _ if self.is_left(stop) => draw::Stop::Left,
            Some(guide) if guide.is_done(stop.id) => draw::Stop::Done,
            _ => draw::Stop::Empty,
        }
    }

    fn is_left(&self, stop: &Place) -> bool {
        match self.guide {
            Some(guide) => guide.is_left(stop.id),
            None => !self.growing.contains(&stop.id),
        }
    }
}

impl MapView {
    /// The kinds of points with a route, with their group.
    fn materials(&self) -> impl Iterator<Item = (u64, &Label)> {
        let groups = self.official().map_or(&[][..], |official| &official.groups);
        let groups = GROUPS
            .iter()
            .filter_map(|id| groups.iter().find(|group| group.id == *id));
        let labels = groups.flat_map(|group| group.labels.iter().map(|label| (group.id, label)));
        labels.filter(|(_, label)| label.count > 0)
    }

    /// The groups whose places are needed to tell what is locked.
    /// A search looks into those that are folded too.
    pub(super) fn listed_groups(&self, searching: bool) -> impl Iterator<Item = u64> {
        let open = GROUPS.into_iter().filter(|_| self.routes.open);
        open.filter(move |id| searching || self.is_unfolded(*id))
    }

    pub(super) fn is_unfolded(&self, group: u64) -> bool {
        OTHERS.contains(&group) == self.routes.turned.contains(&group)
    }

    fn is_locked(&self, label: u64) -> bool {
        let locked = self.routes.locked.as_ref();
        locked.is_some_and(|(reach, all)| reach.0 == self.map.scene && all.contains(&label))
    }

    /// Looks again at what is locked, once something has changed.
    fn look_at_locks(&mut self, model: &Model) {
        let map = self.map;
        let unlocked = model.account.unlocked(map.scene);
        let (Some(atlas), Some(points)) = (self.routes.atlas(map.scene), unlocked) else {
            self.routes.locked = None;
            return;
        };
        let known = |id: &u64| self.materials().any(|m| m.0 == *id && self.has_places(m));
        let groups = GROUPS.into_iter().filter(known).collect();
        let reach = (map.scene, points.len(), groups);
        if self.routes.locked.as_ref().is_some_and(|l| l.0 == reach) {
            return;
        }
        let locked = self.materials().filter(|m| self.has_places(*m));
        let locked = locked.filter(|(group, label)| {
            !core::is_near(map, self.found(*group, label.id), &atlas.gates, unlocked)
        });
        let locked = locked.map(|(_, label)| label.id).collect();
        self.routes.locked = Some((reach, locked));
    }

    pub(super) fn has_places(&self, (group, label): (u64, &Label)) -> bool {
        !self.found(group, label.id).is_empty()
    }

    pub(super) fn chosen_material(&self) -> Option<(u64, &Label)> {
        let Some(Source::Label(chosen)) = &self.routes.chosen else {
            return None;
        };
        let mut all = self.materials().filter(|_| self.routes.open);
        all.find(|(_, label)| label.id == *chosen)
    }

    fn open_route<'a>(&'a self, model: &'a Model) -> Option<Open<'a>> {
        let source = self.routes.chosen().filter(|_| self.routes.open)?;
        let (name, image, count, targets) = match &source {
            Source::Label(_) => {
                let (_, label) = self.chosen_material()?;
                let count = label.count as usize;
                (label.name.as_str(), label.image.clone(), count, None)
            }
            Source::Notebook(id) => {
                let (listed, _) = self.routes.players.chosen.as_ref()?;
                let route = self.routes.players.route(id).map(|(_, route)| route);
                let image = route.and_then(|route| main_image(route));
                let targets = route.map(|route| &route.targets);
                (listed.title.as_str(), image, 0, targets)
            }
        };
        let guide = model.guide.as_ref();
        let guide = guide.filter(|guide| guide.map == self.map && guide.source == source);
        let (steps, step) = match guide {
            Some(guide) => (&guide.steps[..], Some(guide.step)),
            None => (
                self.routes.steps().map_or(&[][..], |steps| steps),
                self.routes.step,
            ),
        };
        Some(Open {
            source,
            name,
            image,
            count,
            targets,
            steps,
            step,
            guide,
            growing: &self.routes.growing,
        })
    }

    pub(super) fn drawn_route(&mut self, model: &Model, now: Instant) -> Option<draw::Route> {
        let open = self.open_route(model)?;
        let picture = |stop: &Place| {
            let decoded = self.pictures.get(open.image_at(stop.id)?)?;
            decoded.picture.clone()
        };
        let walks = open.steps.iter().enumerate().map(|(i, step)| draw::Walk {
            start: step.start.as_ref().map(|gate| (gate.at, gate.kind)),
            locked: step.locked.as_ref().map(|gate| (gate.at, gate.kind)),
            stops: step
                .stops
                .iter()
                .map(|stop| (stop.at, open.state(stop), open.left(stop), picture(stop)))
                .collect(),
            over: open.is_over(i),
        });
        let (walks, current) = (walks.collect(), open.step);
        let stops = open.steps.iter().flat_map(|step| &step.stops);
        let names: HashSet<_> = stops.filter_map(|stop| open.image_at(stop.id)).collect();
        let names: Vec<_> = names.into_iter().map(str::to_owned).collect();
        for name in names {
            // Among those on display.
            self.picture(&name, now);
        }
        let made = self.routes.made.as_ref();
        Some(draw::Route {
            walks,
            current,
            official: made.is_some_and(|(key, _)| !key.complete),
        })
    }

    /// The step under the mouse: the current one if it is among them.
    pub(super) fn step_at(
        &self,
        model: &Model,
        near: impl Fn([f32; 2]) -> Option<f32>,
    ) -> Option<usize> {
        let open = self.open_route(model)?;
        let steps = open.steps.iter().enumerate().filter_map(|(i, step)| {
            let start = step.start.iter().map(|gate| gate.at);
            let all = start.chain(step.stops.iter().map(|stop| stop.at));
            let away = all.filter_map(&near).min_by(f32::total_cmp)?;
            Some((i, away))
        });
        let nearest = steps.min_by(|a, b| a.1.total_cmp(&b.1));
        nearest.map(|(i, _)| i)
    }

    /// Shows these places whole.
    fn aim(&mut self, places: impl Iterator<Item = [f32; 2]>, animated: bool) {
        let mut corners = [[f32::MAX; 2], [f32::MIN; 2]];
        for at in places {
            for axis in [0, 1] {
                corners[0][axis] = corners[0][axis].min(at[axis]);
                corners[1][axis] = corners[1][axis].max(at[axis]);
            }
        }
        let size = self.bounds.get().size;
        let size = [size.width, size.height].map(|side| (side.as_f32() - 2. * MARGIN).max(50.));
        let zoom = [0, 1].map(|axis| size[axis] / (corners[1][axis] - corners[0][axis]).max(1.));
        if corners[0][0] > corners[1][0] {
            return;
        }
        let to = Camera {
            map: self.map,
            centre: [0, 1].map(|axis| f32::midpoint(corners[0][axis], corners[1][axis])),
            zoom: zoom[0].min(zoom[1]).clamp(farthest(self.map), NEAREST),
        };
        self.go(to, moves::FLIGHT, animated);
        self.follow = false;
    }

    fn aim_at_step(&mut self, step: &Step, animated: bool) {
        let start = step.start.iter().map(|gate| gate.at);
        let stops = step.stops.iter().map(|stop| stop.at);
        self.aim(start.chain(stops), animated);
    }
}

impl Stats {
    /// Gets everything that the route on display needs, a piece at a time.
    pub(super) fn prepare_route(&mut self, model: &Model, cx: &mut Context<Self>) {
        let map = self.map_view.map;
        if !self.map_view.routes.open || !self.settings.images {
            return;
        }
        self.prepare_players(model, cx);
        self.want_stops(model, cx);
        if !self.map_view.routes.atlases.contains_key(&map.scene) {
            let lang = self.settings.language;
            let atlases = &mut self.map_view.routes.atlases;
            atlases.insert(map.scene, Answer::Asked);
            let asked = async move { Atlas::ask(map, lang).map(Arc::new) };
            self.look_for(asked, cx, move |this, found| {
                // The language may have changed since.
                if this.settings.language == lang {
                    let answer = Answer::new(found, "teleport points");
                    this.map_view.routes.atlases.insert(map.scene, answer);
                } else {
                    this.map_view.routes.atlases.remove(&map.scene);
                }
            });
        }
        self.look_for_water(cx);
        self.map_view.look_at_locks(model);
        self.make_route(model, cx);
        self.look_at_growth(model);
        if self.map_view.routes.aim
            && self.map_view.bounds.get().size.width > px(0.)
            && let Some(open) = self
                .map_view
                .open_route(model)
                .filter(|o| !o.steps.is_empty())
        {
            let guided = open.guide.map(|guide| guide.step);
            let steps = match guided {
                Some(step) => &open.steps[step..=step],
                // Those that wait for a teleport point can be at the other end of the world.
                None => {
                    let ready = open.steps.iter().filter(|step| !step.is_locked()).count();
                    &open.steps[..if ready == 0 { open.steps.len() } else { ready }]
                }
            };
            let places = steps.iter().flat_map(|step| {
                let start = step.start.iter().map(|gate| gate.at);
                start.chain(step.stops.iter().map(|stop| stop.at))
            });
            let places: Vec<_> = places.collect();
            let animated = self.animated();
            self.map_view.aim(places.into_iter(), animated);
            self.map_view.routes.aim = false;
        }
    }

    /// The pictures of what the route on display goes to.
    fn want_stops(&mut self, model: &Model, cx: &mut Context<Self>) {
        let names: HashSet<String> = match self.map_view.open_route(model) {
            Some(open) => {
                let targets = open.targets.iter().flat_map(|targets| targets.values());
                let images = targets.filter_map(|target| target.image.clone());
                images.chain(open.image).collect()
            }
            None => return,
        };
        for name in names {
            self.want(&name, cx);
        }
    }

    /// Reads where the water is.
    fn look_for_water(&mut self, cx: &mut Context<Self>) {
        let map = self.map_view.map;
        if self.map_view.routes.water.is_some() || !water::is_known(map) {
            return;
        }
        self.map_view.routes.water = Some(Answer::Asked);
        let read = async move { Water::read(map, get_image()).map(Arc::new) };
        self.look_for(read, cx, move |this, water| {
            this.map_view.routes.water = Some(Answer::new(water, "water on the map"));
        });
    }

    fn look_at_growth(&mut self, model: &Model) {
        let steps = self.map_view.routes.steps();
        let growing = steps.map(|steps| self.growing(model, steps));
        self.map_view.routes.growing = growing.unwrap_or_default();
    }

    /// The stops of the route on display where nothing has grown back.
    fn growing(&self, model: &Model, steps: &[Step]) -> HashSet<u64> {
        let map = self.map_view.map;
        let stops = steps.iter().flat_map(|step| &step.stops);
        let now = Local::now().timestamp_millis();
        match &self.map_view.routes.chosen {
            Some(Source::Label(label)) => core::item_of(*label)
                .map(|item| model.harvest.growing(map, item, stops, now))
                .unwrap_or_default(),
            Some(Source::Notebook(id)) => {
                let Some((_, route)) = self.map_view.routes.players.route(id) else {
                    return HashSet::new();
                };
                let stops = stops.filter_map(|stop| match route.targets.get(&stop.id)?.need {
                    Need::Gather(item, count) => Some((*stop, item, count)),
                    _ => None,
                });
                model
                    .harvest
                    .growing_at(map, &stops.collect::<Vec<_>>(), now)
            }
            None => HashSet::new(),
        }
    }

    pub(super) fn look_for_gates(&mut self, cx: &mut Context<Self>) {
        // The special ones are only asked where the player has some.
        let special = self.map_view.site.special().map(GateKind::Special);
        for kind in GateKind::COMMON
            .into_iter()
            .chain(special.collect::<Vec<_>>())
        {
            if self.map_view.routes.gates.contains_key(&kind) {
                continue;
            }
            self.want(kind.image(), cx);
            let color = self.map_view.picture(kind.image(), Instant::now());
            if let Some(color) = color
                && let Some(gray) = in_gray(&color)
            {
                self.map_view.routes.gates.insert(kind, [color, gray]);
            }
        }
    }

    fn make_route(&mut self, model: &Model, cx: &mut Context<Self>) {
        let view = &self.map_view;
        let map = view.map;
        if let Some(Source::Notebook(id)) = &view.routes.chosen {
            let id = id.clone();
            return self.follow_player_route(model, &id);
        }
        let Some((group, label)) = view.chosen_material() else {
            return;
        };
        let label = label.id;
        let Some(atlas) = view.routes.atlas(map.scene).cloned() else {
            return;
        };
        let places = view.found(group, label);
        let water = view.routes.water.as_ref();
        let water = water.filter(|_| water::is_known(map));
        if places.is_empty() || matches!(water, Some(Answer::Asked)) {
            return;
        }
        let water = water.and_then(Answer::found).cloned();
        let which = (map.scene, label);
        let wanted = !view.filters.complete_routes && atlas.has_official(label);
        let official = view.routes.official.get(&which);
        if wanted && official.is_none() {
            let places = places.to_vec();
            let asked = async move { atlas.ask_official(map, label, &places).map(Arc::new) };
            self.map_view.routes.official.insert(which, Answer::Asked);
            self.look_for(asked, cx, move |this, found| {
                let answer = Answer::new(found, "official route");
                this.map_view.routes.official.insert(which, answer);
            });
            return;
        }
        if wanted && matches!(official, Some(Answer::Asked)) {
            return;
        }
        let official = official.filter(|_| wanted).and_then(Answer::found).cloned();
        let unlocked = model.account.unlocked(map.scene);
        let key = Key {
            scene: map.scene,
            source: Source::Label(label),
            complete: official.is_none(),
            unlocked: unlocked.map(|points| points.len()),
            water: water.is_some(),
        };
        if view.routes.made.as_ref().is_some_and(|made| made.0 == key) {
            return;
        }
        let (places, unlocked) = (places.to_vec(), unlocked.cloned());
        let asked = async move {
            let (unlocked, water) = (unlocked.as_ref(), water.as_deref());
            match official {
                Some(steps) => atlas.start(map, &steps, unlocked, water),
                None => core::compute(map, &places, &atlas.gates, unlocked, water),
            }
        };
        let before = view.routes.made.as_ref().map(|made| &made.0);
        let other_way = before
            .is_some_and(|before| before.source == key.source && before.complete != key.complete);
        self.map_view.routes.made = Some((key.clone(), None));
        self.look_for(asked, cx, move |this, steps| {
            let routes = &mut this.map_view.routes;
            if let Some((made, waiting)) = &mut routes.made
                && *made == key
            {
                // The guide only changes its way when the player asks for the other one: not
                // when they unlock a teleport point.
                let mut model = this.engine.model();
                let stops = steps.iter().flat_map(|step| &step.stops);
                let now = Local::now().timestamp_millis();
                let growing = core::item_of(label)
                    .map(|item| model.harvest.growing(map, item, stops, now))
                    .unwrap_or_default();
                let guide = model.guide.as_mut().filter(|_| other_way);
                let guide = guide.filter(|g| g.map.scene == key.scene && g.source == key.source);
                if let Some(guide) = guide {
                    guide.leave_out(growing);
                    guide.change(steps.clone());
                    model.touch();
                }
                *waiting = Some(steps.into());
                routes.step = None;
                drop(model);
                this.change_blocks();
            }
        });
    }

    /// The steps of a player's route, for the teleport points of this one: nothing to look for.
    fn follow_player_route(&mut self, model: &Model, id: &str) {
        let routes = &self.map_view.routes;
        let map = self.map_view.map;
        let Some((atlas, (_, route))) = routes.atlas(map.scene).zip(routes.players.route(id))
        else {
            return;
        };
        let unlocked = model.account.unlocked(map.scene);
        let key = Key {
            scene: map.scene,
            source: Source::Notebook(id.to_owned()),
            complete: true,
            unlocked: unlocked.map(|points| points.len()),
            water: false,
        };
        if routes.made.as_ref().is_none_or(|made| made.0 != key) {
            let steps = atlas.follow(map, route.walks(map), unlocked);
            self.map_view.routes.made = Some((key, Some(steps.into())));
        }
    }

    pub(super) fn look_for<T: Send + 'static>(
        &self,
        asked: impl Future<Output = T> + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, T) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(asked).await;
            let _ = this.update(cx, |this, cx| {
                then(this, found);
                cx.notify();
            });
        })
        .detach();
    }

    /// The two halves of the page.
    pub(super) fn map_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().routes;
        let open = self.map_view.routes.open;
        let tab = |name, routes: bool| {
            chip(name, open == routes)
                .flex_1()
                .justify_center()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.map_view.routes.open = routes;
                    this.map_view.chosen = None;
                    this.map_view.routes.aim = routes;
                    this.change_blocks();
                    this.reset_search(window, cx);
                    cx.notify();
                }))
        };
        let tabs = vec![tab(text.map, false), tab(text.routes, true)];
        div()
            .flex_shrink_0()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::border())
            .child(choices("map-tabs", tabs))
    }

    /// Every material, those of the goals first.
    pub(super) fn material_rows(
        &self,
        model: &Model,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let text = self.text();
        if !self.settings.images {
            return vec![note(text.routes.no_images)];
        }
        let view = &self.map_view;
        if !query.is_empty() {
            let found = view.materials();
            let found = found.filter(|(_, label)| label.name.to_lowercase().contains(query));
            let rows: Vec<_> = found
                .map(|(_, label)| self.material_row(model, label, None, cx))
                .collect();
            return if rows.is_empty() {
                vec![note(text.map.nothing_found)]
            } else {
                rows
            };
        }
        let mut rows = Vec::new();
        let guided = model.guide.as_ref().filter(|guide| guide.map == view.map);
        let guided = guided.and_then(|guide| {
            let mut all = view.materials();
            all.find(|(_, label)| guide.source == Source::Label(label.id))
        });
        if let Some((_, label)) = guided {
            rows.push(menu_heading(text.routes.under_way).into_any_element());
            rows.push(self.material_row(model, label, None, cx));
        }
        let favorites = &self.settings.map.favorite_labels;
        let favorites = view
            .materials()
            .filter(|(_, label)| favorites.contains(&label.id));
        let favorites: Vec<_> = favorites.collect();
        if !favorites.is_empty() {
            rows.push(menu_heading(text.routes.favorites).into_any_element());
        }
        for (_, label) in favorites {
            rows.push(self.row_of("favorite", model, label, None, cx));
        }
        let missing = missing(model, core::is_gathered);
        if !missing.is_empty() && view.official().is_some() {
            rows.push(menu_heading(text.routes.goals).into_any_element());
        }
        for (item, count) in missing {
            let mut all = view.materials();
            match all.find(|(_, label)| core::item_of(label.id) == Some(item)) {
                Some((_, label)) => rows.push(self.material_row(model, label, Some(count), cx)),
                None if view.official().is_some() => rows.push(self.absent_row(item, count)),
                None => {}
            }
        }
        let groups = view.official().map_or(&[][..], |official| &official.groups);
        for id in GROUPS {
            let Some(group) = groups.iter().find(|group| group.id == id) else {
                continue;
            };
            let light = view.light(Toggle::Materials(id));
            rows.push(self.fold_row(id, group.name.clone().into(), light, cx));
            if light.on > 0. || light.moves() {
                let labels = group.labels.iter().filter(|label| label.count > 0);
                let mut labels: Vec<_> = labels.collect();
                labels.sort_by_key(|label| view.is_locked(label.id));
                let full = labels.len() as f32 * ROW;
                let labels = labels.into_iter().enumerate();
                let lines = labels.map(|(i, label)| {
                    slide(light.line(i), self.material_row(model, label, None, cx))
                });
                let block = v_flex().flex_shrink_0().children(lines);
                rows.push(unfold(light, block, (full, view.room())));
            }
        }
        rows
    }

    fn fold_row(
        &self,
        id: u64,
        name: SharedString,
        light: Light,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lead = site::chevron(light);
        menu_row(format!("route-group-{id}"), name.clone(), lead, false)
            .flex_shrink_0()
            .child(div().flex_1().min_w_0().truncate().child(name))
            .on_click(cx.listener(move |this, _, _, cx| this.switch(Toggle::Materials(id), cx)))
            .into_any_element()
    }

    pub(super) fn unfold_materials(&mut self, id: u64, cx: &mut Context<Self>) {
        let turned = &mut self.map_view.routes.turned;
        if !turned.remove(&id) {
            turned.insert(id);
        }
        cx.notify();
    }

    /// `missing`: how many a goal still needs.
    fn material_row(
        &self,
        model: &Model,
        label: &Label,
        missing: Option<u64>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let guide = model.guide.as_ref();
        let guided = guide.is_some_and(|guide| guide.source == Source::Label(label.id));
        let kind = match missing {
            _ if guided => "under-way",
            Some(_) => "goal",
            None => "material",
        };
        self.row_of(kind, model, label, missing, cx)
    }

    /// `kind`: which list it is in.
    fn row_of(
        &self,
        kind: &'static str,
        model: &Model,
        label: &Label,
        missing: Option<u64>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let id = label.id;
        let guide = model.guide.as_ref();
        let guide = guide
            .filter(|guide| guide.map == self.map_view.map && guide.source == Source::Label(id));
        let detail = match (guide, missing) {
            (Some(guide), _) => {
                let (done, all) = guide.progress();
                small_text(text.gathered(done, all))
            }
            (None, Some(count)) => {
                small_text(text.missing_items(count)).text_color(theme::accent())
            }
            (None, None) => small_text(text.to_gather(label.count as usize)),
        };
        press(format!("route-{kind}-{id}"), label.name.clone())
            .h(px(ROW))
            .flex_shrink_0()
            .px_2()
            .gap(px(10.))
            .rounded(px(6.))
            .hover(|style| style.bg(theme::hover()))
            .child(label_picture(label.image.as_deref(), 30.))
            .child(two_lines(label.name.clone(), detail))
            .children(self.map_view.is_locked(id).then(|| {
                let tip = text.routes.to_unlock;
                div()
                    .id(format!("route-{kind}-{id}-locked"))
                    .flex_shrink_0()
                    .child(menu_icon(IconName::Lock))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.map_view.routes.forget_failures();
                this.map_view.routes.choose(Source::Label(id));
                this.change_blocks();
                cx.notify();
            }))
            .into_any_element()
    }

    /// A material of the goals that grows in another world.
    fn absent_row(&self, item: u64, count: u64) -> AnyElement {
        let text = self.text();
        let name = self.names.material(item).unwrap_or_default().to_owned();
        let detail = format!("{} · {}", text.missing_items(count), text.routes.not_here);
        h_flex()
            .h(px(ROW))
            .flex_shrink_0()
            .px_2()
            .gap(px(10.))
            .opacity(0.6)
            .child(picture("materials", item).size(px(30.)).flex_shrink_0())
            .child(two_lines(name, small_text(detail)))
            .into_any_element()
    }

    /// The column of a route: what it is, the guide, then its steps.
    pub(super) fn route_side(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let open = self.map_view.open_route(model)?;
        let back = press("route-back", text.routes.all)
            .h(px(44.))
            .flex_shrink_0()
            .px_4()
            .gap_2()
            .border_b_1()
            .border_color(theme::border())
            .hover(|style| style.bg(theme::hover()))
            .child(menu_icon(IconName::ChevronLeft))
            .child(text.routes.all)
            .on_click(cx.listener(|this, _, _, cx| {
                this.map_view.routes.leave();
                this.change_blocks();
                cx.notify();
            }));
        let count = match open.guide.map(Guide::progress) {
            Some((done, all)) => text.gathered(done, all),
            None if open.steps.is_empty() && open.count == 0 => String::new(),
            None if open.steps.is_empty() => text.to_gather(open.count),
            None => {
                let stops = open.steps.iter().flat_map(|step| &step.stops);
                let all = stops.map(|stop| open.size(stop)).sum();
                let all = if open.is_harvest() {
                    text.to_gather(all)
                } else {
                    text.things(all)
                };
                format!("{all} · {}", text.steps(open.steps.len()))
            }
        };
        let head = h_flex()
            .flex_shrink_0()
            .px_4()
            .pt_4()
            .pb_3()
            .gap_3()
            .child(label_picture(open.image.as_deref(), 38.))
            .child(two_lines(open.name.to_owned(), small_text(count)))
            .children(self.favorite_button(cx));
        let player = self.map_view.routes.players.chosen.as_ref();
        let credit = player
            .map(|(listed, route)| self.player_credit(listed, route.found().map(|route| &**route)));
        let steps = open.steps.iter().enumerate();
        let blocks = self.blocks();
        let rows = steps.map(|(i, step)| {
            let row = self.step_row(&open, i, step, cx);
            slide(blocks.step(i), row).into_any_element()
        });
        let rows: Vec<_> = rows.collect();
        let waiting = rows.is_empty().then(|| self.waiting());
        Some(
            v_flex()
                .w(px(LIST_WIDTH))
                .h_full()
                .flex_shrink_0()
                .border_r_1()
                .border_color(theme::border())
                .child(back)
                .child(head)
                .children(credit)
                .children(self.sources(&open, cx))
                .children(self.guide_switch(&open, model.linked(), cx))
                .child(
                    div().flex_1().min_h_0().child(
                        v_flex()
                            .size_full()
                            .p(px(6.))
                            .children(waiting)
                            .children(rows)
                            .overflow_y_scrollbar(),
                    ),
                ),
        )
    }

    fn waiting(&self) -> AnyElement {
        let text = self.text().routes;
        let view = &self.map_view;
        let player = view.routes.players.chosen.as_ref();
        if player.is_some_and(|(_, route)| matches!(route, Answer::Failed)) {
            return note(text.site_failed);
        }
        let failed = matches!(
            view.routes.atlases.get(&view.map.scene),
            Some(Answer::Failed)
        ) || view
            .chosen_material()
            .is_some_and(|(group, _)| view.has_failed(group));
        note(match () {
            () if !self.settings.images => text.no_images,
            () if failed => text.failed,
            () => text.loading,
        })
    }

    /// The official route or Aaru's own, and what it is.
    fn sources(&self, open: &Open, cx: &mut Context<Self>) -> Option<Div> {
        let Source::Label(label) = open.source else {
            return None;
        };
        let text = self.text().routes;
        let routes = &self.map_view.routes;
        let (key, _) = routes.made.as_ref()?;
        let atlas = routes.atlas(key.scene)?;
        let source = |name, complete: bool| {
            chip(name, key.complete == complete)
                .flex_1()
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let view = &mut this.map_view;
                    view.routes.forget_failures();
                    if view.filters.complete_routes != complete {
                        view.filters.complete_routes = complete;
                        view.routes.aim = true;
                    }
                    this.keep_filters(cx);
                }))
        };
        let both = atlas.has_official(label).then(|| {
            let chips = vec![source(text.official, false), source(text.complete, true)];
            choices("route-source", chips)
        });
        let detail = match (both.is_some(), key.complete) {
            (false, _) => text.no_official,
            (true, false) => text.official_detail,
            (true, true) => text.complete_detail,
        };
        let unknown = key.unlocked.is_none().then_some(text.not_known);
        Some(
            v_flex()
                .flex_shrink_0()
                .px_4()
                .pb_3()
                .gap_2()
                .children(both)
                .child(small(detail).whitespace_normal())
                .children(unknown.map(|text| small(text).whitespace_normal())),
        )
    }

    fn guide_switch(&self, open: &Open, linked: bool, cx: &mut Context<Self>) -> Option<Div> {
        if open.steps.is_empty() || !(overlay::AVAILABLE || self.settings.streaming.on) {
            return None;
        }
        // Without the game, there is nobody to guide.
        if open.guide.is_none() && !linked {
            return None;
        }
        let text = self.text().routes;
        // Off, nothing shows in game: the guide comes back with it.
        let shown = self.settings.overlay_chests.on;
        let detail = if shown {
            text.guide_detail
        } else {
            text.guide_off
        };
        let switch = Switch::new("route-guide")
            .accessibility_label(text.guide)
            .checked(shown && open.guide.is_some())
            .disabled(!shown)
            .on_change(cx.listener(|this, on: &bool, _, cx| this.set_guide(*on, cx)));
        let guide = h_flex()
            .flex_shrink_0()
            .px_4()
            .py_2()
            .gap_2()
            .justify_between()
            .border_b_1()
            .border_color(theme::border())
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .when(!shown, |this| this.opacity(0.5))
                            .child(text.guide),
                    )
                    .child(small(detail)),
            )
            .child(switch);
        Some(
            v_flex()
                .flex_shrink_0()
                .border_t_1()
                .border_color(theme::border())
                .children(self.in_game(cx))
                .child(guide),
        )
    }

    fn set_guide(&mut self, on: bool, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let mut model = engine.model();
        let view = &self.map_view;
        let atlas = view.routes.atlas(view.map.scene).cloned();
        let steps = view.routes.steps().cloned();
        let open = view.open_route(&model).map(|open| {
            let item = match open.source {
                Source::Label(label) => core::item_of(label),
                Source::Notebook(_) => None,
            };
            let targets = open.targets.cloned().unwrap_or_default();
            (open.source, open.name.to_owned(), open.image, item, targets)
        });
        if on && let (Some(atlas), Some(open), Some(steps)) = (atlas, open, steps) {
            let (source, name, image, item, targets) = open;
            let mut guide = Guide::new(view.map, atlas, source, item, name, image, steps.to_vec());
            guide.targets = targets;
            guide.leave_out(view.routes.growing.clone());
            guide.follow(model.world.player);
            match view.routes.step {
                Some(step) => guide.choose(step),
                None => guide.start(),
            }
            model.guide = Some(guide);
            model.touch();
            drop(model);
            self.map_view.routes.players.remember_guided();
            self.open_overlay(cx);
        } else if let Some(guide) = model.guide.take() {
            // Stopped from the list, it may not be the route on display.
            if view.map == guide.map && view.routes.is_chosen(&guide.source) {
                self.map_view.routes.step = Some(guide.step);
            }
            model.touch();
        }
        cx.notify();
    }

    /// Above the list: the route followed in game, to stop it without looking for it.
    pub(super) fn guide_row(&self, model: &Model, cx: &mut Context<Self>) -> Option<Div> {
        let guide = model.guide.as_ref();
        let shown = self.settings.overlay_chests.on;
        let guide = guide.filter(|guide| shown && guide.over.is_none())?;
        let text = self.text().routes;
        let step = self.text().step_of(guide.step + 1, guide.steps.len());
        let stop = Button::new("stop-guide")
            .framed()
            .label(text.stop)
            .tooltip(text.stop_guide)
            .on_click(cx.listener(|this, _, _, cx| this.set_guide(false, cx)));
        Some(
            h_flex()
                .flex_shrink_0()
                .px_4()
                .py_2()
                .gap_2()
                .border_b_1()
                .border_color(theme::border())
                .child(label_picture(guide.image.as_deref(), 28.))
                .child(two_lines(guide.name.clone(), small_text(step)))
                .child(stop),
        )
    }

    /// The step on display, which is also the one of the guide.
    pub(super) fn choose_step(&mut self, step: usize, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let mut model = engine.model();
        let guided = self
            .map_view
            .open_route(&model)
            .is_some_and(|open| open.guide.is_some());
        if guided && let Some(guide) = &mut model.guide {
            if guide.step != step {
                guide.choose(step);
            }
            model.touch();
        }
        self.map_view.routes.step = Some(step);
        cx.notify();
    }

    fn step_row(
        &self,
        open: &Open,
        index: usize,
        step: &Step,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let (current, over) = (open.step == Some(index), open.is_over(index));
        let floor = self.map_view.routes.atlas(self.map_view.map.scene);
        let floor = floor.map_or("", |atlas| atlas.floor(step.stops[0].floor));
        let floor = Some(floor).filter(|floor| !floor.is_empty());
        let start = step.start.as_ref();
        // The end of a line does not narrow the other one.
        let line = |text: Div, end: Option<_>| {
            let end = end.map(|end: AnyElement| div().flex_shrink_0().child(end));
            h_flex()
                .gap_2()
                .child(text.flex_1().min_w_0().truncate())
                .children(end)
        };
        let empty = |stop: &Place| open.state(stop) == draw::Stop::Empty;
        let detail = match (start, floor) {
            _ if over && step.stops.iter().all(empty) => text.routes.growing,
            // The icon tells the rest.
            (Some(_), Some(floor)) => floor,
            (Some(gate), None) => text.routes.gate(gate.kind),
            (None, _) if step.is_locked() => text.routes.start_locked,
            (None, _) => text.routes.no_start,
        };
        let number = step_number(index, over, current);
        let left = step.stops.iter().filter(|stop| over || open.is_left(stop));
        let left = left.map(|stop| match open.guide {
            Some(guide) if !over => guide.left(stop.id),
            _ => open.size(stop),
        });
        let title = if open.is_harvest() {
            text.to_gather(left.sum())
        } else {
            text.things(left.sum())
        };
        // The one that it starts from, or the one to unlock.
        let gate = start.or(step.locked.as_ref()).map(|gate| {
            let icon = label_picture(Some(gate.kind.image()), 24.);
            div()
                .flex_shrink_0()
                .when(start.is_none(), |this| this.opacity(0.6))
                .child(icon)
        });
        let locked = step.locked.as_ref().filter(|_| !over).map(|_| {
            let tip = if step.is_locked() {
                text.routes.too_far
            } else {
                text.routes.locked
            };
            div()
                .id(("route-locked", index))
                .flex_shrink_0()
                .child(menu_icon(IconName::Lock))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .into_any_element()
        });
        press(
            ("route-step", index),
            text.step_of(index + 1, open.steps.len()),
        )
        .selected(current)
        .h(px(ROW))
        .flex_shrink_0()
        .px_2()
        .gap(px(10.))
        .rounded(px(6.))
        .when(current, |this| this.bg(theme::selected()))
        .when(over || step.is_locked(), |this| this.opacity(0.55))
        .hover(|style| style.bg(theme::hover()))
        .child(number)
        .children(gate)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(line(
                    div().child(title),
                    Some(small_text(format!("{:.0}\u{a0}m", step.length)).into_any_element()),
                ))
                .child(line(small_text(detail.to_owned()), locked)),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.choose_step(index, cx);
            let engine = this.engine.clone();
            let model = engine.model();
            let step = this.map_view.open_route(&model);
            let step = step.and_then(|open| open.steps.get(index).cloned());
            if let Some(step) = step {
                let animated = this.animated();
                this.map_view.aim_at_step(&step, animated);
            }
        }))
    }
}

/// What the goals still need among these items, the most first.
pub(super) fn missing(model: &Model, wanted: impl Fn(u64) -> bool) -> Vec<(u64, u64)> {
    let mut all: BTreeMap<u64, u64> = BTreeMap::new();
    for (_, plan) in model.plans() {
        for need in plan.missing().filter(|need| wanted(need.item)) {
            *all.entry(need.item).or_default() += need.missing();
        }
    }
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    all
}

pub(super) fn note(text: &'static str) -> AnyElement {
    div()
        .p_2()
        .child(small(text).whitespace_normal())
        .into_any_element()
}

pub(super) fn two_lines(title: String, detail: Div) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .child(div().truncate().child(title))
        .child(detail.truncate())
}

pub(super) fn label_picture(image: Option<&str>, size: f32) -> AnyElement {
    let image = image.and_then(|image| {
        let (folder, name) = image.split_once('/')?;
        let known = [LABELS, "materials", "monsters"];
        let folder = known.into_iter().find(|known| *known == folder)?;
        Some((folder, name))
    });
    let place = h_flex().size(px(size)).flex_shrink_0().justify_center();
    match image {
        Some((folder, name)) => place.child(picture(folder, name).size(px(size))),
        None => place.child(menu_icon(IconName::MapPin)),
    }
    .into_any_element()
}

/// As the game shows a teleport point that is still locked: gray, and darker.
fn in_gray(picture: &draw::Picture) -> Option<draw::Picture> {
    let mut pixels = picture.as_bytes(0)?.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let light = pixel[..3].iter().map(|v| u32::from(*v)).sum::<u32>() / 3;
        pixel[..3].fill((light * 3 / 5) as u8);
    }
    let side = u32::try_from(picture.size(0).width.0).ok()?;
    let frame = images::drawn(side, pixels)?;
    Some(Arc::new(RenderImage::new([frame])))
}

/// In a disc, or a check once it is over.
fn step_number(index: usize, over: bool, current: bool) -> Div {
    let number = h_flex()
        .size(px(NUMBER))
        .flex_shrink_0()
        .justify_center()
        .rounded_full()
        .border_1()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD);
    match (over, current) {
        (true, _) => number.border_color(theme::green()).child(
            Icon::new(IconName::Check)
                .size(px(12.))
                .text_color(theme::green()),
        ),
        (_, true) => number
            .border_color(theme::accent())
            .bg(theme::accent())
            .text_color(theme::background())
            .child((index + 1).to_string()),
        _ => number
            .border_color(theme::muted())
            .child((index + 1).to_string()),
    }
}
