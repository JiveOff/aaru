//! Timeline of a fight: the DPS, who was on the field, energy, buffs and HP, on one axis.

use aaru_core::combat::Tally;
use aaru_core::export::gcsim::{self, Stay};

use super::auras::{Choice, Track};
use super::buffs::{self, Axis, HitKey};
use super::curves::{Curves, Drawn, HEIGHT, scale};
use super::gauges::{Row, Section, rows};
use super::reactions::lanes;
use super::recharges::Line;
use super::strikes::Strike;
use super::*;

/// Something that the mouse can point at.
#[derive(Clone, Copy)]
struct Stop {
    from: i64,
    to: i64,
    /// On the chart, from 0 to 1.
    place: f32,
}

fn slices(axis: Axis) -> impl Iterator<Item = Stop> {
    let last = (axis.points.max(2) - 1) as f32;
    (0..axis.points).map(move |i| {
        let from = axis.start + i as i64 * axis.step;
        Stop {
            from,
            to: from + axis.step,
            place: i as f32 / last,
        }
    })
}

fn stop(group: &[&Strike], axis: Axis) -> Stop {
    let times = group.iter().map(|s| s.hit.at);
    let from = times.clone().min().unwrap_or(axis.start);
    let to = times.max().unwrap_or(from);
    Stop {
        from,
        to: to + 1,
        place: axis.place(i64::midpoint(from, to)),
    }
}

/// `x` is from 0 to 1, as the places.
fn nearest(x: f32, stops: &[Stop]) -> Option<usize> {
    let away = |stop: &Stop| (stop.place - x).abs();
    let stops = stops.iter().enumerate();
    let nearest = stops.min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)));
    nearest.map(|(i, _)| i)
}

/// Left of everything, for the values of the chart and the portraits.
pub(super) const GUTTER: f32 = 48.;
pub(super) const MARGIN: f32 = 14.;
/// Part of the width below which a stay has no room for a portrait.
const FACED: f32 = 0.025;
const LINE: f32 = 14.;
/// Width of what is lit under the mouse, at least.
const LIT: f32 = 10.;
/// How far the mouse may go during a click.
const STILL: f32 = 4.;
/// Labels of the axis, at most.
const TICKS: i64 = 9;

/// The hit, or the DPS, that the chart has to fit.
fn highest(each_hit: bool, strikes: &[Strike], drawn: &[Drawn]) -> f64 {
    if each_hit {
        let damage = strikes.iter().map(|s| f64::from(s.hit.damage));
        damage.fold(0.0, f64::max)
    } else {
        let values = drawn.iter().flat_map(|curve| &curve.dps);
        values.copied().fold(0.0, f64::max)
    }
}

