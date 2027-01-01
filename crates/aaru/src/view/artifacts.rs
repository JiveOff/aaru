//! Artifacts page: sets on the left, inventory on the right.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use aaru_core::account::gear::{self, Stat};
use aaru_core::account::roster::{Artifact, Owned, Standing};

use super::wishes::star_color;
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
    Stat(Stat),
}

/// Main stats to choose from. A flower and a plume only have one.
const MAIN_STATS: [Stat; 15] = [
    Stat::HpPercent,
    Stat::AttackPercent,
    Stat::DefensePercent,
    Stat::ElementMastery,
    Stat::ChargeEfficiency,
    Stat::Critical,
    Stat::CriticalHurt,
    Stat::FireAddHurt,
    Stat::WaterAddHurt,
    Stat::GrassAddHurt,
    Stat::ElecAddHurt,
    Stat::IceAddHurt,
    Stat::WindAddHurt,
    Stat::RockAddHurt,
    Stat::PhysicalAddHurt,
];

pub(super) struct ArtifactView {
    pub(super) set: Option<u64>,
    pub(super) slot: Option<usize>,
    pub(super) main: Option<Stat>,
    pub(super) unequipped: bool,
    pub(super) sort: Sort,
}

impl ArtifactView {
    fn holds(&self, owned: &Owned, kind: &gear::Artifact) -> bool {
        self.set.is_none_or(|set| kind.set == set)
            && self.slot.is_none_or(|slot| kind.slot == slot)
            && !(self.unequipped && owned.owner.is_some())
    }
}

impl Default for ArtifactView {
    fn default() -> Self {
        Self {
            set: None,
            slot: None,
            main: None,
            unequipped: false,
            sort: Sort::CritValue,
        }
    }
}

