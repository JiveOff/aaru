//! The list beside the map: what is shown, and what is left.

use aaru_core::map::Kind as ChestKind;
use aaru_core::map::world::{Challenge, Chest, Progress, State};

use super::camera::Camera;
use super::cards::kind_picture;
use super::moves::{Layer, Toggle};
use super::{AROUND, Chosen, draw, moves, spot};
use crate::view::motion::slide;
use crate::view::*;

const LISTED: usize = 6;

/// By the game itself, and left to take.
enum Seen<'a> {
    Chest(&'a Chest),
    Task(&'a Challenge),
}

impl Seen<'_> {
    fn which(&self) -> Chosen {
        match self {
            Self::Chest(chest) => Chosen::Chest(chest.group, chest.config),
            Self::Task(task) => Chosen::Challenge(task.group, task.config),
        }
    }

    fn layer(&self) -> Layer {
        match self {
            Self::Chest(chest) => Layer::Chests(chest.kind),
            Self::Task(task) => Layer::Puzzle(task.task.label()),
        }
    }

    fn place(&self) -> [f32; 3] {
        match self {
            Self::Chest(chest) => chest.at,
            Self::Task(task) => task.place(),
        }
    }
}

/// What a yellow number counts.
#[derive(Clone, Copy, Debug)]
pub(super) enum Sought {
    All,
    Chests(ChestKind),
    /// By kind on the official map.
    Puzzle(u64),
}

