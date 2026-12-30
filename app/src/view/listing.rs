//! The choice of the fights listed: in the settings, and in a window over the page of all fights.

use aaru_core::endgame;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};

use super::settings::{block, choices};
use super::*;
use crate::listing::{Lengths, Listing, Place};

/// Shortest lengths offered, to leave out what was started over.
const LEASTS: [u32; 4] = [10, 30, 60, 120];

/// The slider of the two ends.
pub(super) struct Ends {
    slider: Entity<SliderState>,
    _moved: Subscription,
}

impl Stats {
    fn keep_listing(&mut self, listing: Listing, cx: &mut Context<Self>) {
        {
            let mut model = self.engine.model();
            model.listing = listing.clone();
            model.touch();
        }
        self.settings.listing = listing;
        self.save();
        self.filtered(cx);
    }

    fn keep_lengths(&mut self, lengths: Lengths, cx: &mut Context<Self>) {
        let listing = Listing {
            lengths,
            ..self.settings.listing.clone()
        };
        self.keep_listing(listing, cx);
    }

    fn length_ends(&self, cx: &mut Context<Self>) -> Ends {
        let Lengths { from, to } = self.settings.listing.lengths;
        let slider = cx.new(|_| {
            let slider = SliderState::new().min(0.).max(Lengths::MOST as f32);
            let slider = slider.step(Lengths::STEP as f32);
            slider.default_value((from as f32, to as f32))
        });
        let _moved = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(SliderValue::Range(from, to)) = event {
                let before = this.settings.listing.lengths;
                let lengths = before.set(from.round() as u32, to.round() as u32);
                if lengths != before {
                    this.keep_lengths(lengths, cx);
                }
            }
        });
        Ends { slider, _moved }
    }

    /// A shortcut or the other end may have moved the ends of the slider.
    pub(super) fn follow_ends(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ends { slider, .. }) = self.fights_view.ends.get() else {
            return;
        };
        let Lengths { from, to } = self.settings.listing.lengths;
        let ends = (from as f32, to as f32);
        let now = slider.read(cx).value();
        if (now.start(), now.end()) != ends {
            slider.update(cx, |slider, cx| slider.set_value(ends, window, cx));
        }
    }

    /// The lengths, then the places.
    pub(super) fn listing(&self, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        v_flex()
            .gap_5()
            .child(block(text.duration, self.listed_lengths(cx)))
            .child(block(text.fights.places, self.listed_places(cx)))
    }

    fn listed_lengths(&self, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let lengths = self.settings.listing.lengths;
        let ends = &self.fights_view.ends;
        let Ends { slider, .. } = ends.get_or_init(|| self.length_ends(cx));
        let slider = Slider::new(slider)
            .bg(theme::accent())
            .accessibility_label(text.fights.lengths);
        let offered = [0].into_iter().chain(LEASTS).map(|least| {
            let offer = Lengths::from(least);
            let label = offer.label(text);
            let label = label.unwrap_or_else(|| text.fights.any_length.into());
            chip(label, offer == lengths)
                .on_click(cx.listener(move |this, _, _, cx| this.keep_lengths(offer, cx)))
        });
        let offered: Vec<_> = offered.collect();
        let to = match lengths.to {
            Lengths::MOST.. => text.fights.no_limit.into(),
            to => text.length(to),
        };
        v_flex()
            .max_w(px(432.))
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(theme::secondary())
                    .child(text.length(lengths.from))
                    .child(to),
            )
            .child(div().px_2().child(slider))
            .child(h_flex().child(choices("least-lengths", offered)))
    }

    fn listed_places(&self, cx: &mut Context<Self>) -> Div {
        v_flex().children(Place::ALL.map(|place| {
            let name = self.place_name(place);
            let listed = !self.settings.listing.hidden.contains(&place);
            press(("listed-place", place as u64), name.clone())
                .role(Role::CheckBox)
                .selected(listed)
                .h(px(30.))
                .px(px(8.))
                .mx(px(-8.))
                .gap(px(10.))
                .rounded(px(CORNER))
                .hover(|style| style.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut listing = this.settings.listing.clone();
                    listing.toggle(place);
                    this.keep_listing(listing, cx);
                }))
                // The whole row is the button.
                .child(Checkbox::new("listed").checked(listed).tab_stop(false))
                .child(name)
        }))
    }

    pub(super) fn place_name(&self, place: Place) -> String {
        match place.mode() {
            None => self.text().fights.elsewhere.into(),
            Some(mode) => endgame::texts(self.settings.language).title(&mode),
        }
    }

    pub(super) fn listing_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new("open-listing")
            .quiet()
            .icon(Icon::new(IconName::ListFilter))
            .label(self.text().fights.to_list)
            .on_click(cx.listener(|this, _, window, cx| {
                let focus = cx.focus_handle();
                // For Escape.
                focus.focus(window, cx);
                this.fights_view.window = Some(focus);
                cx.notify();
            }))
    }

    fn close_listing(&mut self, cx: &mut Context<Self>) {
        self.fights_view.window = None;
        cx.notify();
    }

    pub(super) fn listing_window(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let focus = self.fights_view.window.as_ref()?;
        let text = self.text();
        let hidden = self.fights_page(model, cx).hidden;
        let all = Button::new("list-all")
            .framed()
            .icon(Icon::new(IconName::Undo2))
            .label(text.fights.list_all)
            .disabled(self.settings.listing == Listing::default())
            .on_click(cx.listener(|this, _, _, cx| this.keep_listing(Listing::default(), cx)));
        let panel = self
            .dialog_panel(480., text.fights.to_list, Self::close_listing, cx)
            .child(small(text.fights.to_list_detail))
            .child(self.listing(cx))
            .child(
                h_flex()
                    .justify_between()
                    .child(small_text(text.hidden_fights(hidden)))
                    .child(all),
            );
        Some(self.dialog(
            "listing-window",
            focus,
            Self::close_listing,
            |_, _, _| {},
            panel,
            cx,
        ))
    }
}
