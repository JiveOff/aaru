//! Effects that change stats during a fight: when, by whom, and those behind a hit.

use aaru_core::combat::buffs::{Buff, Figures, Line, Only, sum};
use aaru_core::combat::{EntityId, Hit};

use super::*;

/// Beyond this, the enemies hit first are left out.
const SHOWN_ENEMIES: usize = 8;

/// Part of the width that is enough for a name in a bar.
const NAMED: f32 = 0.3;

/// Width of the details under the mouse.
const HINT: f32 = 280.;

/// Time on the chart, from its first point to its last.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Axis {
    /// When the fight starts, how long it lasts, and what is shown of the opening before
    /// it, in whole seconds.
    pub origin: i64,
    pub total: i64,
    pub lead: i64,
    /// Start of the first slice shown: the fight's, unless zoomed.
    pub start: i64,
    /// Milliseconds between two points.
    pub step: i64,
    pub points: usize,
}

impl Axis {
    /// From 0 to 1. A point stands for the damage of a whole step: its middle.
    pub(super) fn place(self, at: i64) -> f32 {
        let length = self.step * (self.points as i64 - 1).max(1);
        ((at - self.start - self.step / 2) as f32 / length as f32).clamp(0.0, 1.0)
    }

    /// Whether a span has a part on the chart. `place` brings back to the edges what is
    /// outside: right for the ends of the fight, not for what a zoom leaves out.
    pub(super) fn shows(self, from: i64, to: i64) -> bool {
        let half = self.step / 2;
        let end = self.start + self.step * self.points as i64;
        let before = self.start > self.origin - self.lead && to <= self.start + half;
        let after = end < self.origin + self.total && from >= end - half;
        !before && !after
    }

    /// The same span cut into shorter slices, for what has an exact time: `place` leaves
    /// out half a slice at both ends.
    pub(super) fn exact(self) -> Self {
        Self {
            step: self.step / 50,
            points: self.points * 50,
            ..self
        }
    }
}

/// Where the name of a line is written, once: in one of its bars, or in a blank beside them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Room {
    Bar(usize),
    /// From 0 to 1, as the spans. `before`: against the bar that follows.
    Blank {
        from: f32,
        to: f32,
        before: bool,
    },
}

