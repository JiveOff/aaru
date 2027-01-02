//! Cooldown of each character's skill during a fight, on the axis of the timeline.

use aaru_core::combat::recharge::{Recharge, Slope};

use super::buffs::Axis;
use super::curves::Curves;
use super::gauges::{badge, fold, track};
use super::*;

pub(super) struct Line {
    recharge: Recharge,
    color: Hsla,
    weapon: Option<u64>,
}

pub(super) fn lines(fight: &Fight, curves: &Curves) -> Vec<Line> {
    let recharges = fight.recharges().into_iter();
    let lines = recharges.map(|recharge| {
        let gear = fight.gear.as_ref();
        let weapon = gear.and_then(|gear| gear.weapon(gear.character(recharge.avatar)?));
        Line {
            color: curves.color(recharge.avatar),
            weapon: weapon.map(|weapon| weapon.id),
            recharge,
        }
    });
    lines.collect()
}

impl Stats {
    /// Folded at first, below everything: most players do not need it.
    pub(super) fn recharges(
        &self,
        lines: &[Line],
        axis: Axis,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if lines.is_empty() {
            return None;
        }
        let open = self.settings.show_recharges;
        let label = self.text().fight.recharges;
        let header = h_flex()
            .px_2()
            .py_2()
            .border_t_1()
            .border_color(theme::border())
            .child(fold("fold-recharges", label, open).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.settings.show_recharges = !open;
                    this.save();
                    cx.notify();
                },
            )));
        let rows = lines.iter().filter(|_| open).enumerate();
        let rows = rows.map(|(i, line)| self.recharge(i, line, axis));
        Some(
            v_flex().child(header).child(
                v_flex()
                    .gap_3()
                    .when(open, |this| this.pb_3())
                    .children(rows),
            ),
        )
    }

    fn recharge(&self, index: usize, line: &Line, axis: Axis) -> impl IntoElement + use<> {
        let Line {
            recharge, color, ..
        } = line;
        let uses = recharge.uses.iter().filter(|at| axis.shows(**at, **at));
        let uses = uses.map(|at| badge("E", axis.place(*at), *color));
        let resets = recharge.resets.iter().filter(|r| axis.shows(r.at, r.at));
        let resets = resets.map(|reset| {
            let weapon = line.weapon.filter(|_| reset.by_weapon);
            let icon = match weapon {
                Some(weapon) => picture("weapons", weapon).size(px(14.)).into_any_element(),
                None => Icon::new(IconName::RefreshCw)
                    .size(px(10.))
                    .into_any_element(),
            };
            div()
                .absolute()
                .top(px(-4.))
                .bottom_0()
                .left(relative(axis.place(reset.at)))
                .border_l_1()
                .border_color(theme::text())
                .child(
                    h_flex()
                        .absolute()
                        .bottom(px(-3.))
                        .left(px(4.))
                        .size(px(18.))
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(theme::text())
                        .bg(theme::background())
                        .child(icon),
                )
        });
        let start = axis.origin - axis.lead;
        let slopes = recharge.slopes(start, axis.origin + axis.total);
        let slopes = slopes.into_iter().filter(|s| axis.shows(s.from, s.to));
        let slopes = slopes.map(|slope| clip(slope, axis)).collect();
        let name = self.names.avatar(recharge.avatar);
        track(("recharge", index), recharge.avatar, name.into()).child(
            div()
                .relative()
                .size_full()
                .child(area(slopes, *color))
                .children(resets)
                .children(uses),
        )
    }

    pub(super) fn recharge_news(
        &self,
        lines: &[Line],
        from: i64,
        to: i64,
    ) -> Option<impl IntoElement + use<>> {
        if !self.settings.show_recharges {
            return None;
        }
        let text = self.text();
        let known = lines.iter().filter(|line| line.recharge.is_known());
        let rows: Vec<_> = known
            .map(|line| {
                let Recharge { avatar, told, .. } = line.recharge;
                let left = line.recharge.left(to).unwrap_or_default();
                // To the tenth shown.
                let left = if left < 0.05 {
                    text.fight.ready.to_owned()
                } else if told {
                    text.still(left)
                } else {
                    text.still_about(left)
                };
                let mut resets = line.recharge.resets.iter();
                let reset = resets.find(|reset| (from..to).contains(&reset.at));
                let reset = reset.map(|reset| {
                    let weapon = line.weapon.filter(|_| reset.by_weapon);
                    let words = match weapon {
                        Some(weapon) => text.reset_by(&self.names.weapon(weapon)),
                        None => text.fight.reset.to_owned(),
                    };
                    small_text(words).pl(px(24.)).text_size(px(11.))
                });
                let name = div().flex_1().truncate().child(self.names.avatar(avatar));
                let line = h_flex()
                    .gap_2()
                    .child(portrait(avatar, 16.))
                    .child(name)
                    .child(left);
                v_flex().child(line).children(reset)
            })
            .collect();
        (!rows.is_empty()).then(|| {
            v_flex()
                .pt(px(6.))
                .mt(px(2.))
                .gap(px(5.))
                .border_t_1()
                .border_color(theme::border())
                .child(small_text(text.fight.recharges.into()))
                .children(rows)
        })
    }
}

