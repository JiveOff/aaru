//! Which part of the timeline is shown: chosen with the wheel, moved with the mouse.

use gpui_kit::component::popover::Popover;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};

use super::buffs::Axis;
use super::*;

/// Beyond this, the timeline switches to longer slices.
const MAX_SLICES: i64 = 60;
/// The least shown, in milliseconds.
const LEAST: f64 = 10_000.;
/// How far the wheel turns to halve what is shown.
const HALVED: f32 = 180.;
/// Lengths offered, in seconds.
const LENGTHS: [f64; 3] = [60., 30., 10.];

/// Milliseconds since the start of the fight, not rounded: small moves add up. Negative
/// before the first hit.
type Range = (f64, f64);

/// What the timeline shows, when it is not the whole fight.
#[derive(Clone, Copy)]
pub(super) struct Zoom {
    /// Start of the fight it was chosen for: any other one is shown whole.
    origin: i64,
    range: Range,
}

/// The timeline being moved: where the mouse was pressed, and what was shown.
#[derive(Clone, Copy)]
pub(super) struct Drag {
    from: Pixels,
    zoom: Zoom,
}

/// Cut into slices of a whole number of seconds: a second each up to a minute shown.
/// One of them starts with the fight, whatever is shown of the opening (`lead`).
fn cut(origin: i64, lead: i64, total: i64, range: Option<Range>) -> Axis {
    let (from, to) = range.unwrap_or((-lead as f64, (total - 1) as f64));
    let span = to - from;
    let step = (span as i64 / 1000 / MAX_SLICES + 1) * 1000;
    let slices = |length: f64| (length / step as f64).ceil() as i64;
    let opening = slices(lead as f64);
    // A single point draws nothing.
    let all = (opening + slices(total as f64)).max(2);
    let points = match range {
        Some(_) => slices(span).clamp(2, all),
        None => all,
    };
    let first = ((from / step as f64).round() as i64).clamp(-opening, all - points - opening);
    Axis {
        origin,
        total,
        lead,
        start: origin + first * step,
        step,
        points: points as usize,
    }
}

/// All of the timeline.
fn whole(axis: Axis) -> Range {
    (-axis.lead as f64, axis.total as f64)
}

/// Shows less or more around a place of the timeline, which stays under the mouse.
fn scale(range: Option<Range>, whole: Range, by: f64, at: f64) -> Option<Range> {
    let (from, to) = range.unwrap_or(whole);
    let wanted = ((to - from) * by).max(LEAST);
    if wanted >= whole.1 - whole.0 {
        return None;
    }
    let from = from + at * (to - from - wanted);
    let from = from.clamp(whole.0, whole.1 - wanted);
    Some((from, from + wanted))
}

/// Moves by a part of what is shown.
fn slide((from, to): Range, whole: Range, by: f64) -> Range {
    let span = to - from;
    let from = (from + by * span).clamp(whole.0, (whole.1 - span).max(whole.0));
    (from, from + span)
}

impl FightView {
    /// `lead` is what comes before the fight, `length` is the fight's, in milliseconds.
    pub(super) fn axis(&self, origin: i64, lead: i64, length: i64) -> Axis {
        // At least a second more, to see who was there before the first change of character:
        // the chart starts in the middle of a slice.
        let lead = match lead {
            ..=0 => 0,
            lead => ((lead + 500) / 1000 + 2) * 1000,
        };
        cut(origin, lead, (length / 1000 + 1) * 1000, self.range(origin))
    }

    fn range(&self, origin: i64) -> Option<Range> {
        let zoom = self.zoom.filter(|zoom| zoom.origin == origin);
        zoom.map(|zoom| zoom.range)
    }