impl Stats {
    pub(super) fn map_side(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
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
    pub(super) fn in_game(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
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
        let view = &self.map_view;
        let chests = view.map.to_take(&model.world.chests, from).into_iter();
        let chests = chests.filter(|(c, _)| view.shows(c.kind, Some(c.shown())));
        let chests = chests.map(|(chest, away)| (away, Seen::Chest(chest)));
        let tasks = model.world.challenges.iter();
        let tasks = tasks.filter(|c| c.scene == view.map.scene && c.progress != Progress::Done);
        let tasks = tasks.map(|c| {
            let away = from.map(|from| view.map.distance(from, view.map.place(c.place())));
            (away, Seen::Task(c))
        });
        let mut left: Vec<_> = chests.chain(tasks).collect();
        left.sort_by(|a, b| a.0.unwrap_or_default().total_cmp(&b.0.unwrap_or_default()));
        let mut rows = Vec::new();
        // They are seen while playing: without the game, only those already saved.
        if model.linked() || !left.is_empty() {
            let count = (!left.is_empty()).then(|| self.to_take_pill(left.len(), Sought::All, cx));
            let heading = h_flex()
                .items_end()
                .pr_2()
                .child(div().flex_1().child(menu_heading(text.nearest)))
                .children(count.map(|pill| div().pb(px(4.)).child(pill)));
            rows.push(heading.into_any_element());
        }
        if model.linked() && left.is_empty() {
            let nothing = v_flex()
                .px_2()
                .gap_1()
                .child(div().text_color(theme::secondary()).child(text.none_left))
                .child(small(text.none_left_detail));
            rows.push(nothing.into_any_element());
        }
        let left = left.into_iter().take(LISTED);
        rows.extend(left.map(|(away, seen)| self.seen_row(&seen, away, cx).into_any_element()));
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
        rows.extend(self.arriving(self.puzzle_rows(cx)));
        rows.push(menu_heading(text.states).into_any_element());
        rows.extend(self.state_rows(model, cx));
        rows
    }

    fn arriving(&self, rows: Vec<AnyElement>) -> Vec<AnyElement> {
        let light = self.map_view.light(Toggle::Official);
        let rows = rows.into_iter().enumerate();
        rows.map(|(i, row)| slide(light.line(i), row).into_any_element())
            .collect()
    }

    fn state_rows(&self, model: &Model, cx: &mut Context<Self>) -> [AnyElement; 4] {
        let text = self.text().map;
        [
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

    pub(super) fn likely_opened(&self, model: &Model) -> Option<String> {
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

    fn kind_row(
        &self,
        kind: ChestKind,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let seen = model.world.chests.iter();
        let seen = seen.filter(|c| c.kind == kind && c.scene == self.map_view.map.scene);
        let opened = seen.clone().filter(|c| c.state == State::Opened).count();
        let to_take = seen.clone().filter(|c| !c.shown().is_opened()).count();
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
        let row = self.filter_line(
            format!("map-{kind:?}"),
            Toggle::Layer(Layer::Chests(kind)),
            kind_picture(kind),
            self.kind_name(kind),
            (
                (to_take > 0).then_some((to_take, Sought::Chests(kind))),
                Some(self.found_among(found, count)),
            ),
            cx,
        );
        Some(row)
    }

    /// Such as "569 / 1,131", or only the second number when nothing is found.
    pub(super) fn found_among(&self, found: usize, all: usize) -> String {
        let number = |count: usize| self.text().number(count as f64);
        match found {
            0 => number(all),
            _ => format!("{} / {}", number(found), number(all)),
        }
    }

    pub(super) fn filter_row(
        &self,
        id: impl Into<SharedString>,
        toggle: Toggle,
        lead: impl IntoElement,
        label: impl Into<SharedString>,
        count: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.filter_line(id, toggle, lead, label, (None, count), cx)
    }

    fn filter_line(
        &self,
        id: impl Into<SharedString>,
        toggle: Toggle,
        lead: impl IntoElement,
        label: impl Into<SharedString>,
        (to_take, count): (Option<(usize, Sought)>, Option<String>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = self.map_view.light(toggle).on;
        let lead = h_flex().size(px(20.)).justify_center().child(lead);
        let label = label.into();
        menu_row(id.into(), label.clone(), lead, false)
            .opacity(0.45 + 0.55 * on)
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(to_take.map(|(count, sought)| self.to_take_pill(count, sought, cx)))
            .children(count.map(small_text))
            .child(eye(on))
            .on_click(cx.listener(move |this, _, _, cx| this.switch(toggle, cx)))
            .into_any_element()
    }

    /// Of what the game itself has shown, and that is left to take. A click shows it on the map.
    pub(super) fn to_take_pill(
        &self,
        count: usize,
        sought: Sought,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tip = self.text().map.show_seen;
        press(format!("seen-{sought:?}"), tip)
            .flex_shrink_0()
            .justify_center()
            .min_w(px(16.))
            .h(px(16.))
            .px(px(4.))
            .rounded_full()
            .bg(theme::yellow())
            .hover(|style| style.bg(theme::yellow().blend(white().opacity(0.35))))
            .text_color(rgb(0x111315))
            .text_size(px(11.))
            .line_height(px(16.))
            .font_weight(FontWeight::BOLD)
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .child(self.text().number(count as f64))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.show_seen(sought, cx);
            }))
    }

    /// Everything that goes with a yellow number, in the window at once.
    fn show_seen(&mut self, sought: Sought, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let model = engine.model();
        let (map, world) = (self.map_view.map, &model.world);
        let chests = map.to_take(&world.chests, None).into_iter();
        let chests = chests.map(|(chest, _)| Seen::Chest(chest));
        let tasks = world.challenges.iter();
        let tasks = tasks.filter(|c| c.scene == map.scene && c.progress != Progress::Done);
        let seen = chests.chain(tasks.map(Seen::Task));
        let seen = seen.filter(|seen| match (sought, seen) {
            (Sought::All, Seen::Chest(chest)) => {
                self.map_view.shows(chest.kind, Some(chest.shown()))
            }
            (Sought::All, Seen::Task(_)) => true,
            (Sought::Chests(kind), Seen::Chest(chest)) => chest.kind == kind,
            (Sought::Puzzle(kind), Seen::Task(task)) => task.task.label() == kind,
            _ => false,
        });
        let seen: Vec<_> = seen.map(|s| (s.which(), s.layer(), s.place())).collect();
        drop(model);
        for (_, layer, _) in &seen {
            self.turn_on(*layer, cx);
        }
        if let [(which, _, inside)] = seen[..] {
            return self.go_to_seen(which, inside, cx);
        }
        let places = seen.iter().map(|(.., inside)| map.place(*inside));
        let places: Vec<_> = places.collect();
        let bounds = self.map_view.bounds.get();
        if let Some(camera) = Camera::around(map, &places, bounds) {
            self.map_view.chosen = None;
            self.map_view.follow = false;
            self.map_view.floors.open_all();
            let animated = self.animated();
            self.map_view.go(camera, moves::FLIGHT, animated);
        }
        cx.notify();
    }

    fn turn_on(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let toggle = Toggle::Layer(layer);
        if !self.map_view.is_on(toggle) {
            self.switch(toggle, cx);
        }
    }

    fn go_to_seen(&mut self, which: Chosen, inside: [f32; 3], cx: &mut Context<Self>) {
        let map = self.map_view.map;
        self.map_view.chosen = Some(which);
        self.map_view.follow = false;
        let floor = aaru_core::map::floors::at(map.scene, inside, None);
        self.map_view.floors.open(floor);
        if let Some(camera) = self.map_view.camera {
            let to = Camera {
                centre: map.place(inside),
                zoom: camera.zoom.max(AROUND),
                ..camera
            };
            let animated = self.animated();
            self.map_view.go(to, moves::FLIGHT, animated);
        }
        cx.notify();
    }

    fn seen_row(
        &self,
        seen: &Seen,
        away: Option<f32>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (name, lead) = match seen {
            Seen::Chest(chest) => (
                self.kind_name(chest.kind),
                kind_picture(chest.kind).into_any_element(),
            ),
            Seen::Task(task) => {
                let (folder, image) = task.task.image();
                (
                    self.text().map.task(task.task).into(),
                    picture(folder, image).size(px(20.)).into_any_element(),
                )
            }
        };
        let (which, layer, inside) = (seen.which(), seen.layer(), seen.place());
        let [x, y, z] = inside;
        menu_row(
            SharedString::from(format!("seen-{layer:?}-{x}-{y}-{z}")),
            name.clone(),
            lead,
            self.map_view.chosen == Some(which),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .children(away.map(|away| small_text(format!("{away:.0} m"))))
        // Listed even when their kind is off.
        .on_click(cx.listener(move |this, _, _, cx| {
            this.turn_on(layer, cx);
            this.go_to_seen(which, inside, cx);
        }))
    }
}

/// `on`: from 0 to 1. One eye goes away, then the other one comes.
pub(super) fn eye(on: f32) -> Icon {
    let (icon, seen) = if on > 0.5 {
        (IconName::Eye, 2. * on - 1.)
    } else {
        (IconName::EyeOff, 1. - 2. * on)
    };
    let color = theme::muted().opacity(0.3 + 0.7 * seen);
    Icon::new(icon).size(px(14.)).text_color(color)
}

/// Over the map.
/// The same for the button that marks a point.
pub(super) fn mark_rows(some: bool) -> usize {
    if some { 2 } else { 0 }
}

/// Room that the words of a player take on a card, at most, in rows of `GUARD_ROW`.
pub(super) fn note_rows(some: bool) -> usize {
    if some { 5 } else { 0 }
}
