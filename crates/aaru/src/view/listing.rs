//! The choice of the fights listed: in the settings, and in a window over the page of all fights.

use aaru_core::combat::endgame;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};

use super::dialog::dialog_scroll;
use super::fights::Foe;
use super::settings::{block, choices};
use super::*;
use crate::listing::{Lengths, Listing, Place, Treatment};

/// Shortest lengths offered, to leave out what was started over.
const LEASTS: [u32; 4] = [10, 30, 60, 120];

/// Enemies in sight, and the height of each.
const FOES: usize = 5;
const FOE: f32 = 34.;
/// Height of the application that the choices cannot take: the title bar and what is around them.
const AROUND: f32 = 250.;

/// It is open.
pub(super) struct ListingWindow {
    focus: FocusHandle,
    scroll: ScrollHandle,
}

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

    /// The lengths, the places, then the enemies.
    pub(super) fn listing(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        v_flex()
            .gap_5()
            .child(block(text.duration, self.listed_lengths(cx)))
            .child(block(text.fights.places, self.listed_places(cx)))
            .child(block(text.enemies, self.listed_foes(model, cx)))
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
        h_flex().flex_wrap().children(Place::ALL.map(|place| {
            let name = self.place_name(place);
            let listed = !self.settings.listing.hidden.contains(&place);
            press(("listed-place", place as u64), name.clone())
                .role(Role::CheckBox)
                .selected(listed)
                .w(relative(0.5))
                .h(px(30.))
                .gap(px(10.))
                .rounded(px(CORNER))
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

    fn listed_foes(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let page = self.fights_page(model, cx);
        let search = self.enemy_search.as_ref();
        let query = search.map_or_else(String::new, |s| s.read(cx).value().trim().to_lowercase());
        let found = page.foes.iter().enumerate();
        let found = found.filter(|(_, foe)| foe.name.to_lowercase().contains(&query));
        let found: Vec<usize> = found.map(|(place, _)| place).collect();
        let count = found.len();
        let draw = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
            let shown = found.get(range).unwrap_or_default().iter();
            let shown = shown.filter_map(|place| page.foes.get(*place));
            shown.map(|foe| this.foe_row(foe, cx)).collect::<Vec<_>>()
        });
        let list = if count == 0 {
            small(text.nothing_here).into_any_element()
        } else {
            uniform_list("foes", count, draw)
                .size_full()
                .into_any_element()
        };
        v_flex()
            .gap_2()
            .child(small(text.fights.enemies_detail))
            .children(search.map(|search| Input::new(search).cleanable(true)))
            // Always as high: the window would move while the player types.
            .child(div().h(px(FOE * FOES as f32)).child(list))
    }

    fn foe_row(&self, foe: &Foe, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let Some(&first) = foe.ids.first() else {
            return div().into_any_element();
        };
        let now = self.settings.listing.treatment(first);
        let treatments = [
            (Treatment::Usual, text.fights.usual),
            (Treatment::Hidden, text.fights.hide),
            (Treatment::Shown, text.fights.always_show),
        ];
        let treatments = treatments.map(|(treatment, label)| {
            let ids = foe.ids.clone();
            chip(label, treatment == now).on_click(cx.listener(move |this, _, _, cx| {
                let mut listing = this.settings.listing.clone();
                listing.treat(&ids, treatment);
                this.keep_listing(listing, cx);
            }))
        });
        h_flex()
            .id(("foe", first))
            .h(px(FOE))
            .w_full()
            .gap_2()
            .child(enemy_icons(&[(first, 1)]))
            .child(div().min_w_0().truncate().child(foe.name.clone()))
            .child(small_text(text.number(foe.fights as f64)))
            .child(div().flex_1())
            .child(choices("treatment", treatments.into()).flex_shrink_0())
            .into_any_element()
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
                let scroll = ScrollHandle::new();
                this.fights_view.window = Some(ListingWindow { focus, scroll });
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
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let ListingWindow { focus, scroll } = self.fights_view.window.as_ref()?;
        let room = f32::from(inner_size(window).height) - AROUND;
        let text = self.text();
        let hidden = self.fights_page(model, cx).hidden;
        let all = Button::new("list-all")
            .framed()
            .icon(Icon::new(IconName::Undo2))
            .label(text.fights.list_all)
            .disabled(self.settings.listing == Listing::default())
            .on_click(cx.listener(|this, _, _, cx| this.keep_listing(Listing::default(), cx)));
        let panel = self
            .dialog_panel(560., text.fights.to_list, Self::close_listing, cx)
            .child(small(text.fights.to_list_detail))
            .child(dialog_scroll(
                "listing",
                room,
                scroll,
                self.listing(model, cx),
            ))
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
