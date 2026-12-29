//! Energy and HP of each character during a fight, on the axis of the timeline.

use aaru_core::combat::{Cause, EntityId, Gauge, Special, Vital};

use super::buffs::Axis;
use super::curves::Curves;
use super::timeline::{GUTTER, MARGIN};
use super::*;

const HEIGHT: f32 = 26.;

/// Which gauges a section shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Energy,
    Health,
}

impl Section {
    fn holds(self, gauge: Gauge) -> bool {
        (self == Self::Health) == (gauge == Gauge::Hp)
    }
}

/// One character's gauge.
pub(super) struct Row<'a> {
    avatar: u64,
    color: Hsla,
    changes: Vec<&'a Vital>,
    /// Amount from which the burst can be used.
    ready: Option<f32>,
    special: Option<Special>,
}

/// From a time to the next one: how full it was.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    from: f32,
    to: f32,
    level: f32,
    ready: bool,
}

/// What happened to a gauge during a slice of the chart.
#[derive(Debug, Default, PartialEq)]
struct News {
    gained: f32,
    lost: f32,
    /// Particles and orbs that came while it was full.
    wasted: usize,
}

impl Row<'_> {
    fn max(&self) -> Option<f32> {
        self.changes.iter().rev().find_map(|v| v.max)
    }

    /// The last amount known before this time.
    fn at(&self, time: i64) -> Option<&Vital> {
        let known = self.changes.partition_point(|v| v.at < time);
        self.changes.get(known.max(1) - 1).copied()
    }

    fn steps(&self, axis: Axis) -> Vec<Step> {
        let ends = self.changes.iter().skip(1).map(|v| axis.place(v.at));
        let steps = self.changes.iter().zip(ends.chain([1.0]));
        let steps = steps.filter_map(|(vital, to)| {
            let max = vital.max.filter(|max| *max > 0.0)?;
            Some(Step {
                from: axis.place(vital.at),
                to,
                level: (vital.value / max).clamp(0.0, 1.0),
                ready: self.is_ready(vital),
            })
        });
        steps.collect()
    }

    fn is_ready(&self, vital: &Vital) -> bool {
        // Energy is not always a whole number.
        self.ready
            .is_some_and(|needed| vital.value >= needed - 0.01)
    }

    fn bursts(&self) -> impl Iterator<Item = i64> {
        let spent = self.changes.iter().filter(|v| is_burst(v));
        spent.map(|v| v.at)
    }

    fn news(&self, from: i64, to: i64) -> News {
        let mut news = News::default();
        let during = self.changes.iter().filter(|v| (from..to).contains(&v.at));
        for vital in during.filter(|v| !is_burst(v)) {
            match vital.change.unwrap_or_default() {
                gain if gain > 0.0 => news.gained += gain,
                0.0 if pickup(vital).is_some() => news.wasted += 1,
                loss => news.lost -= loss,
            }
        }
        news
    }
}

fn is_burst(vital: &Vital) -> bool {
    vital.cause == Some(Cause::Burst)
}

/// A particle or an orb, and which.
fn pickup(vital: &Vital) -> Option<Cause> {
    vital
        .cause
        .filter(|cause| matches!(cause, Cause::Particle(_) | Cause::Orb(_)))
}

/// Particles and orbs picked up during a slice: every character gets something of each.
fn pickups(rows: &[Row], from: i64, to: i64) -> Vec<(Cause, usize)> {
    let mut most: Vec<(Cause, usize)> = Vec::new();
    for row in rows {
        let mut own: Vec<(Cause, usize)> = Vec::new();
        let during = row.changes.iter().filter(|v| (from..to).contains(&v.at));
        for cause in during.filter_map(|v| pickup(v)) {
            match own.iter_mut().find(|(c, _)| *c == cause) {
                Some((_, count)) => *count += 1,
                None => own.push((cause, 1)),
            }
        }
        for (cause, count) in own {
            match most.iter_mut().find(|(c, _)| *c == cause) {
                Some((_, known)) => *known = count.max(*known),
                None => most.push((cause, count)),
            }
        }
    }
    most
}

/// The gauges of the team, in its order. None in the fights saved before they were read.
pub(super) fn rows<'a>(fight: &'a Fight, section: Section, curves: &Curves) -> Vec<Row<'a>> {
    let place = |avatar: &u64| fight.team.iter().position(|a| a == avatar);
    // The usual team is sometimes already back in the last messages of a challenge.
    let played = |id: &EntityId| fight.field.iter().any(|(_, on)| on == id);
    let own = fight.own.iter();
    let own = own.filter(|(id, avatar)| place(avatar).is_some() || played(id));
    let mut team: Vec<(EntityId, u64)> = own.map(|(id, a)| (*id, *a)).collect();
    team.sort_by_key(|(_, avatar)| place(avatar).unwrap_or(usize::MAX));
    let rows = team.into_iter().map(|(id, avatar)| {
        let own = fight.vitals.iter().filter(|v| v.entity == id);
        let changes: Vec<&Vital> = own.filter(|v| section.holds(v.gauge)).collect();
        let special = Special::of(avatar).filter(|_| section == Section::Energy);
        let max = changes.iter().rev().find_map(|v| v.max);
        Row {
            avatar,
            color: curves.color(avatar),
            changes,
            ready: match special {
                Some(special) => Some(special.needed as f32),
                None => max.filter(|_| section == Section::Energy),
            },
            special,
        }
    });
    rows.filter(|row| row.max().is_some()).collect()
}