impl Room {
    /// In a bar if there is enough room there, otherwise where there is the most.
    fn widest(spans: &[(f32, f32)]) -> Self {
        let width = |(from, to): (f32, f32)| to - from;
        let bars = spans.iter().copied().enumerate();
        let bar = bars.max_by(|(_, a), (_, b)| width(*a).total_cmp(&width(*b)));
        let starts = spans.iter().map(|(from, _)| *from).chain([1.0]);
        let ends = [0.0].into_iter().chain(spans.iter().map(|(_, to)| *to));
        let blanks = ends.zip(starts).enumerate();
        let blank = blanks.max_by(|(_, a), (_, b)| width(*a).total_cmp(&width(*b)));
        let (place, (from, to)) = blank.unwrap_or((0, (0.0, 1.0)));
        match bar {
            Some((i, span)) if width(span) >= NAMED.min(to - from) => Self::Bar(i),
            _ => Self::Blank {
                from,
                to,
                before: place == 0 && !spans.is_empty(),
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Holder {
    Avatar(EntityId),
    Enemies,
}

/// One hit of a list: no two share all of these.
pub(super) type HitKey = (i64, EntityId, EntityId, u32);

pub(super) fn key(hit: &Hit) -> HitKey {
    (hit.at, hit.attacker, hit.target, hit.damage.to_bits())
}

pub(super) fn affinity(fight: &Fight, model: &Model, avatar: u64) -> Option<Affinity> {
    let gear = fight.gear.as_ref().unwrap_or(&model.roster);
    gear.element(avatar)
}

impl Stats {
    /// Below the chart, on the same axis: one tab per character, then the enemies.
    pub(super) fn buffs(
        &self,
        fight: &Fight,
        model: &Model,
        axis: Axis,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let (_, end) = fight.dealt()?;
        let place = |avatar: &u64| fight.team.iter().position(|a| a == avatar);
        let mut team: Vec<_> = fight.own.iter().map(|(id, a)| (*id, *a)).collect();
        team.sort_by_key(|(_, avatar)| place(avatar).unwrap_or(usize::MAX));
        let mut tabs: Vec<_> = team
            .into_iter()
            .map(|(id, avatar)| (Holder::Avatar(id), avatar, fight.buff_lines(id, end)))
            .filter(|(.., lines)| !lines.is_empty())
            .collect();
        let enemies: Vec<_> = fight
            .targets()
            .into_iter()
            .take(SHOWN_ENEMIES)
            .map(|id| (id, fight.buff_lines(id, end)))
            .filter(|(_, lines)| !lines.is_empty())
            .collect();
        if !enemies.is_empty() {
            tabs.push((Holder::Enemies, 0, Vec::new()));
        }
        // At first, whoever deals the most.
        let best = fight.shares().into_iter().find_map(|s| s.source.entity());
        let has = |holder: Holder| tabs.iter().any(|(tab, ..)| *tab == holder);
        let chosen = [self.fight_view.buffs_of, best.map(Holder::Avatar)];
        let chosen = chosen.into_iter().flatten().find(|holder| has(*holder));
        let chosen = chosen.or_else(|| Some(tabs.first()?.0))?;

        let buttons = tabs.iter().enumerate().map(|(i, (holder, avatar, _))| {
            let holder = *holder;
            self.buff_tab(i, holder, *avatar, holder == chosen)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.fight_view.buffs_of = Some(holder);
                    cx.notify();
                }))
        });
        let compact = self.settings.compact_buffs;
        let fold = gauges::fold("compact-buffs", text.fight.buffs, !compact);
        let fold = fold.on_click(cx.listener(move |this, _, _, cx| {
            this.settings.compact_buffs = !compact;
            this.save();
            cx.notify();
        }));
        let header = h_flex()
            .px_2()
            .py_2()
            .gap_1()
            .flex_wrap()
            .border_t_1()
            .border_color(theme::border())
            .child(fold)
            .child(div().flex_1())
            .children(buttons);

        let color = |source: Source| match source {
            Source::Avatar { avatar, .. } => {
                affinity(fight, model, avatar).map_or(theme::muted(), theme::element)
            }
            _ => theme::muted(),
        };
        let draw = |line: &Line| {
            let debuff = chosen != Holder::Enemies && line.lowers();
            let color = match debuff {
                true => theme::red(),
                false => color(line.buff.source),
            };
            self.buff_line(line, axis, color)
        };
        let seen = |line: &&Line| line.spans.iter().any(|(at, stop)| axis.shows(*at, *stop));
        let rows: Vec<AnyElement> = if chosen == Holder::Enemies {
            let touched = |(_, lines): &&(_, Vec<Line>)| lines.iter().any(|line| seen(&line));
            let rows = enemies.iter().filter(touched).flat_map(|(id, lines)| {
                let name = self.fighter(fight.enemies.get(id));
                let title = small_text(name).px_3().pt_1().pb(px(2.));
                std::iter::once(title.into_any_element()).chain(lines.iter().filter(seen).map(draw))
            });
            rows.collect()
        } else {
            let tab = tabs.iter().find(|(holder, ..)| *holder == chosen);
            let lines = tab.into_iter().flat_map(|(.., lines)| lines);
            lines.filter(seen).map(draw).collect()
        };
        let rows = v_flex()
            .pb_2()
            .pl(px(timeline::GUTTER))
            .pr(px(timeline::MARGIN))
            .gap(px(if compact { 0. } else { 4. }))
            .children(rows);
        Some(v_flex().child(header).child(rows))
    }

    fn buff_tab(&self, i: usize, holder: Holder, avatar: u64, active: bool) -> Press {
        let text = self.text();
        let (face, name) = match holder {
            Holder::Avatar(_) => (
                portrait(avatar, 18.).into_any_element(),
                self.names.avatar(avatar),
            ),
            Holder::Enemies => (
                Icon::new(IconName::Crosshair)
                    .size(px(14.))
                    .into_any_element(),
                text.enemies.into(),
            ),
        };
        press(("buffs-of", i), name.clone())
            .px_2()
            .py(px(2.))
            .gap(px(6.))
            .rounded(px(5.))
            .text_size(px(12.))
            .text_color(if active {
                theme::text()
            } else {
                theme::muted()
            })
            .when(active, |this| this.bg(theme::selected()))
            .hover(|style| style.bg(theme::hover()))
            .child(face)
            .child(name)
    }

    /// A bar per span; when compact, a thin line whose name shows under the mouse.
    fn buff_line(&self, line: &Line, axis: Axis, color: Hsla) -> AnyElement {
        let spans: Vec<(f32, f32)> = line
            .spans
            .iter()
            .filter(|(at, stop)| axis.shows(*at, *stop))
            .map(|(at, stop)| (axis.place(*at), axis.place(*stop)))
            .collect();
        if self.settings.compact_buffs {
            return self.thin_line(line, spans, color);
        }
        let room = Room::widest(&spans);
        // The effects give way first, then the end of the name.
        let label = || {
            let origin = self.buff_origin(line).map(|origin| {
                div()
                    .flex_shrink_0()
                    .pl_2()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(origin)
            });
            let amounts = div()
                .min_w_0()
                .pl_2()
                .truncate()
                .text_color(theme::secondary())
                .child(self.amounts(line));
            h_flex()
                .overflow_hidden()
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .max_w_full()
                        .gap_2()
                        .child(self.buff_icon(line))
                        .child(div().min_w_0().truncate().child(self.buff_title(line))),
                )
                .child(
                    h_flex()
                        .min_w_0()
                        .overflow_hidden()
                        .children(origin)
                        .child(amounts),
                )
        };
        // Marks for hits are too narrow to hold it.
        if line.on_cryo {
            return self
                .buff_track(line)
                .h(px(24.))
                .text_size(px(12.))
                .child(label().h(px(18.)).px(px(6.)))
                .children(marks(spans, px(18.), px(6.), color))
                .into_any_element();
        }
        let bars = spans.iter().enumerate().map(|(i, span)| {
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(relative(span.0))
                .w(relative(span.1 - span.0))
                .min_w(px(3.))
                .rounded(px(5.))
                .overflow_hidden()
                .border_l_3()
                .border_color(color)
                .bg(color.opacity(0.22))
                .when(room == Room::Bar(i), |this| {
                    this.child(label().h_full().px(px(6.)))
                })
        });
        let beside = match room {
            Room::Bar(_) => None,
            Room::Blank { from, to, before } => Some(
                label()
                    .absolute()
                    .top_0()
                    .h_full()
                    .px(px(6.))
                    .left(relative(from))
                    .right(relative(1.0 - to))
                    .when(before, |this| this.justify_end()),
            ),
        };
        self.buff_track(line)
            .h(px(24.))
            .text_size(px(12.))
            .children(bars)
            .children(beside)
            .into_any_element()
    }