/// A slope as drawn: its ends from 0 to 1, across then up.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawn {
    from: (f32, f32),
    to: (f32, f32),
    ready: bool,
}

/// `Axis::place` brings back to the edges what is outside: the heights follow.
fn clip(slope: Slope, axis: Axis) -> Drawn {
    let half = axis.step / 2;
    let first = axis.start + half;
    let last = first + axis.step * (axis.points as i64 - 1).max(1);
    let (low, high) = slope.levels;
    let length = (slope.to - slope.from).max(1) as f32;
    let level = |at: i64| low + (high - low) * (at - slope.from) as f32 / length;
    let end = |at: i64| {
        let at = at.clamp(first, last).clamp(slope.from, slope.to);
        (axis.place(at), level(at))
    };
    Drawn {
        from: end(slope.from),
        to: end(slope.to),
        ready: slope.ready,
    }
}

fn area(slopes: Vec<Drawn>, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let width = bounds.size.width;
            let base = bounds.bottom();
            let place = |(across, level): (f32, f32)| {
                let x = bounds.left() + px((across * width.as_f32()).round());
                point(x, base - (bounds.size.height - px(1.)) * level)
            };
            let floor = point(bounds.left(), base - px(1.));
            let floor = Bounds::new(floor, size(width, px(1.)));
            window.paint_quad(fill(floor, theme::border()));
            for slope in &slopes {
                let (from, to) = (place(slope.from), place(slope.to));
                if from.x >= to.x {
                    continue;
                }
                let mut under = PathBuilder::fill();
                under.move_to(point(from.x, base));
                under.line_to(from);
                under.line_to(to);
                under.line_to(point(to.x, base));
                under.close();
                let mut line = PathBuilder::stroke(px(1.));
                line.move_to(from);
                line.line_to(to);
                let opacity = if slope.ready { 0.42 } else { 0.18 };
                // A shape that cannot be drawn is not worth stopping for.
                if let Ok(under) = under.build() {
                    window.paint_path(under, color.opacity(opacity));
                }
                if let Ok(line) = line.build() {
                    window.paint_path(line, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::{Axis, Slope, clip};

    #[test]
    fn a_zoom_cuts_a_slope_at_the_right_height() {
        let axis = Axis {
            origin: 0,
            total: 20_000,
            lead: 0,
            start: 4500,
            step: 1000,
            points: 6,
        };
        let slope = Slope {
            from: 0,
            to: 20_000,
            levels: (0.0, 1.0),
            ready: false,
        };
        let drawn = clip(slope, axis);
        assert_eq!((drawn.from, drawn.to), ((0.0, 0.25), (1.0, 0.5)));
    }
}