impl Stats {
    pub(super) fn timeline(
        &self,
        fight: &Fight,
        tally: Tally,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let curves = self.curves(fight, tally, model);
        let header = self.curves_header(&curves, cx);
        let each_hit = self.fight_view.each_hit;
        let body = curves.axis.map(|axis| {
            let axis = if each_hit { axis.exact() } else { axis };
            let stays = shown(gcsim::stays(fight, self.settings.show_walks), axis);
            let field = self.field(&stays, axis, &curves);
            let energy = rows(fight, Section::Energy, &curves);
            let health = rows(fight, Section::Health, &curves);
            let recharges = recharges::lines(fight, &curves);
            let (enemies, tracks) = self.tracks(fight);
            let lanes = lanes(fight);
            let buffs = self.buffs(fight, model, axis, cx);
            let strikes = if each_hit {
                self.strikes(tally, axis, &curves)
            } else {
                Vec::new()
            };
            let groups = strikes::targets(&strikes, axis);
            let drawn = self.drawn(curves);
            let stops: Rc<[Stop]> = if each_hit {
                groups.iter().map(|group| stop(group, axis)).collect()
            } else {
                slices(axis).collect()
            };
            let keys = groups
                .iter()
                .map(|group| group.iter().map(|s| buffs::key(s.hit)));
            let keys: Rc<[Rc<[HitKey]>]> = keys.map(Iterator::collect).collect();
            let under = self.fight_view.under_mouse.filter(|i| *i < stops.len());
            let highest = highest(each_hit, &strikes, &drawn);
            let (top, levels) = scale(highest);
            let swaps: Vec<f32> = stays.iter().skip(1).map(|s| axis.place(s.from)).collect();
            let chart = if each_hit {
                let under = under.map(|i| &*groups[i]);
                strikes::chart(&strikes, under, axis, top).into_any_element()
            } else {
                curves::chart(&drawn, axis.points, top).into_any_element()
            };
            let dots = under
                .filter(|_| !each_hit)
                .map(|i| dots(&drawn, i, axis, top));
            let above = div()
                .relative()
                .h(px(HEIGHT))
                .children(levels.iter().map(|level| self.level(*level, top)))
                .child(
                    across()
                        .children(opening(axis))
                        .child(backdrop(levels.iter().map(|l| l / top).collect(), swaps))
                        .child(chart)
                        .children(dots),
                );
            v_flex()
                .relative()
                .child(above)
                .child(field)
                .children(self.reactions(&lanes, axis, cx))
                .children(self.gauges(Section::Energy, &energy, axis, cx))
                .children(self.auras(&enemies, &tracks, axis, cx))
                .children(buffs)
                .children(self.gauges(Section::Health, &health, axis, cx))
                .children(self.recharges(&recharges, axis, cx))
                .child(across().child(self.follow_mouse(stops.clone(), keys, axis, cx)))
                .children(under.map(|i| {
                    let values = if each_hit {
                        self.strike_details(fight, &groups[i]).into_any_element()
                    } else {
                        self.slice(&drawn, i).into_any_element()
                    };
                    let Stop { from, to, .. } = stops[i];
                    let news = self.reaction_news(&lanes, from, to);
                    let values = v_flex().gap(px(5.)).child(values).children(news);
                    let gauges = [&energy[..], &health];
                    across().child(self.at_mouse(
                        (stops[i], axis),
                        &stays,
                        values.into_any_element(),
                        gauges,
                        (&enemies, &tracks),
                        &recharges,
                    ))
                }))
        });
        div().flex_shrink_0().px_5().pt_4().child(
            v_flex()
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .overflow_hidden()
                .child(header)
                .children(body),
        )
    }

    fn level(&self, level: f64, top: f64) -> impl IntoElement + use<> {
        div()
            .absolute()
            .left_0()
            .w(px(GUTTER - 8.))
            .top(px(height(level, top) - 7.))
            .text_right()
            .text_size(px(10.))
            .line_height(px(14.))
            .text_color(theme::muted())
            .child(self.text().round(level))
    }

    /// Who is on the field, with what they do there, then the time.
    fn field(&self, stays: &[Stay], axis: Axis, curves: &Curves) -> impl IntoElement + use<> {
        let bars = stays.iter().enumerate().map(|(i, stay)| {
            let (from, to) = (axis.place(stay.from), axis.place(stay.to));
            let color = curves.color(stay.avatar);
            let words = stay.words.join(" ");
            let name = self.names.avatar(stay.avatar);
            let hint: SharedString = format!("{name} · {words}")
                .trim_end_matches(" · ")
                .to_owned()
                .into();
            let bar = h_flex()
                .id(("stay", i))
                .size_full()
                .rounded(px(5.))
                .overflow_hidden()
                .border_l_3()
                .border_color(color)
                .bg(color.opacity(0.22))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .when(to - from >= FACED, |this| {
                    this.px(px(5.))
                        .gap(px(6.))
                        .child(portrait(stay.avatar, 20.))
                        .child(notation(stay.words.clone()))
                });
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(relative(from))
                .w(relative(to - from))
                .min_w(px(4.))
                .pr(px(2.))
                .child(bar)
        });
        let every = tick(axis);
        let first = axis.start - axis.origin;
        let ticks = (first.div_euclid(every)..).map(|i| i * every);
        let ticks = ticks.skip_while(|t| *t < first);
        let ticks = ticks.take_while(|t| *t < first + axis.step * axis.points as i64);
        let ticks = ticks.map(|t| {
            div()
                .absolute()
                .left(relative(axis.place(axis.origin + t)))
                .ml(px(-20.))
                .w(px(40.))
                .text_center()
                .child(format!("{} s", t / 1000))
        });
        v_flex()
            .pt_1()
            .pb_2()
            .pl(px(GUTTER))
            .pr(px(MARGIN))
            .gap_2()
            .child(div().relative().h(px(LINE * 2. + 4.)).children(bars))
            .child(
                div()
                    .relative()
                    .h(px(14.))
                    .text_size(px(10.))
                    .line_height(px(14.))
                    .text_color(theme::muted())
                    .children(ticks),
            )
    }