    fn buff_track(&self, line: &Line) -> Stateful<Div> {
        let hint = self.buff_hint(line);
        let id = (
            line.buff.at,
            line.buff.effect,
            line.buff.step,
            line.buff.target,
            line.on_field,
        );
        div()
            .id(SharedString::from(format!("buff-{id:?}")))
            .relative()
            .flex_shrink_0()
            .w_full()
            .tooltip(move |window, cx| {
                let hint = hint.clone();
                Tooltip::element(move |_, _| hint.draw()).build(window, cx)
            })
    }

    fn buff_hint(&self, line: &Line) -> Hint {
        let name = self.buff_title(line);
        let giver = match line.buff.source {
            Source::Unattributed => None,
            source => Some(self.source(source)).filter(|giver| *giver != name),
        };
        let origin = self.buff_origin(line);
        let origin = origin.filter(|origin| Some(origin) != giver.as_ref());
        Hint {
            buff: line.buff.clone(),
            name: name.into(),
            from: [giver, origin]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
                .into(),
            effects: self.amounts(line).into(),
        }
    }

    fn thin_line(&self, line: &Line, spans: Vec<(f32, f32)>, color: Hsla) -> AnyElement {
        self.buff_track(line)
            .h(px(7.))
            .hover(|style| style.bg(theme::hover()))
            .children(marks(spans, px(2.), px(3.), color))
            .into_any_element()
    }

    /// The game rarely names what enemies do: their own name, then.
    fn buff_title(&self, line: &Line) -> String {
        match (line.buff.name(self.settings.language), line.buff.source) {
            (Some(name), _) => name.into(),
            (None, Source::Monster(id)) => self.names.monster(id),
            (None, _) => self.text().fight.unknown_buff.into(),
        }
    }

    fn buff_icon(&self, line: &Line) -> AnyElement {
        match line.buff.source {
            Source::Avatar { avatar, .. } => portrait(avatar, 20.).into_any_element(),
            source => Icon::new(match source {
                Source::Monster(_) => IconName::Crosshair,
                _ => IconName::Sparkles,
            })
            .size(px(14.))
            .mx(px(3.))
            .text_color(theme::muted())
            .into_any_element(),
        }
    }

