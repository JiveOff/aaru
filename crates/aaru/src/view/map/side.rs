//! The list beside the map: what is shown, and what is left.

use std::collections::BTreeSet;

use aaru_core::map::world::{Challenge, Chest, Progress, State, Task};
use aaru_core::map::{Kind as ChestKind, Map};

use super::camera::Camera;
use super::cards::kind_picture;
use super::moves::{Layer, Toggle};
use super::state::MapView;
use super::{AROUND, Chosen, draw, floating, moves, spot};
use crate::settings::MapFilters;
use crate::view::motion::slide;
use crate::view::*;

const LISTED: usize = 6;
const SCROLLBAR: f32 = 14.;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sought {
    All,
    Chests(ChestKind),
    /// By kind on the official map.
    Puzzle(u64),
}

impl Sought {
    fn counts(self, view: &MapView, seen: &Seen) -> bool {
        match (self, seen) {
            (Self::All, Seen::Chest(chest)) => view.filters.shows_kind(chest.kind),
            (Self::All, Seen::Task(_)) => true,
            (Self::Chests(kind), Seen::Chest(chest)) => chest.kind == kind,
            (Self::Puzzle(kind), Seen::Task(task)) => task.task.label() == kind,
            _ => false,
        }
    }

    /// Everything else goes away, whatever the player turned on.
    pub(super) fn filters(self, filters: MapFilters) -> MapFilters {
        let oculi = ChestKind::OCULI.map(|(item, ..)| ChestKind::Oculus(item));
        let kinds = ChestKind::ALL.into_iter().chain(oculi);
        let (hidden, mora, puzzles) = match self {
            Self::All => {
                let tasks = [Task::Challenge, Task::Seelie].map(Task::label);
                (filters.hidden.clone(), filters.mora, tasks.into())
            }
            Self::Chests(only) => (
                kinds.filter(|kind| *kind != only).collect(),
                only == ChestKind::Mora,
                BTreeSet::new(),
            ),
            Self::Puzzle(only) => (kinds.collect(), false, [only].into()),
        };
        MapFilters {
            opened: false,
            likely_opened: false,
            unseen: false,
            puzzles: false,
            puzzles_apart: puzzles,
            trail: false,
            points: BTreeSet::new(),
            hidden,
            mora,
            ..filters
        }
    }
}

impl MapView {
    fn left_to_take<'a>(&self, model: &'a Model) -> impl Iterator<Item = Seen<'a>> + use<'a> {
        Self::left_in(self.map, model)
    }

    fn left_in<'a>(
        map: &'static Map,
        model: &'a Model,
    ) -> impl Iterator<Item = Seen<'a>> + use<'a> {
        let chests = map.to_take(&model.world.chests, None).into_iter();
        let chests = chests.map(|(chest, _)| Seen::Chest(chest));
        let tasks = model.world.challenges.iter();
        let tasks = tasks.filter(|c| c.scene == map.scene && c.progress != Progress::Done);
        chests.chain(tasks.map(Seen::Task))
    }

    /// What the yellow number of another world counts, on all its floors: the same as the one that
    /// is on.
    pub(super) fn left_elsewhere(&self, map: &'static Map, model: &Model) -> usize {
        if self.map == map {
            return 0;
        }
        let sought = self.only.map_or(Sought::All, |(sought, _)| sought);
        let left = Self::left_in(map, model);
        left.filter(|seen| sought.counts(self, seen)).count()
    }

    /// Back to normal once everything is taken.
    pub(super) fn look_at_only(&mut self, model: &Model) {
        self.only = self.only.filter(|(sought, _)| {
            let mut left = self.left_to_take(model);
            !self.routes.open && left.any(|seen| sought.counts(self, &seen))
        });
        if let Some((sought, _)) = self.only {
            let left = self.left_to_take(model);
            let count = left.filter(|seen| sought.counts(self, seen)).count();
            self.only = Some((sought, count));
        } else {
            self.more.clear();
        }
    }
}

