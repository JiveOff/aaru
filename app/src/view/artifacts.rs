//! Artifacts page: sets on the left, inventory on the right.

use std::cmp::Reverse;
use std::collections::HashMap;

use aaru_core::gear::{self, Stat};
use aaru_core::good;
use aaru_core::roster::{Artifact, Owned};

use super::*;

const CARD: (f32, f32) = (178., 222.);
const GAP: f32 = 10.;
const GOOD_CRIT: f32 = 30.;
const GREAT_CRIT: f32 = 40.;
/// The two left columns and the margins.
const AROUND: f32 = 232. + LIST_WIDTH + 48.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Sort {
    CritValue,
    Sub(Stat),
}

impl Stats {
    pub(super) fn artifacts(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let all: Vec<(Owned, gear::Artifact)> = model
            .roster
            .all_artifacts()
            .filter_map(|owned| Some((owned, gear::artifact(owned.artifact.id)?)))
            .collect();
        if all.is_empty() {
            return self.nothing_yet(IconName::Gem, text.artifacts_empty);
        }
        let list: Vec<Owned> = all
            .iter()
            .filter(|(owned, kind)| {
                self.set.is_none_or(|set| kind.set == set)
                    && self.slot.is_none_or(|slot| kind.slot == slot)
                    && !(self.unequipped && owned.owner.is_some())
            })
            .map(|(owned, _)| *owned)
            .collect();
        h_flex()
            .size_full()
            .items_start()
            .child(self.sets(&all, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.artifacts_header(cx))
                    .child(self.artifacts_summary(&list))
                    .child(self.artifacts_sorts(cx))
                    .child(self.artifacts_grid(list, window, cx)),
            )
            .into_any_element()
    }