    /// Keeps `under_mouse` right, and lights what is there through the whole timeline. A click
    /// on the chart opens the hits there: `hits` has those of each stop, or nothing with the
    /// curves. Not below the chart: this layer covers the buttons there too.
    fn follow_mouse(
        &self,
        stops: Rc<[Stop]>,
        hits: Rc<[Rc<[HitKey]>]>,
        axis: Axis,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let shown = self.fight_view.under_mouse;
        let was_on_chart = self.fight_view.on_chart;
        let lit = shown.and_then(|i| stops.get(i)).copied();
        let stats = cx.entity();
        let under = move |mouse: Point<Pixels>, hitbox: &Hitbox, window: &Window| {
            let bounds = hitbox.bounds;
            // Not through a box open above.
            if !hitbox.is_hovered(window) {
                return None;
            }
            let x = (mouse.x - bounds.left()).as_f32();
            nearest(x / bounds.size.width.as_f32().max(1.), &stops)
        };
        canvas(
            |bounds, window, _| {
                let chart = Bounds::new(bounds.origin, size(bounds.size.width, px(HEIGHT)));
                [bounds, chart].map(|area| window.insert_hitbox(area, HitboxBehavior::Normal))
            },
            move |bounds, [hitbox, chart], window, cx| {
                zoom::listen(axis, &hitbox, &stats, window);
                if let Some(hits) = shown.and_then(|i| hits.get(i)) {
                    window.set_cursor_style(CursorStyle::PointingHand, &chart);
                    open_on_click(hits.clone(), &chart, &stats, window);
                }
                let correct = move |now: Option<usize>, on_chart: bool, cx: &mut App| {
                    if (now, on_chart) != (shown, was_on_chart) {
                        stats.update(cx, |this, cx| {
                            this.fight_view.under_mouse = now;
                            this.fight_view.on_chart = on_chart;
                            cx.notify();
                        });
                    }
                };
                // The page may have moved under a mouse that did not.
                let now = under(window.mouse_position(), &hitbox, window);
                let on_chart = chart.is_hovered(window);
                if (now, on_chart) != (shown, was_on_chart) {
                    let correct = correct.clone();
                    window.defer(cx, move |_, cx| correct(now, on_chart, cx));
                }
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let on_chart = chart.is_hovered(window);
                        correct(under(event.position, &hitbox, window), on_chart, cx);
                    }
                });
                if let Some(stop) = lit {
                    light(stop, axis, bounds, window);
                }
            },
        )
        .absolute()
        .inset_0()
    }

    fn slice(&self, drawn: &[Drawn], index: usize) -> impl IntoElement + use<> {
        let lines = drawn.iter().map(|curve| {
            h_flex()
                .gap_2()
                .child(dot(curve.color))
                .child(div().flex_1().child(curve.name.clone()))
                .child(self.text().number(curve.dps[index]))
        });
        v_flex().gap(px(5.)).children(lines)
    }

    /// What was going on there: beside it, on the side that has room.
    fn at_mouse(
        &self,
        (stop, axis): (Stop, Axis),
        stays: &[Stay],
        values: AnyElement,
        [energy, health]: [&[Row]; 2],
        (enemies, tracks): (&[Choice], &[Track]),
        recharges: &[Line],
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let Stop { from, to, place } = stop;
        let at = i64::midpoint(from, to);
        let each_hit = self.fight_view.each_hit;
        let when = if each_hit {
            text.exact_seconds((from - axis.origin) as f64 / 1000.)
        } else {
            let [from, to] = [from, to].map(|at| (at - axis.origin) / 1000);
            format!("{from} s – {to} s")
        };
        let on = stays.iter().rfind(|s| (s.from..s.to).contains(&at));
        let played = on.filter(|_| !each_hit).map(|s| s.words.join(" "));
        let played = played.filter(|p| !p.is_empty());
        let on = on.map(|s| format!("· {} {}", self.names.avatar(s.avatar), text.fight.on_field));
        v_flex()
            .absolute()
            .top(px(8.))
            .map(|this| {
                if place < 0.6 {
                    this.left(relative(axis.place(to))).ml(px(12.))
                } else {
                    this.right(relative(1. - axis.place(from))).mr(px(12.))
                }
            })
            .w(px(300.))
            .px_3()
            .py_2()
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::sidebar())
            .shadow_md()
            .text_size(px(12.))
            .child(
                h_flex()
                    .gap_1()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(when))
                    .children(on.map(small_text)),
            )
            // In a long fight, there is no room for it under the chart.
            .children(played.map(small_text))
            .child(values)
            .children(self.gauge_news(Section::Energy, energy, from, to))
            .children(self.aura_news(enemies, tracks, from, to))
            .children(self.gauge_news(Section::Health, health, from, to))
            .children(self.recharge_news(recharges, from, to))
    }
}

