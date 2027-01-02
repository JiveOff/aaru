//! Farming routes: which material, its steps, and the guide over the game.

mod making;
mod materials;
mod steps;
mod unfinished;

use std::sync::Arc;

use aaru_core::map::guide::{Guide, Need, Source, Target};
use aaru_core::map::routes::{Atlas, Kind as GateKind, ORES, SPECIALTIES, Step};
use aaru_core::map::unfinished::Unfinished;
use aaru_core::map::water::Water;
use aaru_core::map::{Label, Place, routes as core};
use aaru_core::online::images::LABELS;

pub(super) use self::materials::missing;
use super::players::{Players, main_image};
use super::*;
use crate::view::settings::choices;

/// Of the site: other plants, food and wood.
const OTHERS: [u64; 2] = [60, 173];

const GROUPS: [u64; 4] = [SPECIALTIES, ORES, OTHERS[0], OTHERS[1]];

pub(super) const ROW: f32 = 44.;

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

type Official = Arc<Vec<Vec<Place>>>;

/// What a route depends on.
#[derive(Clone, PartialEq, Eq)]
struct Key {
    scene: u64,
    source: Source,
    /// Aaru's own, and not the site's.
    complete: bool,
    unlocked: Option<usize>,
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
    chosen: Option<Source>,
    pub(super) players: Players,
    /// Of Teyvat. `None` until a route needs it.
    water: Option<Answer<Arc<Water>>>,
    /// `None` while it is being made.
    made: Option<(Key, Option<Rc<[Step]>>)>,
    step: Option<usize>,
    /// The guide has to start once the steps are known.
    pub(super) resumes: bool,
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
        self.resumes = false;
    }

    pub(super) fn forget_failures(&mut self) {
        self.atlases.retain(|_, a| !matches!(a, Answer::Failed));
        self.official.retain(|_, a| !matches!(a, Answer::Failed));
        self.water.take_if(|water| matches!(water, Answer::Failed));
        self.players.forget_failures();
        self.close_forgotten();
    }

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

    pub(super) fn author(&self) -> Option<&str> {
        let chosen = self.players.chosen.as_ref().filter(|_| self.open)?;
        Some(chosen.0.author())
    }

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
    guide: Option<&'a Guide>,
    /// How far the player went, once it is begun.
    kept: Option<&'a Unfinished>,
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

    fn size(&self, stop: &Place) -> usize {
        let target = self.targets.and_then(|targets| targets.get(&stop.id));
        match target.map(|target| target.need) {
            Some(Need::Gather(_, count) | Need::Beat(_, count) | Need::Pass(count)) => count,
            Some(Need::Reach) => 0,
            None => 1,
        }
    }

    /// The same, without those already gathered.
    fn left(&self, stop: &Place) -> usize {
        match self.guide {
            Some(guide) if guide.is_left(stop.id) => guide.left(stop.id),
            Some(_) => self.size(stop),
            None => {
                let taken = self.kept.and_then(|kept| kept.stops.taken.get(&stop.id));
                let taken = taken.filter(|_| self.is_left(stop));
                self.size(stop).saturating_sub(taken.copied().unwrap_or(0))
            }
        }
    }

    fn progress(&self) -> Option<(usize, usize)> {
        if let Some(guide) = self.guide {
            return Some(guide.progress());
        }
        self.kept.filter(|_| !self.steps.is_empty())?;
        let stops = self.steps.iter().flat_map(|step| &step.stops);
        let all: usize = stops.clone().map(|stop| self.size(stop)).sum();
        let left = stops.filter(|stop| self.is_left(stop));
        let left: usize = left.map(|stop| self.left(stop)).sum();
        Some((all - left, all))
    }

    fn was_done(&self, stop: &Place) -> bool {
        self.kept
            .is_some_and(|kept| kept.stops.done.contains(&stop.id))
    }

    /// There are only things to gather.
    fn is_harvest(&self) -> bool {
        self.targets.is_none_or(|targets| {
            let mut all = targets.values();
            all.all(|target| !matches!(target.need, Need::Beat(..) | Need::Pass(_)))
        })
    }

    fn state(&self, stop: &Place) -> draw::Stop {
        match self.guide {
            _ if self.is_left(stop) => draw::Stop::Left,
            Some(guide) if guide.is_done(stop.id) => draw::Stop::Done,
            None if self.was_done(stop) => draw::Stop::Done,
            _ => draw::Stop::Empty,
        }
    }

    fn is_left(&self, stop: &Place) -> bool {
        match self.guide {
            Some(guide) => guide.is_left(stop.id),
            None => {
                let absent = |kept: &Unfinished| kept.stops.absent.contains(&stop.id);
                !self.growing.contains(&stop.id)
                    && !self.was_done(stop)
                    && !self.kept.is_some_and(absent)
            }
        }
    }
}

impl MapView {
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
        let kept = model.unfinished.of(&source, self.map.scene);
        let (steps, step) = match guide {
            Some(guide) => (&guide.steps[..], Some(guide.step)),
            None => {
                let steps = self.routes.steps().map_or(&[][..], |steps| steps);
                let next = kept.and_then(|kept| kept.stops.next);
                let is_next = |step: &Step| step.stops.iter().any(|stop| Some(stop.id) == next);
                let step = self.routes.step;
                (steps, step.or_else(|| steps.iter().position(is_next)))
            }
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
            kept,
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
            start_layers: step
                .start
                .as_ref()
                .filter(|gate| gate.floor != 0)
                .map(|gate| self.floors.shows(gate.floor)),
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

    /// A player's route does not tell the floor of its stops: the one of the teleport point
    /// that its author chose, then.
    fn floor_of_step(&self, model: &Model, step: usize) -> Option<u64> {
        let open = self.open_route(model)?;
        let step = open.steps.get(step)?;
        let floor = match open.source {
            Source::Label(_) => step.stops[0].floor,
            Source::Notebook(_) => step.locked.as_ref().or(step.start.as_ref())?.floor,
        };
        (floor != 0).then_some(floor)
    }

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