    fn sets(&self, all: &[(Owned, gear::Artifact)], cx: &mut Context<Self>) -> impl IntoElement {
        let search = self.query(cx);
        // Number of pieces, and the first slot found: some sets only have a circlet.
        let mut found: HashMap<u64, (usize, usize)> = HashMap::new();
        for (_, kind) in all {
            let (count, slot) = found.entry(kind.set).or_insert((0, kind.slot));
            *count += 1;
            *slot = kind.slot.min(*slot);
        }
        let mut sets: Vec<(u64, usize, usize, String)> = found
            .into_iter()
            .map(|(set, (count, slot))| (set, count, slot, self.names.set(set)))
            .filter(|(.., name)| name.to_lowercase().contains(&search))
            .collect();
        sets.sort_by(|a, b| b.1.cmp(&a.1).then(a.3.cmp(&b.3)));
        let text = self.text();
        let count = text.number(all.len() as f64);
        let mut rows = vec![
            all_row(text.all_artifacts, count, self.set.is_none()).on_click(cx.listener(
                |this, _, _, cx| {
                    this.set = None;
                    this.filtered(cx);
                },
            )),
        ];
        for (set, count, slot, name) in sets {
            let active = self.set == Some(set);
            rows.push(
                h_flex()
                    .id(("set", set))
                    .min_h(px(40.))
                    .flex_shrink_0()
                    .px_2()
                    .gap(px(10.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::hover()))
                    .when(active, |this| this.bg(theme::selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set = (!active).then_some(set);
                        this.filtered(cx);
                    }))
                    .child(
                        picture("artifacts", format!("{set}_{slot}"))
                            .size(px(30.))
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    )
                    .child(small_text(count.to_string())),
            );
        }
        self.side_list(rows, None)
    }

    fn artifacts_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let title = match self.set {
            Some(set) => self.names.set(set),
            None => text.all_artifacts.to_owned(),
        };
        let mut slots = Vec::new();
        for slot in 0..5 {
            let active = self.slot == Some(slot);
            // The Wanderer's Troupe pieces serve as icons.
            slots.push(
                h_flex()
                    .id(("slot", slot))
                    .size(px(28.))
                    .justify_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .when(active, |this| this.bg(theme::selected()))
                    .when(self.slot.is_some() && !active, |this| this.opacity(0.45))
                    .hover(|style| style.bg(theme::hover()).opacity(1.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.slot = (!active).then_some(slot);
                        this.filtered(cx);
                    }))
                    .child(picture("artifacts", format!("15031_{slot}")).size(px(22.))),
            );
        }
        let engine = self.engine.clone();
        let export = move |_: &mut App| {
            // This format requires the English names.
            good::export(&engine.model().roster, &ENGLISH_NAMES)
        };
        page_header(title)
            .children(slots)
            .child(div().flex_1())
            .child(self.copy_button("good", text.copy_good, export, cx))
    }

    fn artifacts_summary(&self, list: &[Owned]) -> impl IntoElement {
        let text = self.text();
        let values = list.iter().map(|o| gear::crit_value(&o.artifact.subs));
        let (best, good) = values.fold((0f32, 0), |(best, good), value| {
            (best.max(value), good + usize::from(value >= GOOD_CRIT))
        });
        let facts = [
            (text.artifacts, text.number(list.len() as f64)),
            (
                text.equipped,
                list.iter()
                    .filter(|o| o.owner.is_some())
                    .count()
                    .to_string(),
            ),
            (text.best_crit_value, text.decimal(best)),
            (text.over_30, good.to_string()),
        ];
        h_flex()
            .flex_shrink_0()
            .px_6()
            .pt(px(20.))
            .pb(px(12.))
            .gap(px(44.))
            .children(facts.map(|(label, value)| v_flex().child(small(label)).child(big(value))))
    }

    fn artifacts_sorts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let sorts = [
            (Sort::CritValue, text.crit_value.to_owned()),
            (Sort::Sub(Stat::Critical), text.crit_rate.to_owned()),
            (Sort::Sub(Stat::CriticalHurt), text.crit_damage.to_owned()),
            (
                Sort::Sub(Stat::ChargeEfficiency),
                text.recharge_short.into(),
            ),
            (Sort::Sub(Stat::ElementMastery), text.mastery_short.into()),
            (Sort::Sub(Stat::HpPercent), format!("{} %", text.hp)),
            (Sort::Sub(Stat::AttackPercent), format!("{} %", text.atk)),
        ];
        let mut chips = Vec::new();
        for (sort, label) in sorts {
            chips.push(chip(label, self.sort == sort).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.sort = sort;
                    this.filtered(cx);
                },
            )));
        }
        h_flex()
            .flex_shrink_0()
            .px(px(16.))
            .pb(px(12.))
            .gap(px(2.))
            .children(chips)
            .child(div().flex_1())
            .child(chip(text.unequipped, self.unequipped).on_click(cx.listener(
                |this, _, _, cx| {
                    this.unequipped = !this.unequipped;
                    this.filtered(cx);
                },
            )))
    }

    fn artifacts_grid(
        &self,
        mut list: Vec<Owned>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if list.is_empty() {
            return div()
                .px_6()
                .text_color(theme::muted())
                .child(self.text().nothing_here)
                .into_any_element();
        }
        let rank = |a: &Artifact| match self.sort {
            Sort::CritValue => gear::crit_value(&a.subs),
            Sort::Sub(stat) => {
                let subs = gear::sub_stats(&a.subs);
                let found = subs.iter().find(|s| s.stat == stat);
                found.map_or(0., |s| s.value)
            }
        };
        // Rounded: the order of tied artifacts stays stable.
        list.sort_by_cached_key(|o| {
            let rank = (rank(o.artifact) * 10_000.) as i64;
            (Reverse((rank, o.artifact.level)), o.guid)
        });
        let items: Vec<(u64, Option<u64>)> = list.iter().map(|o| (o.guid, o.owner)).collect();
        let width = f32::from(window.viewport_size().width) - AROUND;
        let columns = (((width + GAP) / (CARD.0 + GAP)) as usize).max(1);
        let count = items.len().div_ceil(columns);
        let rows = cx.processor(move |this, range: Range<usize>, _, _| {
            let engine = this.engine.clone();
            let model = engine.model();
            range
                .filter_map(|row| items.chunks(columns).nth(row))
                .map(|row| {
                    let cards = row.iter().filter_map(|(guid, owner)| {
                        let artifact = model.roster.artifact_by_guid(*guid)?;
                        Some(this.artifact_card(artifact, *owner))
                    });
                    let missing = columns - row.len();
                    h_flex()
                        .h(px(CARD.1 + GAP))
                        .w_full()
                        .px_6()
                        .items_start()
                        .gap(px(GAP))
                        .children(cards)
                        // The last row keeps the same card width.
                        .children((0..missing).map(|_| div().flex_1().into_any_element()))
                })
                .collect::<Vec<_>>()
        });
        self.long_list("artifacts", count, rows)
    }

    fn artifact_card(&self, artifact: &Artifact, owner: Option<u64>) -> AnyElement {
        let text = self.text();
        let Some(kind) = gear::artifact(artifact.id) else {
            return div().flex_1().into_any_element();
        };
        let main = gear::main_stat(artifact.main, kind.stars, artifact.level);
        let crit = gear::crit_value(&artifact.subs);
        let active = gear::sub_stats(&artifact.subs).into_iter();
        let active = active.map(|sub| (sub, None));
        let inactive = artifact.inactive();
        let inactive = inactive.map(|(sub, level)| (sub, Some(level)));
        let subs = active.chain(inactive).map(|(sub, unlock)| {
            let critical = matches!(sub.stat, Stat::Critical | Stat::CriticalHurt);
            h_flex()
                .h(px(20.))
                .gap(px(7.))
                .when(unlock.is_some(), |this| this.opacity(INACTIVE))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::muted())
                        .child(text.stat_name(sub.stat)),
                )
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if critical && unlock.is_none() {
                            theme::yellow()
                        } else {
                            theme::secondary()
                        })
                        .child(text.stat(sub.stat, sub.value)),
                )
                .child(h_flex().w(px(34.)).gap(px(3.)).map(|this| match unlock {
                    Some(level) => this.child(format!("+{level}")),
                    None => this.children((0..sub.rolls.min(6)).map(|_| {
                        div()
                            .size(px(3.))
                            .rounded_full()
                            .bg(theme::muted().opacity(0.8))
                    })),
                }))
        });
        v_flex()
            .flex_1()
            .min_w_0()
            .h(px(CARD.1))
            .p_3()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .child(
                h_flex()
                    .h(px(58.))
                    .items_start()
                    .justify_between()
                    .child(
                        picture("artifacts", format!("{}_{}", kind.set, kind.slot))
                            .size(px(58.))
                            .mt(px(-4.))
                            .ml(px(-4.)),
                    )
                    .child(
                        h_flex()
                            .gap(px(7.))
                            .child(small_text(format!("+{}", artifact.level.saturating_sub(1))))
                            .children(owner.map(|avatar| portrait(avatar, 24.))),
                    ),
            )
            .child(
                h_flex()
                    .mt(px(4.))
                    .items_baseline()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(19.))
                            .line_height(px(25.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .children(main.map(|(stat, value)| text.stat(stat, value))),
                    )
                    .when(crit > 0., |this| {
                        this.child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if crit >= GREAT_CRIT {
                                    theme::orange()
                                } else if crit >= GOOD_CRIT {
                                    theme::yellow()
                                } else {
                                    theme::muted()
                                })
                                .child(format!("{} CV", text.decimal(crit))),
                        )
                    }),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .children(main.map(|(stat, _)| text.stat_name(stat))),
            )
            .child(
                v_flex()
                    .mt(px(8.))
                    .pt(px(7.))
                    .border_t_1()
                    .border_color(theme::border())
                    .text_size(px(12.))
                    .children(subs),
            )
            .into_any_element()
    }
}