impl Stats {
    /// A section that folds, with a line per character.
    pub(super) fn gauges(
        &self,
        section: Section,
        rows: &[Row],
        axis: Axis,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if rows.is_empty() {
            return None;
        }
        let text = self.text();
        let open = self.gauges_open(section);
        let label = match section {
            Section::Energy => text.fight.energy,
            Section::Health => text.fight.health,
        };
        let header = h_flex()
            .px_2()
            .py_2()
            .border_t_1()
            .border_color(theme::border())
            .child(fold("fold-gauges", label, open).on_click(cx.listener(
                move |this, _, _, cx| {
                    match section {
                        Section::Energy => this.settings.show_energy = !open,
                        Section::Health => this.settings.show_health = !open,
                    }
                    this.save();
                    cx.notify();
                },
            )));
        let lines = rows.iter().filter(|_| open).enumerate();
        let lines = lines.map(|(i, row)| self.gauge(i, row, axis));
        Some(
            v_flex()
                .id(match section {
                    Section::Energy => "energy",
                    Section::Health => "health",
                })
                .child(header)
                .child(
                    v_flex()
                        .gap_3()
                        .when(open, |this| this.pb_3())
                        .children(lines),
                ),
        )
    }

    pub(super) fn gauges_open(&self, section: Section) -> bool {
        match section {
            Section::Energy => self.settings.show_energy,
            Section::Health => self.settings.show_health,
        }
    }

    fn gauge(&self, index: usize, row: &Row, axis: Axis) -> impl IntoElement + use<> {
        let mut hint = self.names.avatar(row.avatar);
        if let Some(special) = row.special {
            hint = format!("{hint} · {}", self.text().special_energy(special));
        }
        let hint = SharedString::from(hint);
        let color = row.color;
        let bursts = row.bursts().map(move |at| {
            div()
                .absolute()
                .top(px(-6.))
                .left(relative(axis.place(at)))
                .ml(px(-8.))
                .size(px(16.))
                .rounded(px(4.))
                .bg(color)
                .text_center()
                .text_size(px(10.))
                .line_height(px(16.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::background())
                .child("Q")
        });
        h_flex()
            .relative()
            .h(px(HEIGHT))
            .pl(px(GUTTER))
            .pr(px(MARGIN))
            .child(
                div()
                    .id(("gauge", index))
                    .absolute()
                    .left(px(14.))
                    .top(px(1.))
                    .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                    .child(portrait(row.avatar, 24.)),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(area(row.steps(axis), color))
                    .children(bursts),
            )
    }

    /// Each gauge during a slice of the chart, for the box beside the line.
    pub(super) fn gauge_news(
        &self,
        section: Section,
        rows: &[Row],
        from: i64,
        to: i64,
    ) -> Option<impl IntoElement + use<>> {
        if rows.is_empty() || !self.gauges_open(section) {
            return None;
        }
        let text = self.text();
        let picked = pickups(rows, from, to);
        let picked = picked
            .iter()
            .map(|(cause, count)| text.pickup(*cause, *count));
        let title = match picked.collect::<Vec<_>>() {
            picked if picked.is_empty() => match section {
                Section::Energy => text.fight.energy.to_owned(),
                Section::Health => text.fight.health.to_owned(),
            },
            picked => picked.join(", "),
        };
        let lines = rows.iter().filter_map(|row| {
            let now = row.at(to)?;
            let news = row.news(from, to);
            let gain = |amount: f32, sign: &str, color: Hsla| {
                let amount = match section {
                    Section::Energy => text.one_decimal(amount),
                    Section::Health => text.number(f64::from(amount)),
                };
                div().text_color(color).child(format!("{sign}{amount}"))
            };
            // The game shows whole numbers, and is only full once it is.
            let value = |v: f32| text.number(f64::from((v + 0.01).floor()));
            let line = h_flex()
                .gap_2()
                .child(portrait(row.avatar, 16.))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(self.names.avatar(row.avatar)),
                )
                .children((news.lost >= 0.05).then(|| gain(news.lost, "−", theme::red())))
                .children((news.gained >= 0.05).then(|| gain(news.gained, "+", theme::green())))
                .child(format!(
                    "{} / {}",
                    value(now.value),
                    value(now.max.unwrap_or_default())
                ));
            let wasted = (news.wasted > 0).then(|| {
                small_text(text.wasted(news.wasted))
                    .pl(px(24.))
                    .text_size(px(11.))
            });
            Some(v_flex().child(line).children(wasted))
        });
        Some(
            v_flex()
                .pt(px(6.))
                .mt(px(2.))
                .gap(px(5.))
                .border_t_1()
                .border_color(theme::border())
                .child(small_text(title))
                .children(lines),
        )
    }
}

