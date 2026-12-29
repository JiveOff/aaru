//! How long the fights listed lasted: the two ends, chosen on the page of all fights.

use gpui_kit::component::popover::Popover;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};

use super::*;

/// The end of the slider, in seconds: from there on, there is no limit.
const MOST: u32 = 300;
const STEP: u32 = 5;
/// Shortest lengths offered, to leave out what was started over.
const LEASTS: [u32; 3] = [30, 60, 120];

/// The lengths kept, in seconds, both ends included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lengths {
    from: u32,
    to: u32,
}

impl Default for Lengths {
    fn default() -> Self {
        Self::from(0)
    }
}

impl Lengths {
    const fn from(from: u32) -> Self {
        Self { from, to: MOST }
    }

    /// As the list writes it: a fight shown as 120.0 s did last two minutes.
    pub(super) fn holds(self, seconds: f64) -> bool {
        let seconds = (seconds * 10.).round() / 10.;
        seconds >= self.from.into() && (self.to == MOST || seconds <= self.to.into())
    }

    /// The two ends as they were set: the one that moves stops before the other.
    fn set(self, from: u32, to: u32) -> Self {
        if to >= from + STEP {
            Self { from, to }
        } else if to == self.to {
            let from = to.saturating_sub(STEP);
            Self { from, to }
        } else {
            let to = (from + STEP).min(MOST);
            let from = to - STEP;
            Self { from, to }
        }
    }

    /// On the button: `None` for all of them.
    fn label(self, text: &Text) -> Option<String> {
        let Self { from, to } = self;
        match (from, to) {
            (0, MOST) => None,
            (_, MOST) => Some(text.at_least(from)),
            (0, _) => Some(text.at_most(to)),
            _ => Some(format!("{} – {}", text.length(from), text.length(to))),
        }
    }
}

/// The slider of the two ends, while its box is open.
pub(super) struct Ends {
    slider: Entity<SliderState>,
    _moved: Subscription,
}

impl Stats {
    fn keep_lengths(&mut self, lengths: Lengths, cx: &mut Context<Self>) {
        self.fights_view.filter.lengths = lengths;
        self.filtered(cx);
    }

    /// The lengths shown, to choose them with a click, then to go back.
    pub(super) fn lengths(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let label = self.fights_view.filter.lengths.label(text);
        let chosen = label.is_some();
        let (opened, stats) = (cx.entity(), cx.entity());
        let choose = Popover::new("choose-lengths")
            .anchor(Anchor::TopRight)
            .trigger(
                Button::new("lengths")
                    .ghost()
                    .small()
                    .label(label.unwrap_or_else(|| text.duration.into()))
                    .tooltip(text.fights.lengths)
                    .dropdown_caret(true),
            )
            .on_open_change(move |open, _, cx| {
                opened.update(cx, |this, cx| {
                    this.fights_view.ends = open.then(|| this.length_ends(cx));
                });
            })
            .content(move |_, window, cx| {
                stats.update(cx, |this, cx| this.lengths_panel(window, cx))
            });
        let all = chosen.then(|| {
            press("all-lengths", text.fights.all_lengths)
                .p(px(5.))
                .rounded(px(5.))
                .hover(|style| style.bg(theme::hover()))
                .tooltip(move |window, cx| Tooltip::new(text.fights.all_lengths).build(window, cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.keep_lengths(Lengths::default(), cx);
                }))
                .child(
                    Icon::new(IconName::Close)
                        .size(px(12.))
                        .text_color(theme::muted()),
                )
        });
        h_flex().flex_shrink_0().child(choose).children(all)
    }

    fn length_ends(&self, cx: &mut Context<Self>) -> Ends {
        let Lengths { from, to } = self.fights_view.filter.lengths;
        let slider = cx.new(|_| {
            let slider = SliderState::new().min(0.).max(MOST as f32);
            let slider = slider.step(STEP as f32);
            slider.default_value((from as f32, to as f32))
        });
        let _moved = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(SliderValue::Range(from, to)) = event {
                let before = this.fights_view.filter.lengths;
                let lengths = before.set(from.round() as u32, to.round() as u32);
                this.keep_lengths(lengths, cx);
            }
        });
        Ends { slider, _moved }
    }

    fn lengths_panel(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let lengths = self.fights_view.filter.lengths;
        let slider = self.fights_view.ends.as_ref().map(|ends| &ends.slider);
        let slider = slider.map(|slider| {
            // A length below or the other end may have moved them.
            let ends = (lengths.from as f32, lengths.to as f32);
            let now = slider.read(cx).value();
            if (now.start(), now.end()) != ends {
                slider.update(cx, |slider, cx| slider.set_value(ends, window, cx));
            }
            Slider::new(slider)
                .bg(theme::accent())
                .accessibility_label(text.fights.lengths)
        });
        let offered = [0].into_iter().chain(LEASTS).map(|least| {
            let offer = Lengths::from(least);
            let label = offer.label(text);
            let label = label.unwrap_or_else(|| text.fights.any_length.into());
            press(("least", u64::from(least)), label.clone())
                .selected(offer == lengths)
                .px_2()
                .py(px(3.))
                .rounded(px(5.))
                .when(offer == lengths, |this| this.bg(theme::selected()))
                .hover(|style| style.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| this.keep_lengths(offer, cx)))
                .child(label)
        });
        let offered: Vec<_> = offered.collect();
        let to = match lengths.to {
            MOST => text.fights.no_limit.into(),
            to => text.length(to),
        };
        v_flex()
            .w(px(330.))
            .gap_3()
            .text_size(px(12.))
            .child(
                h_flex()
                    .justify_between()
                    .child(text.length(lengths.from))
                    .child(to),
            )
            .child(div().px_2().children(slider))
            .child(h_flex().gap_1().children(offered))
    }
}

#[cfg(test)]
mod tests {
    use aaru_core::lang::Lang;

    use super::{Lengths, MOST, Text};

    #[test]
    fn both_ends_are_included() {
        let runs = Lengths::from(120);
        assert!(!runs.holds(119.9));
        // Written 120.0 s.
        assert!(runs.holds(119.96));
        // No limit at the end of the slider.
        assert!(runs.holds(4_000.));
        let short = Lengths { from: 0, to: 30 };
        assert!(short.holds(0.) && short.holds(30.));
        assert!(!short.holds(30.1));
    }

    #[test]
    fn an_end_stops_before_the_other() {
        let before = Lengths { from: 60, to: 120 };
        let set = |from, to| {
            let Lengths { from, to } = before.set(from, to);
            (from, to)
        };
        assert_eq!(set(30, 120), (30, 120));
        assert_eq!(set(120, 120), (115, 120));
        assert_eq!(set(60, 60), (60, 65));
        let last = Lengths::from(MOST - 5).set(MOST, MOST);
        assert_eq!(last, Lengths::from(MOST - 5));
        assert_eq!(Lengths { from: 0, to: 5 }.set(0, 0).to, 5);
    }

    #[test]
    fn the_button_says_what_is_kept() {
        let text = Text::of(Lang::English);
        let label = |from, to| Lengths { from, to }.label(text);
        assert_eq!(label(0, MOST), None);
        assert_eq!(label(120, MOST).unwrap(), "2 min+");
        assert_eq!(label(0, 95).unwrap(), "Up to 1 min 35");
        assert_eq!(label(30, 60).unwrap(), "30 s – 1 min");
    }
}
