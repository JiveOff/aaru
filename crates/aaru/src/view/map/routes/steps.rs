//! The route that is open, step by step.

use aaru_core::map::guide::{Guide, Source};
use aaru_core::map::routes::Step;
use aaru_core::map::{Place, routes as core};
use gpui_kit::component::Disableable as _;

use super::{Answer, Open, ROW, label_picture, note, two_lines};
use crate::view::map::*;
use crate::view::settings::choices;

const NUMBER: f32 = 22.;

impl Stats {
    /// The column of a route: what it is, the guide, then its steps.
    pub(in crate::view::map) fn route_side(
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
        let count = match open.progress() {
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
                .children(self.left_row(&open, cx))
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

    pub(super) fn waiting(&self) -> AnyElement {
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

    pub(super) fn set_guide(&mut self, on: bool, cx: &mut Context<Self>) {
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
            guide.complete = match &guide.source {
                Source::Label(label) if guide.atlas.has_official(*label) => {
                    Some(view.filters.complete_routes)
                }
                _ => None,
            };
            let player = view.routes.players.chosen.as_ref();
            guide.listed = player.map(|(listed, _)| listed.clone());
            guide.leave_out(view.routes.growing.clone());
            guide.follow(model.world.player);
            let kept = model.unfinished.of(&guide.source, view.map.scene);
            match kept {
                Some(kept) => guide.resume(&kept.stops),
                None => guide.start(),
            }
            if let Some(step) = view.routes.step.filter(|step| *step != guide.step) {
                guide.choose(step);
            }
            model.guide = Some(guide);
            model.keep_route();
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
    pub(in crate::view::map) fn guide_row(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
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

    pub(in crate::view::map) fn choose_step(&mut self, step: usize, cx: &mut Context<Self>) {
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
            model.keep_route();
            model.touch();
        }
        let floor = self.map_view.floor_of_step(&model, step);
        self.map_view.floors.open(floor);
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