/// The title of a section of the timeline: a click opens or closes it.
pub(super) fn fold(id: &'static str, label: &'static str, open: bool) -> Stateful<Div> {
    h_flex()
        .id(id)
        .px_1()
        .gap_1()
        .rounded(px(5.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::hover()))
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(px(12.))
            .text_color(theme::muted()),
        )
        .child(small(label).font_weight(FontWeight::MEDIUM))
}

/// Filled up to each level, brighter while the burst is ready.
fn area(steps: Vec<Step>, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let width = bounds.size.width.as_f32();
            let x = |place: f32| bounds.left() + px((place * width).round());
            let y = |level: f32| bounds.bottom() - (bounds.size.height - px(1.)) * level;
            let mut paint = |left, top, right, bottom, color| {
                let bar = Bounds::from_corners(point(left, top), point(right, bottom));
                window.paint_quad(fill(bar, color));
            };
            let base = bounds.bottom();
            paint(x(0.), base - px(1.), x(1.), base, theme::border());
            let mut before: Option<f32> = None;
            for step in steps_seen(&steps, width) {
                let (left, right, top) = (x(step.from), x(step.to), y(step.level));
                let opacity = if step.ready { 0.42 } else { 0.18 };
                paint(left, top, right, base, color.opacity(opacity));
                paint(left, top - px(1.), right, top, color);
                if let Some(before) = before.map(y) {
                    let line = left + px(1.);
                    paint(left, before.min(top) - px(1.), line, before.max(top), color);
                }
                before = Some(step.level);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Several changes on the same pixel make one: Furina's drain has thousands.
fn steps_seen(steps: &[Step], width: f32) -> Vec<Step> {
    let pixel = |place: f32| (place * width).round();
    let mut seen: Vec<Step> = Vec::new();
    for step in steps {
        if pixel(step.from) >= pixel(step.to) {
            continue;
        }
        let from = seen.last().map_or(step.from, |last| last.to);
        seen.push(Step { from, ..*step });
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::{Axis, Cause, Gauge, News, Row, Step, Vital, pickups, steps_seen, theme};
    use aaru_core::combat::Element;

    fn vital(at: i64, value: f32, change: f32, cause: Cause) -> Vital {
        Vital {
            at,
            entity: 1,
            gauge: Gauge::Special,
            value,
            max: Some(100.0),
            change: Some(change),
            cause: Some(cause),
        }
    }

    fn row(changes: &[Vital]) -> Row<'_> {
        Row {
            avatar: 1,
            color: theme::accent(),
            changes: changes.iter().collect(),
            ready: Some(50.0),
            special: None,
        }
    }

    #[test]
    fn a_burst_can_be_ready_before_the_gauge_is_full() {
        let changes = [
            vital(500, 0.0, 0.0, Cause::Talent),
            vital(2500, 55.0, 55.0, Cause::Talent),
            vital(4500, 0.0, -55.0, Cause::Burst),
        ];
        let row = row(&changes);
        let axis = Axis {
            start: 0,
            step: 1000,
            points: 9,
        };
        let steps = row.steps(axis);
        let ready: Vec<bool> = steps.iter().map(|s| s.ready).collect();
        assert_eq!(ready, [false, true, false]);
        assert_eq!((steps[1].from, steps[1].to), (0.25, 0.5));
        assert_eq!(row.bursts().collect::<Vec<_>>(), [4500]);
        // What the burst takes is not a loss.
        assert_eq!(row.news(4000, 5000), News::default());
        assert_eq!(row.at(4500).map(|v| v.value), Some(55.0));
        assert_eq!(row.at(0).map(|v| v.value), Some(0.0));
    }

    #[test]
    fn counts_particles_once_and_those_wasted() {
        let cryo = Cause::Particle(Some(Element::Cryo));
        let gained = [vital(100, 5.0, 5.0, cryo), vital(200, 10.0, 5.0, cryo)];
        let full = [vital(100, 100.0, 0.0, cryo), vital(200, 100.0, 0.0, cryo)];
        let rows = [row(&gained), row(&full)];
        assert_eq!(pickups(&rows, 0, 1000), [(cryo, 2)]);
        assert_eq!(rows[0].news(0, 1000).gained, 10.0);
        assert_eq!(rows[1].news(0, 1000).wasted, 2);
    }

    #[test]
    fn draws_one_step_per_pixel() {
        let step = |from, to, level| Step {
            from,
            to,
            level,
            ready: false,
        };
        let steps = [
            step(0.0, 0.5, 1.0),
            step(0.5, 0.501, 0.9),
            step(0.501, 1.0, 0.8),
        ];
        let seen = steps_seen(&steps, 100.0);
        assert_eq!(seen, [step(0.0, 0.5, 1.0), step(0.5, 1.0, 0.8)]);
    }
}
