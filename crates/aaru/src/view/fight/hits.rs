//! The hits, one by one.

use aaru_core::combat::Hit;

use super::{Outcome, choice, in_sight};
use crate::view::*;

const SHOWN_HITS: usize = 200;

impl Stats {
    fn sort_button(
        &self,
        label: &'static str,
        biggest_first: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.fight_view.biggest_first == biggest_first;
        choice(label, label, active).on_click(cx.listener(move |this, _, _, cx| {
            this.fight_view.biggest_first = biggest_first;
            cx.notify();
        }))
    }

    /// Only the lines in sight are built: drawing them all took most of the time of a
    /// frame.
    pub(super) fn hits(&self, fight: &Fight, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let hits: Rc<[(Hit, Outcome)]> = self.listed_hits(fight).into();
        let open = hits
            .iter()
            .position(|(hit, outcome)| self.is_open(hit, *outcome));
        // What is behind a hit goes below its line, and pushes the others down.
        let count = hits.len();
        let above = open.map_or(count, |place| place + 1);
        let details = open.map(|place| self.hit_details(fight, &hits[place].0));
        v_flex()
            .pb_4()
            .child(
                h_flex()
                    .pr_5()
                    .gap_1()
                    .items_end()
                    .child(div().flex_1().child(section(text.fight.hits)))
                    .child(self.sort_button(text.fight.recent, false, cx))
                    .child(self.sort_button(text.fight.biggest, true, cx)),
            )
            .child(self.hit_lines(hits.clone(), 0..above, cx))
            .children(details)
            .child(self.hit_lines(hits, above..count, cx))
    }

    fn listed_hits(&self, fight: &Fight) -> Vec<(Hit, Outcome)> {
        // Newest to oldest, then a stable sort.
        let dealt = fight.hits.iter().rev().map(|h| (h, Outcome::Dealt));
        let absorbed = fight.absorbed.iter().rev().map(|h| (h, Outcome::Absorbed));
        let own = fight
            .self_inflicted
            .iter()
            .rev()
            .map(|h| (h, Outcome::Dealt));
        let taken = fight.taken.iter().rev().map(|h| (h, Outcome::Taken));
        let hits = dealt.chain(absorbed).chain(own).chain(taken);
        let mut hits: Vec<(&Hit, Outcome)> = hits.collect();
        if self.fight_view.biggest_first {
            hits.sort_by(|(a, _), (b, _)| b.damage.total_cmp(&a.damage));
        } else {
            hits.sort_by_key(|(hit, _)| std::cmp::Reverse(hit.at));
        }
        let shown = hits.into_iter().take(SHOWN_HITS);
        shown.map(|(hit, of)| (hit.clone(), of)).collect()
    }

    /// Whether what is behind a hit is shown.
    pub(in crate::view) fn is_open(&self, hit: &Hit, outcome: Outcome) -> bool {
        has_buffs(hit, outcome) && self.fight_view.open_hit == Some(buffs::key(hit))
    }

    /// Takes the room of all these lines, and draws those in sight.
    fn hit_lines(
        &self,
        hits: Rc<[(Hit, Outcome)]>,
        lines: Range<usize>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let first = lines.start;
        let count = lines.len();
        let draw = cx.processor(move |this, seen: Range<usize>, _, cx| {
            let engine = this.engine.clone();
            let model = engine.model();
            let Some(fight) = this.displayed(&model) else {
                return Vec::new();
            };
            // The times of the hits are those without the pauses.
            let fight = &*fight.played();
            let seen = seen.map(|line| {
                let place = first + line;
                let (hit, outcome) = &hits[place];
                let row = this.hit_line(fight, hit, *outcome, place, cx);
                (line, row.into_any_element())
            });
            seen.collect()
        });
        canvas(
            move |bounds, window, cx| {
                let seen = window.content_mask().bounds;
                let seen = in_sight(
                    (seen.top() - bounds.top()).as_f32(),
                    (seen.bottom() - bounds.top()).as_f32(),
                    count,
                );
                let mut rows = draw(seen, window, cx);
                let room = size(bounds.size.width, px(ROW)).map(AvailableSpace::Definite);
                for (line, row) in &mut rows {
                    let origin = bounds.origin + point(px(0.), px(*line as f32 * ROW));
                    row.prepaint_as_root(origin, room, window, cx);
                }
                rows
            },
            |_, rows, window, cx| {
                for (_, mut row) in rows {
                    row.paint(window, cx);
                }
            },
        )
        .w_full()
        .h(px(count as f32 * ROW))
        .flex_shrink_0()
    }

    pub(in crate::view) fn displayed<'a>(&'a self, model: &'a Model) -> Option<&'a Fight> {
        match self.page {
            Page::Live => model.combat.fights.back(),
            Page::Past(at) => self.whole_fight(at, model),
            _ => None,
        }
    }