fn shown(stays: Vec<Stay>, axis: Axis) -> Vec<Stay> {
    let end = axis.start + axis.step * axis.points as i64;
    let seen = stays.into_iter();
    seen.filter(|s| s.from < end && s.to > axis.start)
        .filter(|s| axis.shows(s.from, s.to))
        .collect()
}

/// Round seconds between two labels of the axis.
fn tick(axis: Axis) -> i64 {
    let length = axis.step * axis.points as i64;
    let steps = [1, 2, 5, 10, 15, 30, 60, 120, 300].map(|s| s * 1000);
    let found = steps.into_iter().find(|step| length / step < TICKS);
    found.unwrap_or(600_000)
}

/// Darker up to the first hit: nothing is counted there.
fn opening(axis: Axis) -> Option<impl IntoElement> {
    let shown = axis.place(axis.origin);
    (axis.start < axis.origin).then(|| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(relative(shown))
            .bg(theme::hover())
            .border_r_1()
            .border_color(theme::muted())
    })
}

fn across() -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(GUTTER))
        .right(px(MARGIN))
}

fn height(value: f64, top: f64) -> f32 {
    HEIGHT * (1.0 - (value / top) as f32)
}

fn dots(drawn: &[Drawn], index: usize, axis: Axis, top: f64) -> impl IntoElement {
    let place = index as f32 / (axis.points.max(2) - 1) as f32;
    let dots = drawn.iter().map(move |curve| {
        div()
            .absolute()
            .left(relative(place))
            .top(px(height(curve.dps[index], top) - 3.5))
            .ml(px(-3.5))
            .size(px(7.))
            .rounded_full()
            .bg(curve.color)
    });
    div().absolute().inset_0().children(dots)
}

/// As many actions as there is room for, on two lines: never a part of one.
fn notation(words: Vec<String>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let style = window.text_style();
            let shape = |text: String| {
                let run = TextRun {
                    len: text.len(),
                    font: style.font(),
                    color: style.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let system = window.text_system();
                system.shape_line(text.into(), px(12.), &[run], None)
            };
            let measure = |text: &str| shape(text.to_owned()).width().as_f32();
            let lines = fit(&words, bounds.size.width.as_f32(), measure);
            let shaped: Vec<_> = lines.into_iter().map(shape).collect();
            let height = px(LINE) * shaped.len() as f32;
            let top = bounds.top() + (bounds.size.height - height) / 2.;
            for (i, line) in shaped.into_iter().enumerate() {
                let origin = point(bounds.left(), top + px(LINE) * i as f32);
                // A line that cannot be drawn is not worth stopping for.
                let _ = line.paint(origin, px(LINE), TextAlign::Left, None, window, cx);
            }
        },
    )
    .flex_1()
    .min_w_0()
    .h_full()
}

/// Cut between two actions, with "…" once something is missing.
fn fit(words: &[String], width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut rest = words;
    while !rest.is_empty() && lines.len() < 2 {
        let last = lines.len() == 1;
        let line = (1..=rest.len()).rev().find_map(|count| {
            let mut line = rest[..count].join(" ");
            if last && count < rest.len() {
                line.push_str(" …");
            }
            (measure(&line) <= width).then_some((line, count))
        });
        let Some((line, count)) = line else {
            // Too long for this line, even alone.
            if measure("…") <= width {
                lines.push("…".into());
            }
            break;
        };
        lines.push(line);
        rest = &rest[count..];
    }
    lines
}

