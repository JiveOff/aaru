//! Taking up a route that was left before its end, or starting it over.

use aaru_core::map;
use aaru_core::map::guide::Source;
use aaru_core::map::unfinished::Unfinished;

use super::{Open, label_picture, two_lines};
use crate::view::map::*;

impl Stats {
    /// Above the list: the last route left, unless one is being followed.
    pub(in crate::view::map) fn resume_row(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let guided = model.guide.as_ref();
        if !self.settings.images || guided.is_some_and(|guide| guide.over.is_none()) {
            return None;
        }
        let mut routes = model.unfinished.latest();
        let route = routes.find(|route| self.can_open(route))?.clone();
        let text = self.text().routes;
        // Elsewhere, the guide would not be seen: the route only opens.
        let guides = model.linked() && self.shows_guide();
        let name = if guides { text.resume } else { text.see };
        let (source, scene) = (route.source.clone(), route.scene);
        let forget = Button::new("forget-route")
            .quiet()
            .icon(Icon::new(IconName::X).text_color(theme::muted()))
            .accessibility_label(text.forget)
            .tooltip(text.forget)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.engine.model().forget_route(&source, scene);
                cx.notify();
            }));
        let (done, all) = route.progress;
        let detail = small_text(self.text().gathered(done, all));
        let picture = label_picture(route.image.as_deref(), 28.);
        let title = two_lines(route.name.clone(), detail);
        let open = Button::new("resume-route")
            .framed()
            .label(name)
            .on_click(cx.listener(move |this, _, _, cx| this.take_up(&route, guides, cx)));
        Some(
            v_flex()
                .flex_shrink_0()
                .pl_4()
                .pr_2()
                .pt_1()
                .pb_2()
                .border_b_1()
                .border_color(theme::border())
                .child(
                    h_flex()
                        .justify_between()
                        .child(small(text.left_off).min_w_0().truncate())
                        .child(forget),
                )
                .child(
                    h_flex()
                        .pr_2()
                        .gap_2()
                        .child(picture)
                        .child(title)
                        .child(open),
                ),
        )
    }

    fn can_open(&self, route: &Unfinished) -> bool {
        let known = match route.source {
            Source::Label(_) => true,
            Source::Notebook(_) => self.has_players() && route.listed.is_some(),
        };
        known && map::of(route.scene).is_some()
    }

    pub(super) fn shows_guide(&self) -> bool {
        self.settings.overlay_chests.on && (overlay::AVAILABLE || self.settings.streaming.on)
    }

    /// `guides`: the guide starts by itself once the steps are known.
    fn take_up(&mut self, route: &Unfinished, guides: bool, cx: &mut Context<Self>) {
        let Some(map) = map::of(route.scene) else {
            return;
        };
        self.map_view.show(map);
        self.map_view.routes.forget_failures();
        match (&route.source, &route.listed) {
            (Source::Notebook(_), Some(listed)) => {
                self.map_view.routes.players.open = true;
                self.open_player(listed.clone(), cx);
            }
            (source, _) => {
                self.map_view.routes.players.open = false;
                self.map_view.routes.choose(source.clone());
                if let Some(complete) = route.complete {
                    self.map_view.filters.complete_routes = complete;
                    self.keep_filters(cx);
                }
            }
        }
        self.map_view.routes.resumes = guides;
        self.change_blocks();
        cx.notify();
    }

    /// Starts the guide that `take_up` asked for. The model is locked while the page is drawn.
    pub(super) fn guide_soon(&mut self, cx: &mut Context<Self>) {
        let routes = &mut self.map_view.routes;
        if !routes.resumes || routes.steps().is_none_or(|steps| steps.is_empty()) {
            return;
        }
        routes.resumes = false;
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = this.update(cx, |this, cx| {
                this.set_guide(true, cx);
                this.map_view.routes.aim = true;
            });
        });
    }

    /// Under the name of a route already begun: how far it went, and starting it over.
    pub(super) fn left_row(&self, open: &Open, cx: &mut Context<Self>) -> Option<Div> {
        open.kept?;
        let text = self.text();
        let step = open.step.filter(|_| !open.steps.is_empty())? + 1;
        let count = open.steps.len();
        let step = match open.guide {
            Some(_) => text.step_of(step, count),
            None => text.left_at(step, count),
        };
        let over = Button::new("restart-route")
            .framed()
            .label(text.routes.start_over)
            .tooltip(text.routes.start_over_detail)
            .on_click(cx.listener(|this, _, _, cx| this.start_over(cx)));
        Some(
            h_flex()
                .flex_shrink_0()
                .px_4()
                .pb_3()
                .gap_2()
                .justify_between()
                .child(small_text(step).min_w_0().whitespace_normal())
                .child(over),
        )
    }

    fn start_over(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let mut model = engine.model();
        let view = &mut self.map_view;
        let Some(source) = view.routes.chosen() else {
            return;
        };
        view.routes.step = None;
        view.routes.aim = true;
        let guide = model.guide.as_mut();
        let guide = guide.filter(|guide| guide.map == view.map && guide.source == source);
        if let Some(guide) = guide {
            guide.leave_out(view.routes.growing.clone());
            guide.restart();
        }
        model.forget_route(&source, view.map.scene);
        cx.notify();
    }
}
