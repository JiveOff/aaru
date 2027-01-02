//! Asking for the routes, and making them.

use std::sync::Arc;

use aaru_core::map::guide::{Need, Source};
use aaru_core::map::routes::{Atlas, Kind as GateKind, Step};
use aaru_core::map::water::Water;
use aaru_core::map::{routes as core, water};

use super::{Answer, Key, in_gray};
use crate::assets::get_image;
use crate::view::map::*;

impl Stats {
    pub(in crate::view::map) fn prepare_route(&mut self, model: &Model, cx: &mut Context<Self>) {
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
        self.guide_soon(cx);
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
    pub(super) fn growing(&self, model: &Model, steps: &[Step]) -> HashSet<u64> {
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
                let (mut items, mut enemies) = (Vec::new(), Vec::new());
                for stop in stops {
                    match route.targets.get(&stop.id).map(|target| target.need) {
                        Some(Need::Gather(item, count)) => items.push((*stop, item, count)),
                        Some(Need::Beat(enemy, count)) => enemies.push((*stop, enemy, count)),
                        _ => {}
                    }
                }
                let mut gone = model.harvest.growing_at(map, &items, now);
                gone.extend(model.camps.stops(map, &enemies, model.clock(now)));
                gone
            }
            None => HashSet::new(),
        }
    }

    pub(in crate::view::map) fn look_for_gates(&mut self, cx: &mut Context<Self>) {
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
                    guide.complete = Some(key.complete);
                    model.keep_route();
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

    pub(in crate::view::map) fn look_for<T: Send + 'static>(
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
}