impl Stats {
    /// Over the map: what a yellow number left alone on it, and the way back.
    pub(super) fn only_label(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let text = self.text().map;
        let (sought, count) = self.map_view.only?;
        let name = match sought {
            Sought::All => text.nearest.into(),
            Sought::Chests(kind) => self.layer_name(Layer::Chests(kind)),
            Sought::Puzzle(kind) => self.layer_name(Layer::Puzzle(kind)),
        };
        let more = match self.map_view.more[..] {
            [] => String::new(),
            [layer] => format!(" + {}", self.layer_name(layer)),
            ref more => format!(" + {}", text.kinds_more(more.len())),
        };
        let name = format!(
            "{} {name} ({}){more}",
            text.only,
            self.text().number(count as f64)
        );
        let button = press("map-only", text.show_all)
            .gap_2()
            .pl_3()
            .pr_2()
            .py_1()
            .rounded(px(7.))
            .hover(|style| style.bg(theme::selected()))
            .child(name)
            .child(
                Icon::new(IconName::Close)
                    .size(px(14.))
                    .text_color(theme::yellow()),
            )
            .tooltip(|window, cx| Tooltip::new(text.show_all).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.map_view.only = None;
                cx.notify();
            }));
        Some(
            floating()
                .relative()
                .flex()
                .border_color(theme::yellow())
                .child(button),
        )
    }

    fn layer_name(&self, layer: Layer) -> SharedString {
        let view = &self.map_view;
        let name = match layer {
            Layer::Chests(kind) => return self.kind_name(kind),
            Layer::Puzzle(id) => {
                let mut kinds = view.puzzle_kinds().iter();
                kinds.find(|kind| kind.id == id).map(|kind| &kind.name)
            }
            Layer::Points(id) => view.label(id).map(|(_, label)| &label.name),
            _ => None,
        };
        name.cloned().unwrap_or_default().into()
    }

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
            .children(routes.then(|| self.resume_row(model, cx)).flatten())
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .p(px(6.))
                        // The bar is never over a yellow number.
                        .pr(px(SCROLLBAR))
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
        let chests = chests.filter(|(c, _)| view.filters.shows_kind(c.kind));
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
            let heading = heading_with(text.nearest, h_flex().children(count));
            let heading = heading
                .id("map-nearest")
                .tooltip(|window, cx| Tooltip::new(text.nearest_detail).build(window, cx));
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
        let text = self.text().map;
        let only = self.map_view.only.map(|(only, _)| only);
        let alone = only == Some(sought);
        let tip = match alone {
            true => text.show_all,
            false => text.show_seen,
        };
        let ring = BoxShadow::new(px(0.), px(0.), theme::text()).spread_radius(px(1.5));
        press(format!("seen-{sought:?}"), tip)
            .number_shape()
            // A single digit is in a circle.
            .when(count > 9 || alone, |this| this.px(px(5.)))
            .when(only.is_some() && !alone, |this| this.opacity(0.4))
            .when(alone, |this| this.shadow(vec![ring]))
            .hover(|style| style.bg(theme::yellow().blend(white().opacity(0.35))))
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .child(self.text().number(count as f64))
            .when(alone, |this| {
                let close = Icon::new(IconName::Close).size(px(10.));
                this.gap(px(2.)).child(close.text_color(rgb(0x111315)))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.show_seen(sought, cx);
            }))
    }

    /// Only what goes with a yellow number, in the window at once. A second click brings the rest
    /// back.
    fn show_seen(&mut self, sought: Sought, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let model = engine.model();
        let map = self.map_view.map;
        if self.map_view.only.is_some_and(|(only, _)| only == sought) {
            self.map_view.only = None;
            return cx.notify();
        }
        let seen = self.map_view.left_to_take(&model);
        let seen = seen.filter(|seen| sought.counts(&self.map_view, seen));
        let seen: Vec<_> = seen.map(|seen| (seen.which(), seen.place())).collect();
        drop(model);
        self.map_view.only = Some((sought, seen.len()));
        self.map_view.more.clear();
        if let [(which, inside)] = seen[..] {
            return self.go_to_seen(which, inside, cx);
        }
        let places = seen.iter().map(|(_, inside)| map.place(*inside));
        self.show_together(&places.collect::<Vec<_>>());
        cx.notify();
    }

    fn show_together(&mut self, places: &[[f32; 2]]) {
        let view = &mut self.map_view;
        let bounds = view.bounds.get();
        if let Some(camera) = Camera::around(view.map, places, bounds) {
            view.chosen = None;
            view.follow = false;
            view.floors.open_all();
            let animated = self.animated();
            self.map_view.go(camera, moves::FLIGHT, animated);
        }
    }

    /// The yellow number that is on stays so, if that world has some of it.
    pub(super) fn change_world(&mut self, map: &'static Map, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let model = engine.model();
        let view = &mut self.map_view;
        if view.map != map {
            let kept = view.only.filter(|_| view.left_elsewhere(map, &model) > 0);
            view.show(map);
            view.only = kept;
            if let Some((sought, _)) = kept {
                let seen = view.left_to_take(&model);
                let seen = seen.filter(|seen| sought.counts(view, seen));
                let places: Vec<_> = seen.map(|seen| map.place(seen.place())).collect();
                self.show_together(&places);
            }
            self.change_blocks();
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
            this.map_view.only = None;
            this.turn_on(layer, cx);
            this.go_to_seen(which, inside, cx);
        }))
    }
}

trait NumberShape: Styled + Sized {
    fn number_shape(self) -> Self {
        self.flex_shrink_0()
            .justify_center()
            .min_w(px(16.))
            .h(px(16.))
            .rounded_full()
            .bg(theme::yellow())
            .text_color(rgb(0x111315))
            .text_size(px(11.))
            .line_height(px(16.))
            .font_weight(FontWeight::BOLD)
    }
}

impl<T: Styled> NumberShape for T {}