    /// With what: "Passive", "Weapon"... or the enemy.
    fn buff_origin(&self, line: &Line) -> Option<String> {
        match line.buff.source {
            Source::Monster(id) => {
                Some(self.names.monster(id)).filter(|enemy| *enemy != self.buff_title(line))
            }
            _ => line.buff.origin().and_then(|o| self.text().buff_origin(o)),
        }
    }

    fn amounts(&self, line: &Line) -> String {
        let text = self.text();
        let mut amounts = text.buff_stats(&line.stats);
        if line.varies {
            amounts = format!("{amounts} {}", text.fight.at_most);
        }
        if let Some(level) = line.level {
            amounts = format!("{amounts} · {}", text.buff_level(level));
        }
        if line.on_cryo {
            amounts = format!("{amounts} · {}", text.fight.on_cryo);
        }
        // For a reaction, the stat already tells.
        let only = match line.only {
            Some(Only::Against) => {
                let talent = line.buff.against(self.settings.language);
                talent.map(|talent| text.buff_against(talent))
            }
            Some(Only::SomeAttacks) => Some(text.fight.some_attacks.into()),
            Some(Only::Enemy) => Some(text.fight.some_enemies.into()),
            Some(Only::Boosted) | None => None,
        };
        if let Some(only) = only {
            amounts = format!("{amounts} · {only}");
        }
        if let Some(hits) = line.hits {
            amounts = format!("{amounts} · {}", text.buff_hits(hits));
        }
        if line.on_field == Some(false) {
            amounts = format!("{amounts} · {}", text.fight.off_field);
        }
        amounts
    }

    /// The name in full, then the effects below it.
    fn buff_details(&self, line: &Line) -> Div {
        // In one text, so that the origin follows the last word of a name on two lines.
        let mut name = self.buff_title(line).to_string();
        let end = name.len();
        if let Some(origin) = self.buff_origin(line) {
            name = format!("{name}  {origin}");
        }
        let origin = (end..name.len(), HighlightStyle::color(theme::muted()));
        h_flex()
            .items_start()
            .gap_2()
            .child(self.buff_icon(line))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(StyledText::new(name).with_highlights([origin]))
                    .child(
                        effects(&self.amounts(line))
                            .text_size(px(12.))
                            .text_color(theme::secondary()),
                    ),
            )
    }

    pub(super) fn helpers(&self, fight: &Fight, hit: &Hit) -> impl IntoElement + use<> {
        let lines = fight.hit_buffs(hit);
        let mut others: Vec<u64> = Vec::new();
        for line in lines.iter().flatten() {
            if let Source::Avatar { entity, avatar, .. } = line.buff.source
                && entity != hit.owner
                && !others.contains(&avatar)
            {
                others.push(avatar);
            }
        }
        h_flex()
            .w(px(58.))
            .flex_shrink_0()
            .gap(px(2.))
            .children(others.into_iter().map(|avatar| portrait(avatar, 18.)))
    }

    /// The stats of the attacker when a hit landed, then what was active: on them, and on
    /// the enemy.
    pub(super) fn hit_details(&self, fight: &Fight, hit: &Hit) -> impl IntoElement + use<> {
        let text = self.text();
        let target = self.fighter(fight.enemies.get(&hit.target));
        let names = [self.source(hit.source), target];
        let columns = fight.hit_buffs(hit).into_iter().zip(names);
        let columns = columns.map(|(lines, name)| {
            let total = sum(lines.iter().flat_map(|line| &line.stats));
            let empty = lines.is_empty();
            v_flex()
                // A side with nothing leaves its room to the other.
                .map(|this| {
                    if empty {
                        this.flex_shrink_0()
                    } else {
                        this.flex_1().min_w_0()
                    }
                })
                .gap_2()
                .child(
                    v_flex()
                        .gap_1()
                        .child(small_text(text.buffs_on(&name)))
                        .child(if empty {
                            div().child(text.fight.no_buff)
                        } else {
                            effects(&text.buff_total(&total)).font_weight(FontWeight::SEMIBOLD)
                        }),
                )
                .children(lines.iter().map(|line| self.buff_details(line)))
        });
        let columns = h_flex().items_start().gap_8().children(columns);
        let figures = fight.figures(hit);
        v_flex()
            .flex_shrink_0()
            .gap_4()
            .pl(px(96.))
            .pr_5()
            .py_3()
            .bg(theme::raised())
            .children(figures.map(|figures| self.hit_figures(&figures)))
            .child(columns)
    }

    fn hit_figures(&self, figures: &Figures) -> Div {
        let text = self.text();
        let cells = figures.stats.iter().enumerate().map(|(i, figure)| {
            let (value, added) = text.figure(figure);
            let color = match figure.added < 0. {
                true => theme::red(),
                false => theme::green(),
            };
            let small = || div().text_size(px(12.));
            v_flex()
                .id(("figure", i))
                .child(small_text(text.buff_label(figure.stat)))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(value))
                .child(
                    h_flex()
                        .h(px(16.))
                        .gap_1()
                        .children(added.map(|added| small().text_color(color).child(added)))
                        .when(figure.partial, |this| {
                            this.child(small().text_color(theme::muted()).child("+ ?"))
                        }),
                )
                .when(figure.partial, |this| {
                    let hint = text.fight.partial_stat;
                    this.tooltip(move |window, cx| Tooltip::new(hint).build(window, cx))
                })
        });
        v_flex()
            .gap_1()
            .child(small_text(text.fight.stats_on_impact.into()))
            .child(h_flex().flex_wrap().gap_x_6().gap_y_2().children(cells))
            .when(figures.untold, |this| {
                this.child(small_text(text.fight.untold_stats.into()))
            })
    }
}