impl Stats {
    pub(super) fn artifacts(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let mut all: Vec<(Owned, gear::Artifact)> = model
            .roster
            .all_artifacts()
            .filter_map(|owned| Some((owned, gear::artifact(owned.artifact.id)?)))
            .collect();
        if all.is_empty() {
            return self.nothing_yet(IconName::Gem, text.artifacts.empty);
        }
        let mut rarities: Vec<u64> = all.iter().map(|(_, kind)| kind.stars).collect();
        rarities.sort_unstable_by_key(|stars| Reverse(*stars));
        rarities.dedup();
        all.retain(|(owned, _)| !self.settings.hidden_rarities.hides(owned));
        let mut list: Vec<Owned> = all
            .iter()
            .filter(|(owned, kind)| self.artifact_view.holds(owned, kind))
            .map(|(owned, _)| *owned)
            .collect();
        // Only the main stats that lead somewhere, and the chosen one to remove it.
        let found: HashSet<Stat> = list.iter().filter_map(|o| o.artifact.main_stat()).collect();
        let mains = MAIN_STATS.into_iter();
        let mains =
            mains.filter(|stat| found.contains(stat) || self.artifact_view.main == Some(*stat));
        let mains: Vec<Stat> = mains.collect();
        if self.artifact_view.main.is_some() {
            list.retain(|o| o.artifact.main_stat() == self.artifact_view.main);
        }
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
                    .child(self.artifacts_rarities(&rarities, cx))
                    .child(self.artifacts_filters(&mains, cx))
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
            all_row(
                text.artifacts.all_artifacts,
                count,
                self.artifact_view.set.is_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.artifact_view.set = None;
                this.filtered(cx);
            })),
        ];
        for (set, count, slot, name) in sets {
            let active = self.artifact_view.set == Some(set);
            rows.push(
                press(("set", set), name.clone())
                    .min_h(px(40.))
                    .flex_shrink_0()
                    .px_2()
                    .gap(px(10.))
                    .rounded(px(6.))
                    .hover(|style| style.bg(theme::hover()))
                    .when(active, |this| this.bg(theme::selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.artifact_view.set = (!active).then_some(set);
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
        self.side_list(rows)
    }

    fn artifacts_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let title = match self.artifact_view.set {
            Some(set) => self.names.set(set),
            None => text.artifacts.all_artifacts.to_owned(),
        };
        page_header(title)
            .child(div().flex_1())
            .child(self.good_buttons(export::ARTIFACTS, cx))
    }

    fn artifacts_summary(&self, list: &[Owned]) -> impl IntoElement {
        let text = self.text();
        let values = list.iter().map(|o| gear::crit_value(&o.artifact.subs));
        let (best, good) = values.fold((0f32, 0), |(best, good), value| {
            (best.max(value), good + usize::from(value >= GOOD_CRIT))
        });
        let facts = [
            (text.menu.artifacts, text.number(list.len() as f64)),
            (
                text.artifacts.equipped,
                list.iter()
                    .filter(|o| o.owner.is_some())
                    .count()
                    .to_string(),
            ),
            (text.artifacts.best_crit_value, text.decimal(best)),
            (text.artifacts.over_30, good.to_string()),
        ];
        h_flex()
            .flex_shrink_0()
            .px_6()
            .pt(px(20.))
            .pb(px(12.))
            .gap(px(44.))
            .children(facts.map(|(label, value)| v_flex().child(small(label)).child(big(value))))
    }

    /// Apart from the other filters: kept, and for the exports too.
    fn artifacts_rarities(&self, rarities: &[u64], cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let chips = rarities.iter().map(|&stars| {
            let shown = !self.settings.hidden_rarities.has(stars);
            chip(format!("{stars}★"), shown)
                .when(shown, |this| this.text_color(star_color(stars as u8)))
                .when(!shown, |this| this.opacity(0.6))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.hidden_rarities.turn(stars);
                    this.engine.hide_rarities(&this.settings.hidden_rarities);
                    this.save();
                    this.filtered(cx);
                }))
                .into_any_element()
        });
        let detail = small(text.artifacts.rarity_detail).pl_2();
        let chips = chips.chain([detail.into_any_element()]).collect();
        chip_row("artifact-rarities", text.artifacts.rarity, chips)
    }

    fn artifacts_filters(&self, mains: &[Stat], cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let mut stats = Vec::new();
        for &stat in mains {
            let active = self.artifact_view.main == Some(stat);
            stats.push(chip(text.stat_label(stat), active).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.artifact_view.main = (!active).then_some(stat);
                    this.filtered(cx);
                },
            )));
        }
        let mut slots = Vec::new();
        for (slot, name) in text.artifacts.slots.into_iter().enumerate() {
            let active = self.artifact_view.slot == Some(slot);
            // The Wanderer's Troupe pieces serve as icons.
            slots.push(
                press(("slot", slot), name)
                    .size(px(28.))
                    .justify_center()
                    .rounded(px(5.))
                    .when(active, |this| this.bg(theme::selected()))
                    .when(self.artifact_view.slot.is_some() && !active, |this| {
                        this.opacity(0.45)
                    })
                    .hover(|style| style.bg(theme::hover()).opacity(1.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.artifact_view.slot = (!active).then_some(slot);
                        // Another slot rarely has the same main stats.
                        this.artifact_view.main = None;
                        this.filtered(cx);
                    }))
                    .child(picture("artifacts", format!("15031_{slot}")).size(px(22.))),
            );
        }
        slots.push(
            chip(text.artifacts.unequipped, self.artifact_view.unequipped).on_click(cx.listener(
                |this, _, _, cx| {
                    this.artifact_view.unequipped = !this.artifact_view.unequipped;
                    this.filtered(cx);
                },
            )),
        );
        v_flex()
            .flex_shrink_0()
            .child(chip_row("artifact-filters", text.artifacts.filter, slots))
            .when(!stats.is_empty(), |this| {
                this.child(chip_row("artifact-mains", text.artifacts.main_stat, stats))
            })
    }

    fn artifacts_sorts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let sorts = [
            Sort::CritValue,
            Sort::Stat(Stat::Critical),
            Sort::Stat(Stat::CriticalHurt),
            Sort::Stat(Stat::ChargeEfficiency),
            Sort::Stat(Stat::ElementMastery),
            Sort::Stat(Stat::HpPercent),
            Sort::Stat(Stat::AttackPercent),
            Sort::Stat(Stat::DefensePercent),
        ];
        let mut chips = Vec::new();
        for sort in sorts {
            let label = match sort {
                Sort::CritValue => text.artifacts.crit_value.to_owned(),
                Sort::Stat(stat) => text.stat_label(stat),
            };
            chips.push(
                chip(label, self.artifact_view.sort == sort).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.artifact_view.sort = sort;
                        this.filtered(cx);
                    },
                )),
            );
        }
        chip_row("artifact-sorts", text.artifacts.sort_by, chips).pb(px(12.))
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
        // Rounded: the order of tied artifacts stays stable.
        let rounded = |value: f32| (value * 10_000.).round() as i64;
        list.sort_by_cached_key(|o| {
            let crit = rounded(gear::crit_value(&o.artifact.subs));
            let (standing, value) = match self.artifact_view.sort {
                Sort::CritValue => (Standing::Active, crit),
                Sort::Stat(stat) => {
                    let (standing, value) = o.artifact.standing(stat);
                    (standing, rounded(value))
                }
            };
            (Reverse((standing, value, o.artifact.level, crit)), o.guid)
        });
        let items: Vec<(u64, Option<u64>)> = list.iter().map(|o| (o.guid, o.owner)).collect();
        let width = f32::from(inner_size(window).width) - AROUND;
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
        let color = star_color(kind.stars as u8);
        let active = gear::sub_stats(&artifact.subs).into_iter();
        let active = active.map(|sub| (sub, None));
        let inactive = artifact.inactive();
        let inactive = inactive.map(|(sub, level)| (sub, Some(level)));
        let subs = active
            .chain(inactive)
            .map(|(sub, unlock)| self.substat(&sub, unlock));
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
                    .child(div().rounded(px(6.)).bg(color.opacity(0.16)).child(
                        picture("artifacts", format!("{}_{}", kind.set, kind.slot)).size(px(54.)),
                    ))
                    .child(
                        v_flex()
                            .items_end()
                            .gap(px(4.))
                            .child(
                                h_flex()
                                    .h(px(24.))
                                    .gap(px(7.))
                                    .child(small_text(format!(
                                        "+{}",
                                        artifact.level.saturating_sub(1)
                                    )))
                                    .children(owner.map(|avatar| portrait(avatar, 24.))),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(color)
                                    .child("★".repeat(kind.stars as usize)),
                            ),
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
                    .text_color(main.map_or(theme::muted(), |(stat, _)| self.stat_color(stat)))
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

    /// The stat that the page is sorted by stands out.
    fn stat_color(&self, stat: Stat) -> Hsla {
        if self.artifact_view.sort == Sort::Stat(stat) {
            theme::text()
        } else {
            theme::muted()
        }
    }

    /// `unlock`: the level that it waits for.
    fn substat(&self, sub: &gear::Sub, unlock: Option<u32>) -> Div {
        let text = self.text();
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
                    .text_color(self.stat_color(sub.stat))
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
    }
}

fn chip_row(id: &'static str, label: &'static str, chips: Vec<impl IntoElement>) -> Stateful<Div> {
    h_flex()
        // The same stat can be on two lines.
        .id(id)
        .flex_shrink_0()
        .items_start()
        .pl_6()
        .pr(px(16.))
        .pb(px(4.))
        .child(small(label).w(px(76.)).flex_shrink_0().pt(px(5.)))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .flex_wrap()
                .gap(px(2.))
                .children(chips),
        )
}