    /// Whether the wheel was for the timeline, rather than for the page.
    fn wheel(&mut self, axis: Axis, event: &ScrollEvent, bounds: Bounds<Pixels>) -> bool {
        let (origin, whole) = (axis.origin, whole(axis));
        let turned = event.delta.pixel_delta(px(20.));
        let (x, y) = (turned.x.as_f32(), turned.y.as_f32());
        let width = bounds.size.width.as_f32().max(1.);
        let range = self.range(origin);
        let range = if event.modifiers.control {
            let at = (event.position.x - bounds.left()).as_f32() / width;
            let by = 0.5f32.powf(y / HALVED);
            scale(range, whole, by.into(), at.clamp(0., 1.).into())
        } else {
            // Some systems turn the wheel sideways themselves while Shift is held.
            let by = match event.modifiers.shift && x == 0. {
                true => y,
                false => x,
            };
            let sideways = event.modifiers.shift || x.abs() > y.abs();
            let Some(range) = range.filter(|_| sideways) else {
                return false;
            };
            Some(slide(range, whole, f64::from(-by / width)))
        };
        self.zoom = range.map(|range| Zoom { origin, range });
        true
    }

    fn press(&mut self, axis: Axis, mouse: Pixels) {
        let zoom = self.zoom.filter(|zoom| zoom.origin == axis.origin);
        self.drag = zoom.map(|zoom| Drag { from: mouse, zoom });
    }

    /// Whether the timeline moved.
    fn drag(&mut self, axis: Axis, event: &MouseMoveEvent, width: Pixels) -> bool {
        // The button may have been released outside the window.
        let held = event.pressed_button == Some(MouseButton::Left);
        self.drag = self.drag.filter(|_| held);
        let Some(Drag { from, zoom }) = self.drag else {
            return false;
        };
        let by = (from - event.position.x).as_f32() / width.as_f32().max(1.);
        let range = slide(zoom.range, whole(axis), by.into());
        self.zoom = Some(Zoom { range, ..zoom });
        true
    }
}

/// Listens to the wheel and to the mouse over the timeline.
pub(super) fn listen(axis: Axis, hitbox: &Hitbox, stats: &Entity<Stats>, window: &mut Window) {
    let bounds = hitbox.bounds;
    let (over, view) = (hitbox.clone(), stats.clone());
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        // Before the page, which would scroll.
        if phase != DispatchPhase::Capture || !over.should_handle_scroll(window) {
            return;
        }
        view.update(cx, |this, cx| {
            if this.fight_view.wheel(axis, event, bounds) {
                cx.stop_propagation();
                cx.notify();
            }
        });
    });
    let (over, view) = (hitbox.clone(), stats.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        let left = event.button == MouseButton::Left;
        if phase == DispatchPhase::Capture && left && over.is_hovered(window) {
            view.update(cx, |this, _| this.fight_view.press(axis, event.position.x));
        }
    });
    let view = stats.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && view.read(cx).fight_view.drag.is_some() {
            view.update(cx, |this, cx| {
                if this.fight_view.drag(axis, event, bounds.size.width) {
                    cx.notify();
                }
            });
        }
    });
}

/// The two ends as they were set: the one that did not move wins under the least shown.
fn between(before: Range, (from, to): Range, whole: Range) -> Option<Range> {
    let (from, to) = if to - from >= LEAST {
        (from, to)
    } else if to == before.1 {
        let from = (to - LEAST).max(whole.0);
        (from, to.max(from + LEAST))
    } else {
        let to = (from + LEAST).min(whole.1);
        (to - LEAST, to)
    };
    (to - from < whole.1 - whole.0).then_some((from, to))
}

/// The slider of the two ends, while its box is open.
pub(super) struct Ends {
    slider: Entity<SliderState>,
    _moved: Subscription,
}

/// On the slider, in whole seconds.
fn ends((from, to): Range) -> (f32, f32) {
    let seconds = |at: f64| (at / 1000.).round() as f32;
    (seconds(from), seconds(to))
}

impl Stats {
    /// What the timeline shows, whole or not.
    fn shown_range(&self, axis: Axis) -> Range {
        let range = self.fight_view.range(axis.origin);
        range.unwrap_or(whole(axis))
    }

    fn show(&mut self, axis: Axis, range: Option<Range>, cx: &mut Context<Self>) {
        let Axis { origin, .. } = axis;
        self.fight_view.zoom = range.map(|range| Zoom { origin, range });
        cx.notify();
    }