    pub(super) fn whole_fight<'a>(&'a self, at: i64, model: &'a Model) -> Option<&'a Fight> {
        let opened = match &self.fight_view.opened {
            Some((of, Details::Found(fight))) if *of == at => Some(&**fight),
            _ => None,
        };
        model.fight(at).or(opened)
    }

    pub(in crate::view) fn hit_line(
        &self,
        fight: &Fight,
        hit: &Hit,
        outcome: Outcome,
        place: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let counted = self.settings.count_shields;
        let taken = outcome == Outcome::Taken;
        let absorbed = outcome == Outcome::Absorbed;
        let target = if taken {
            text.team.into()
        } else {
            self.fighter(fight.enemies.get(&hit.target))
        };
        let buffed = has_buffs(hit, outcome);
        let key = buffs::key(hit);
        let open = self.is_open(hit, outcome);
        as_row(press_if(buffed, ("hit", place), self.source(hit.source)))
            .w_full()
            .hover(|style| style.bg(theme::hover()))
            .when(open, |this| this.bg(theme::selected()))
            .when(buffed, |this| {
                this.on_click(cx.listener(move |this, _, _, cx| {
                    this.fight_view.open_hit =
                        (this.fight_view.open_hit != Some(key)).then_some(key);
                    cx.notify();
                }))
            })
            .child(
                div()
                    .w(px(64.))
                    .text_color(theme::muted())
                    .child(clock(hit.at, "%H:%M:%S")),
            )
            .child(self.who_hit_whom(fight, hit, target))
            .child(self.cause(fight, hit))
            .child(
                h_flex()
                    .w(px(90.))
                    .gap_2()
                    .text_color(theme::muted())
                    .child(element_icon(hit.element, 16.))
                    .child(text.element(hit.element)),
            )
            .child(
                div()
                    .w(px(64.))
                    .text_color(theme::yellow())
                    .when(hit.crit, |this| this.child(text.fight.crit)),
            )
            .when(!fight.absorbed.is_empty(), |this| {
                this.child(
                    div()
                        .w(px(64.))
                        .text_color(theme::muted())
                        .when(absorbed, |this| this.child(text.fight.on_shield)),
                )
            })
            .child(if buffed {
                self.helpers(fight, hit).into_any_element()
            } else {
                div().w(px(58.)).into_any_element()
            })
            .child(
                cell(72.)
                    .font_weight(FontWeight::MEDIUM)
                    .when(absorbed && !counted, |this| this.text_color(theme::muted()))
                    .when(taken, |this| this.text_color(theme::red()))
                    .child(format!(
                        "{}{}",
                        if taken { "−" } else { "" },
                        text.number(f64::from(hit.damage))
                    )),
            )
    }

    /// Who hit whom, and the reactions that it triggered.
    fn who_hit_whom(&self, fight: &Fight, hit: &Hit, target: String) -> impl IntoElement + use<> {
        let triggered = fight.triggered_by(hit).into_iter().map(|reaction| {
            div()
                .flex_shrink_0()
                .text_size(px(12.))
                .text_color(theme::reaction(reaction))
                .child(self.text().reaction(reaction))
        });
        h_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .when_some(
                match hit.source {
                    Source::Avatar { avatar, .. } => Some(avatar),
                    _ => None,
                },
                |this, avatar| this.child(portrait(avatar, 20.)),
            )
            .child(div().truncate().child(self.source(hit.source)))
            .child(
                Icon::new(IconName::ArrowRight)
                    .size(px(12.))
                    .text_color(theme::muted()),
            )
            .child(
                div()
                    .truncate()
                    .text_color(theme::secondary())
                    .child(target),
            )
            .children(triggered)
    }

    /// The reaction or the kind of attack behind the damage.
    fn cause(&self, fight: &Fight, hit: &Hit) -> impl IntoElement + use<> {
        let text = self.text();
        let column = h_flex()
            .w(px(190.))
            .flex_shrink_0()
            .gap_2()
            .text_color(theme::muted());
        match (hit.source, fight.reaction_behind(hit)) {
            (_, Some(reaction)) => column
                .text_color(theme::reaction(reaction))
                .child(div().truncate().child(text.reaction(reaction))),
            (Source::Avatar { .. }, None) => {
                let direct = hit.direct.map(|reaction| {
                    div()
                        .truncate()
                        .text_color(theme::reaction(reaction))
                        .child(text.reaction(reaction))
                });
                column.child(text.origin(hit.origin)).children(direct)
            }
            _ => column,
        }
    }
}

/// Only those of the player's team are known.
fn has_buffs(hit: &Hit, outcome: Outcome) -> bool {
    outcome != Outcome::Taken && matches!(hit.source, Source::Avatar { team: true, .. })
}