/// The same as the pill of the list, for where a click does something else.
pub(super) fn yellow_number(number: SharedString) -> Div {
    let wide = number.len() > 1;
    h_flex()
        .number_shape()
        .when(wide, |this| this.px(px(5.)))
        .child(number)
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

#[cfg(test)]
mod tests {
    use aaru_core::map::MAPS;

    use super::super::state::shows;
    use super::{
        ChestKind, Layer, MapFilters, MapView, Model, Settings, Sought, State, Task, Toggle,
    };

    #[test]
    fn the_other_worlds_count_the_same_thing_as_the_number_that_is_on() {
        let mut model = Model::new(&Settings::default()).unwrap();
        let chest = |group: u64, scene: u64, kind: &str, state: &str| {
            let json = format!(
                r#"{{"group": {group}, "config": 1, "scene": {scene}, "kind": "{kind}",
                    "at": [0, 0, 0], "state": "{state}", "seen": 0}}"#
            );
            serde_json::from_str(&json).unwrap()
        };
        model.world.chests = vec![
            chest(1, 3, "common", "ready"),
            chest(2, 5, "common", "ready"),
            chest(3, 5, "common", "opened"),
            chest(4, 5, "exquisite", "locked"),
            chest(5, 5, "mora", "ready"),
        ];
        let seelie = r#"{"group": 6, "config": 1, "scene": 5, "at": [0, 0, 0],
            "task": "seelie", "progress": "to_do", "seen": 0}"#;
        model.world.challenges = vec![serde_json::from_str(seelie).unwrap()];
        let mut view = MapView::default();
        let count = |view: &MapView| [0, 1, 2].map(|i| view.left_elsewhere(&MAPS[i], &model));
        // Not those of the world shown, nor the kinds that are off.
        assert_eq!(count(&view), [0, 3, 0]);
        view.only = Some((Sought::Chests(ChestKind::Common), 1));
        assert_eq!(count(&view), [0, 1, 0]);
        view.only = Some((Sought::Puzzle(Task::Seelie.label()), 1));
        assert_eq!(count(&view), [0, 1, 0]);
    }

    #[test]
    fn a_click_adds_a_whole_kind_to_a_yellow_number() {
        let mut view = MapView::default();
        view.filters.opened = false;
        view.filters.unseen = false;
        let mine = view.filters.clone();
        let seelies = Task::Seelie.label();
        let [exquisite, seelie] =
            [Layer::Chests(ChestKind::Exquisite), Layer::Puzzle(seelies)].map(Toggle::Layer);
        assert!(view.is_shown(exquisite) && view.is_shown(seelie));
        view.only = Some((Sought::All, 1));
        // Some of them are there, not all.
        assert!(!view.is_shown(exquisite) && !view.is_shown(seelie));
        assert!(view.filters_wanted().shows_puzzle(seelies));
        assert!(!view.filters_wanted().shows_found(seelies));
        for toggle in [exquisite, seelie] {
            let kinds = view.kinds_of(toggle).unwrap();
            view.turn_more(toggle, &kinds, false);
        }
        let wanted = view.filters_wanted();
        assert!(view.is_shown(exquisite) && view.is_shown(seelie));
        assert!(wanted.shows_found(seelies) && !wanted.opened);
        let opened = Some(State::Opened);
        assert!(shows(&wanted, ChestKind::Exquisite, opened));
        assert!(shows(&wanted, ChestKind::Exquisite, None));
        assert!(!shows(&wanted, ChestKind::Common, opened));
        let kinds = view.kinds_of(seelie).unwrap();
        view.turn_more(seelie, &kinds, false);
        assert!(!view.is_shown(seelie) && !view.filters_wanted().shows_found(seelies));
        // What goes with no kind, and the settings.
        assert_eq!(view.kinds_of(Toggle::Trail), None);
        assert_eq!(view.filters, mine);
    }

    #[test]
    fn a_yellow_number_leaves_only_what_it_counts() {
        let mine = MapFilters {
            hidden: [ChestKind::Common, ChestKind::Precious].into(),
            points: [3].into(),
            ..MapFilters::default()
        };
        let only = Sought::Chests(ChestKind::Common).filters(mine.clone());
        assert!(only.shows_kind(ChestKind::Common) && !only.shows_kind(ChestKind::Exquisite));
        assert!(!only.shows_kind(ChestKind::Mora) && !only.shows_puzzle(Task::Seelie.label()));
        assert!(!only.unseen && !only.opened && only.points.is_empty());
        let only = Sought::Chests(ChestKind::Mora).filters(mine.clone());
        assert!(only.shows_kind(ChestKind::Mora) && !only.shows_kind(ChestKind::Common));
        let only = Sought::Puzzle(Task::Seelie.label()).filters(mine.clone());
        assert!(only.shows_puzzle(Task::Seelie.label()));
        assert!(!only.shows_puzzle(Task::Challenge.label()));
        assert!(!only.shows_kind(ChestKind::Exquisite));
        let all = Sought::All.filters(mine);
        assert!(all.shows_kind(ChestKind::Exquisite) && !all.shows_kind(ChestKind::Precious));
        assert!(all.shows_puzzle(Task::Challenge.label()) && !all.shows_puzzle(77));
    }
}