    /// Beside the title: what is shown, to choose it with a click, then to go back.
    pub(super) fn zoom_state(&self, axis: Axis, cx: &mut Context<Self>) -> Option<AnyElement> {
        if (axis.lead + axis.total) as f64 <= LEAST {
            return None;
        }
        let text = self.text();
        // As chosen: the slices of the chart may start a little before.
        let (from, to) = ends(self.shown_range(axis));
        let shown = format!("{from} s – {to} s");
        let (opened, stats) = (cx.entity(), cx.entity());
        let choose = Popover::new("choose-range")
            .anchor(Anchor::TopLeft)
            .trigger(
                Button::new("range")
                    .framed()
                    .label(shown)
                    .dropdown_caret(true),
            )
            .on_open_change(move |open, _, cx| {
                opened.update(cx, |this, cx| {
                    this.fight_view.ends = open.then(|| this.ends(axis, cx));
                });
            })
            .content(move |_, window, cx| {
                stats.update(cx, |this, cx| this.range_panel(axis, window, cx))
            });
        let zoomed = self.fight_view.range(axis.origin).is_some();
        let whole = zoomed.then(|| {
            press("whole-fight", text.fight.whole)
                .size(px(CONTROL))
                .justify_center()
                .rounded(px(CORNER))
                .hover(|style| style.bg(theme::hover()))
                .tooltip(move |window, cx| Tooltip::new(text.fight.whole).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.show(axis, None, cx)))
                .child(
                    Icon::new(IconName::Close)
                        .size(px(12.))
                        .text_color(theme::muted()),
                )
        });
        Some(h_flex().child(choose).children(whole).into_any_element())
    }

    fn ends(&self, axis: Axis, cx: &mut Context<Self>) -> Ends {
        let value = ends(self.shown_range(axis));
        let slider = cx.new(|_| {
            let slider = SliderState::new()
                .min((-axis.lead / 1000) as f32)
                .max((axis.total / 1000) as f32);
            slider.step(1.).default_value(value)
        });
        let _moved = cx.subscribe(&slider, move |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(SliderValue::Range(from, to)) = event {
                let set = (f64::from(*from) * 1000., f64::from(*to) * 1000.);
                let range = between(this.shown_range(axis), set, whole(axis));
                this.show(axis, range, cx);
            }
        });
        Ends { slider, _moved }
    }

    fn range_panel(&self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let (_, end) = whole(axis);
        let total = (axis.lead + axis.total) as f64;
        let range = self.shown_range(axis);
        let slider = self.fight_view.ends.as_ref().map(|ends| &ends.slider);
        let slider = slider.map(|slider| {
            // The wheel, a length below or the least shown may have moved the ends.
            let (from, to) = ends(range);
            let now = slider.read(cx).value();
            if (now.start(), now.end()) != (from, to) {
                slider.update(cx, |slider, cx| slider.set_value((from, to), window, cx));
            }
            Slider::new(slider)
                .bg(theme::accent())
                .accessibility_label(text.fight.range)
        });
        let length = |id: usize, label: String, wanted: Option<f64>| {
            let active = match wanted {
                Some(wanted) => (range.1 - range.0 - wanted).abs() < 500.,
                None => range.1 - range.0 >= total,
            };
            press(("length", id), label.clone())
                .px_2()
                .py(px(3.))
                .rounded(px(5.))
                .when(active, |this| this.bg(theme::selected()))
                .hover(|style| style.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // From where it started, unless the fight ends before.
                    let range = wanted.map(|wanted| {
                        let from = this.shown_range(axis).0.min(end - wanted);
                        (from, from + wanted)
                    });
                    this.show(axis, range, cx);
                }))
                .child(label)
        };
        let lengths = LENGTHS.into_iter().filter(|s| s * 1000. < total);
        let lengths = lengths.enumerate();
        let lengths = lengths.map(|(i, s)| length(i + 1, format!("{s} s"), Some(s * 1000.)));
        let lengths: Vec<_> = lengths.collect();
        let (from, to) = ends(range);
        v_flex()
            .w(px(300.))
            .gap_3()
            .text_size(px(12.))
            .child(
                h_flex()
                    .justify_between()
                    .child(format!("{from} s"))
                    .child(format!("{to} s")),
            )
            .child(div().px_2().children(slider))
            .child(
                h_flex()
                    .gap_1()
                    .child(length(0, text.fight.whole_short.into(), None))
                    .children(lengths),
            )
            .child(faint(text.fight.zoom))
    }
}