/// A line in full, under the mouse: what it comes from, who gives it, one effect per line.
#[derive(Clone)]
struct Hint {
    buff: Buff,
    name: SharedString,
    from: SharedString,
    effects: SharedString,
}

impl Hint {
    fn draw(&self) -> Div {
        // Only asked for once shown.
        let image = of_buff(&self.buff).map(|(folder, name)| {
            h_flex()
                .size(px(44.))
                .flex_shrink_0()
                .justify_center()
                .rounded(px(7.))
                .bg(theme::selected())
                .child(picture(folder, name).size(px(36.)))
        });
        let face = match self.buff.source {
            Source::Avatar { avatar, .. } => Some(portrait(avatar, 18.)),
            _ => None,
        };
        let from = h_flex()
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(theme::muted())
            .children(face)
            .child(self.from.clone());
        let effects = self.effects.split(" · ").filter(|part| !part.is_empty());
        let effects: Vec<_> = effects.map(|part| div().child(part.to_owned())).collect();
        v_flex()
            .w(px(HINT))
            .py(px(6.))
            .gap(px(8.))
            .child(
                h_flex().gap(px(10.)).children(image).child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.name.clone()),
                        )
                        .when(!self.from.is_empty(), |this| this.child(from)),
                ),
            )
            .when(!effects.is_empty(), |this| {
                this.child(
                    v_flex()
                        .gap(px(2.))
                        .text_size(px(12.))
                        .text_color(theme::secondary())
                        .children(effects),
                )
            })
    }
}

/// "ATK +45% · CRIT DMG +20%" with a space in the place of the dot, and never a line that
/// ends inside an effect.
pub(super) fn effects(amounts: &str) -> Div {
    let parts = amounts
        .split(" · ")
        .map(|part| div().child(part.to_string()));
    h_flex().flex_wrap().gap_x_4().children(parts)
}

fn marks(
    spans: Vec<(f32, f32)>,
    top: Pixels,
    height: Pixels,
    color: Hsla,
) -> impl Iterator<Item = Div> {
    spans.into_iter().map(move |(at, stop)| {
        div()
            .absolute()
            .top(top)
            .h(height)
            .left(relative(at))
            .w(relative(stop - at))
            .min_w(px(2.))
            .rounded_full()
            .bg(color)
    })
}

#[cfg(test)]
mod tests {
    use super::Room;

    #[test]
    fn a_name_goes_where_it_has_room() {
        let blank = |from, to, before| Room::Blank { from, to, before };
        // Wide enough, even with more room beside.
        assert_eq!(Room::widest(&[(0.0, 0.35)]), Room::Bar(0));
        assert_eq!(Room::widest(&[(0.5, 0.75)]), blank(0.0, 0.5, true));
        // From the start: nothing on the left.
        assert_eq!(Room::widest(&[(0.0, 0.25)]), blank(0.25, 1.0, false));
        let apart = [(0.0, 0.25), (0.75, 1.0)];
        assert_eq!(Room::widest(&apart), blank(0.25, 0.75, false));
        let crowded = [(0.0, 0.25), (0.3, 0.45), (0.5, 0.7), (0.8, 1.0)];
        assert_eq!(Room::widest(&crowded), Room::Bar(0));
    }
}