fn backdrop(levels: Vec<f64>, swaps: Vec<f32>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for level in levels {
                let y = bounds.top() + bounds.size.height * (1.0 - level as f32);
                let mut x = bounds.left();
                while x < bounds.right() {
                    let end = point((x + px(3.)).min(bounds.right()), y + px(1.));
                    let dash = Bounds::from_corners(point(x, y), end);
                    window.paint_quad(fill(dash, theme::border()));
                    x += px(7.);
                }
            }
            for swap in swaps {
                let x = bounds.left() + bounds.size.width * swap;
                let end = point(x + px(1.), bounds.bottom());
                let line = Bounds::from_corners(point(x, bounds.top()), end);
                window.paint_quad(fill(line, theme::selected()));
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Not after a move, which is for a zoomed timeline to follow.
fn open_on_click(hits: Rc<[HitKey]>, hitbox: &Hitbox, stats: &Entity<Stats>, window: &mut Window) {
    let (over, view) = (hitbox.clone(), stats.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        let left = event.button == MouseButton::Left;
        if phase == DispatchPhase::Bubble && left && over.is_hovered(window) {
            view.update(cx, |this, _| this.fight_view.pressed = Some(event.position));
        }
    });
    let (over, view) = (hitbox.clone(), stats.clone());
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
            return;
        }
        view.update(cx, |this, cx| {
            let from = this.fight_view.pressed.take();
            let still = from.is_some_and(|from| {
                let moved = event.position - from;
                moved.x.as_f32().hypot(moved.y.as_f32()) < STILL
            });
            if still && over.is_hovered(window) {
                this.open_hits(hits.clone(), window, cx);
            }
        });
    });
}

fn light(stop: Stop, axis: Axis, bounds: Bounds<Pixels>, window: &mut Window) {
    let x = |place: f32| bounds.left() + bounds.size.width * place;
    let middle = x(stop.place);
    let left = x(axis.place(stop.from)).min(middle - px(LIT / 2.));
    let right = x(axis.place(stop.to)).max(middle + px(LIT / 2.));
    let mut paint = |left: Pixels, right: Pixels, opacity: f32| {
        let area = Bounds::from_corners(point(left, bounds.top()), point(right, bounds.bottom()));
        window.paint_quad(fill(area, theme::text().opacity(opacity)));
    };
    paint(left, right, 0.07);
    paint(left, left + px(1.), 0.3);
    paint(right - px(1.), right, 0.3);
}

#[cfg(test)]
mod tests {
    use super::{Axis, fit, nearest, slices, tick};

    #[test]
    fn points_at_the_nearest_thing() {
        let axis = Axis {
            origin: 0,
            total: 5000,
            lead: 0,
            start: 0,
            step: 1000,
            points: 5,
        };
        let stops: Vec<_> = slices(axis).collect();
        assert_eq!(nearest(0.0, &stops), Some(0));
        assert_eq!(nearest(0.4, &stops), Some(2));
        assert_eq!(nearest(1.2, &stops), Some(4));
        assert_eq!((stops[2].from, stops[2].to), (2000, 3000));
        assert_eq!(nearest(0.5, &[]), None);
    }

    #[test]
    fn cuts_the_actions_between_two_of_them() {
        let words = ["E", "Q", "N2C", "N3D"].map(String::from);
        let fit = |width| fit(&words, width, |text| text.chars().count() as f32);
        assert_eq!(fit(20.), ["E Q N2C N3D"]);
        assert_eq!(fit(8.), ["E Q N2C", "N3D"]);
        assert_eq!(fit(5.), ["E Q", "N2C …"]);
        assert_eq!(fit(3.), ["E Q", "…"]);
        assert_eq!(fit(0.), Vec::<String>::new());
    }

    #[test]
    fn keeps_few_labels_on_the_axis() {
        let axis = |points, step| Axis {
            origin: 0,
            total: step * points as i64,
            lead: 0,
            start: 0,
            step,
            points,
        };
        assert_eq!(tick(axis(42, 1000)), 5000);
        assert_eq!(tick(axis(8, 1000)), 1000);
        assert_eq!(tick(axis(60, 3000)), 30_000);
    }
}