#[cfg(test)]
mod tests {
    use super::{between, cut, scale, slide};

    const WHOLE: (f64, f64) = (0., 180_000.);
    const MINUTE: (f64, f64) = (0., 60_000.);

    #[test]
    fn the_opening_shows_before_zero() {
        let whole = cut(10_000, 3000, 20_000, None);
        assert_eq!((whole.start, whole.points), (7000, 23));
        assert_eq!(
            (whole.seconds(0), whole.seconds(3)),
            ("-3 s".into(), "0 s".into())
        );
        assert!(whole.shows(1000, 7500));
        // With longer slices, one still starts on the first hit.
        let long = cut(10_000, 3000, 120_000, None);
        assert_eq!((long.start, long.step, long.points), (7000, 3000, 41));
        let long = cut(10_000, 1000, 121_000, None);
        assert_eq!((long.start, long.points), (7000, 42));
        let after = cut(10_000, 3000, 20_000, Some((0., 12_000.)));
        assert_eq!(after.start, 10_000);
        assert!(!after.shows(1000, 9000));
        assert_eq!(
            slide((5000., 15_000.), (-3000., 20_000.), -9.),
            (-3000., 7000.)
        );
    }

    #[test]
    fn a_minute_shown_has_a_point_per_second() {
        let whole = cut(500, 0, 180_000, None);
        assert_eq!((whole.start, whole.step, whole.points), (500, 3000, 60));
        let part = cut(500, 0, 180_000, Some((30_400., 70_400.)));
        assert_eq!((part.start, part.step, part.points), (30_500, 1000, 40));
        // Up to the end of the fight, never past it.
        let end = cut(500, 0, 180_000, Some((169_999., 180_000.)));
        assert_eq!(end.start + end.step * end.points as i64, 180_500);
        assert_eq!(cut(0, 0, 1000, None).points, 2);
    }

    #[test]
    fn the_place_under_the_mouse_stays_there() {
        let (from, to) = scale(None, WHOLE, 0.5, 0.25).unwrap();
        assert_eq!((from, to), (22_500., 112_500.));
        assert_eq!(from + 0.25 * (to - from), 45_000.);
        // At the least, then back to the whole fight.
        let least = scale(Some((20_000., 32_000.)), WHOLE, 0.1, 0.5);
        assert_eq!(least, Some((21_000., 31_000.)));
        assert_eq!(scale(least, WHOLE, 0.5, 0.0), least);
        assert_eq!(scale(least, WHOLE, 20., 0.5), None);
        // A short fight is always whole.
        assert_eq!(scale(None, (0., 8_000.), 0.5, 0.5), None);
    }

    #[test]
    fn moves_within_the_fight() {
        let range = (20_000., 40_000.);
        assert_eq!(slide(range, MINUTE, 0.5), (30_000., 50_000.));
        assert_eq!(slide(range, MINUTE, 9.), (40_000., 60_000.));
        assert_eq!(slide(range, MINUTE, -9.), (0., 20_000.));
    }

    #[test]
    fn the_end_that_moves_stops_at_the_least() {
        let before = (20_000., 40_000.);
        let between = |from, to| between(before, (from, to), MINUTE);
        assert_eq!(between(5_000., 40_000.), Some((5_000., 40_000.)));
        assert_eq!(between(38_000., 40_000.), Some((30_000., 40_000.)));
        assert_eq!(between(20_000., 21_000.), Some((20_000., 30_000.)));
        assert_eq!(between(0., 60_000.), None);
    }
}
