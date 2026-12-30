//! Achievements page: categories on the left, list on the right.

use aaru_core::account::achievements::{Achievement, TABLE};

use super::*;

const ROW: f32 = 60.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Show {
    All,
    Todo,
    Done,
}

/// Filters of the Achievements page.
pub(super) struct AchievementView {
    pub(super) goal: Option<u64>,
    pub(super) show: Show,
}

impl Default for AchievementView {
    fn default() -> Self {
        Self {
            goal: None,
            show: Show::All,
        }
    }
}

impl Stats {
    pub(super) fn achievements(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        if model.account.achievements.is_empty() {
            return self.nothing_yet(IconName::Trophy, text.achievements.empty);
        }
        h_flex()
            .size_full()
            .items_start()
            .child(self.goals(model, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.achievements_header(cx))
                    .when(!model.account.knows_rewards(), |this| {
                        this.child(
                            div()
                                .flex_shrink_0()
                                .px_6()
                                .pt(px(12.))
                                .text_size(px(12.))
                                .text_color(theme::muted())
                                .child(text.achievements.rewards_unknown),
                        )
                    })
                    .child(self.achievements_summary(model))
                    .child(self.achievements_list(model, cx)),
            )
            .into_any_element()
    }

    fn in_goal(&self) -> impl Iterator<Item = &'static Achievement> {
        let goal = self.achievement_view.goal;
        TABLE
            .achievements
            .iter()
            .filter(move |a| goal.is_none_or(|goal| a.goal == goal))
    }

    fn goals(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let all = &TABLE.achievements;
        let done = all.iter().filter(|a| model.account.done(a.id)).count();
        let count = format!("{done}/{}", all.len());
        let mut rows = vec![
            all_row(
                text.achievements.all_achievements,
                count,
                self.achievement_view.goal.is_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.achievement_view.goal = None;
                this.filtered(cx);
            })),
        ];
        for goal in &TABLE.goals {
            let id = goal.id;
            let all = TABLE.achievements.iter().filter(|a| a.goal == id);
            let (count, done) = all.fold((0, 0), |(count, done), a| {
                (count + 1, done + usize::from(model.account.done(a.id)))
            });
            let active = self.achievement_view.goal == Some(id);
            let color = if done == count {
                theme::green()
            } else {
                theme::accent()
            };
            rows.push(
                press(("goal", id), self.achievement_texts.goal(id).to_owned())
                    .flex_shrink_0()
                    .px_2()
                    .py(px(7.))
                    .gap(px(10.))
                    .rounded(px(6.))
                    .hover(|style| style.bg(theme::hover()))
                    .when(active, |this| this.bg(theme::selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.achievement_view.goal = (!active).then_some(id);
                        this.filtered(cx);
                    }))
                    .child(picture("achievements", id).size(px(30.)).flex_shrink_0())
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(5.))
                            .child(
                                h_flex()
                                    .items_start()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .line_height(px(17.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(self.achievement_texts.goal(id).to_owned()),
                                    )
                                    .child(small_text(format!("{done}/{count}"))),
                            )
                            .child(h_flex().child(bar(done as f32 / count.max(1) as f32, color))),
                    ),
            );
        }
        self.side_list(rows)
    }

    fn achievements_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let title = match self.achievement_view.goal {
            Some(goal) => self.achievement_texts.goal(goal).to_owned(),
            None => text.achievements.all_achievements.to_owned(),
        };
        let choices = [
            (Show::All, text.all),
            (Show::Todo, text.achievements.todo),
            (Show::Done, text.achievements.done),
        ];
        let mut chips = Vec::new();
        for (show, label) in choices {
            chips.push(
                chip(label, self.achievement_view.show == show).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.achievement_view.show = show;
                        this.filtered(cx);
                    },
                )),
            );
        }
        let engine = self.engine.clone();
        let stardb = move |_: &mut App| engine.model().account.stardb();
        let engine = self.engine.clone();
        let uiaf = move |_: &mut App| engine.model().account.uiaf(Local::now().timestamp());
        page_header(title)
            .children(chips)
            .child(div().flex_1())
            .child(
                self.copy_button("stardb", text.achievements.copy_stardb, stardb, cx)
                    .quiet(),
            )
            .child(
                self.copy_button("uiaf", text.achievements.copy_uiaf, uiaf, cx)
                    .quiet(),
            )
    }

    fn achievements_summary(&self, model: &Model) -> impl IntoElement + use<> {
        let (mut count, mut done, mut left, mut earned) = (0, 0, 0, 0);
        for a in self.in_goal() {
            count += 1;
            if model.account.done(a.id) {
                done += 1;
                earned += a.primogems;
            } else {
                left += a.primogems;
            }
        }
        self.progress_summary((done, count), (left, earned))
    }

    /// How many are done among how many, then the primogems left and earned.
    pub(super) fn progress_summary(
        &self,
        (done, count): (u32, u32),
        (left, earned): (u64, u64),
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let ratio = f64::from(done) / f64::from(count.max(1));
        let gems = |label, value: u64| {
            v_flex().flex_shrink_0().child(small(label)).child(
                h_flex()
                    .gap(px(5.))
                    .child(picture("items", "primogem").size(px(18.)))
                    .child(big(text.number(value as f64))),
            )
        };
        h_flex()
            .flex_shrink_0()
            .px_6()
            .pt(px(22.))
            .pb(px(16.))
            .gap(px(40.))
            .items_end()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(9.))
                    .child(h_flex().child(bar(ratio as f32, theme::accent())))
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap(px(6.))
                            .child(big(text.number(f64::from(done))))
                            .child(div().text_color(theme::muted()).child(format!(
                                "{} {} · {}",
                                text.of,
                                text.number(f64::from(count)),
                                // 99.9% must not read as 100%.
                                text.percent((ratio * 100.).floor() / 100.)
                            ))),
                    ),
            )
            .child(gems(text.achievements.primogems_left, left))
            .child(gems(text.achievements.primogems_earned, earned))
    }

    fn achievements_list(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let search = self.query(cx);
        let texts = &self.achievement_texts;
        let matches = |a: &&Achievement| {
            search.is_empty()
                || texts.title(a.id).to_lowercase().contains(&search)
                || texts.description(a.id).to_lowercase().contains(&search)
        };
        let shown = |a: &&Achievement| match self.achievement_view.show {
            Show::All => true,
            Show::Todo => !model.account.done(a.id),
            Show::Done => model.account.done(a.id),
        };
        let mut list: Vec<&'static Achievement> =
            self.in_goal().filter(shown).filter(matches).collect();
        // What is left to do first, then the latest completed.
        list.sort_by_key(|a| {
            let progress = model.account.achievements.get(&a.id);
            let done = progress.is_some_and(|p| p.done);
            let at = progress.and_then(|p| p.at).filter(|_| done);
            (done, std::cmp::Reverse(at))
        });
        if list.is_empty() {
            return div()
                .px_6()
                .text_color(theme::muted())
                .child(self.text().nothing_here)
                .into_any_element();
        }
        let count = list.len();
        let rows = cx.processor(move |this, range: Range<usize>, _, cx| {
            let engine = this.engine.clone();
            let model = engine.model();
            range
                .filter_map(|i| list.get(i))
                .map(|a| this.achievement(&model, a, cx))
                .collect::<Vec<_>>()
        });
        self.long_list("achievements", count, rows)
    }

    fn achievement(&self, model: &Model, a: &Achievement, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let progress = model.account.achievements.get(&a.id);
        let done = progress.is_some_and(|p| p.done);
        let current = progress.map_or(0, |p| p.current).min(a.progress);
        let date = progress.and_then(|p| p.at).filter(|_| done);
        h_flex()
            .id(("achievement", a.id))
            .h(px(ROW))
            .w_full()
            .px_6()
            .gap_4()
            .hover(|style| style.bg(theme::hover()))
            .child(check(done))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .line_height(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .when(done, |this| this.text_color(theme::secondary()))
                            .child(self.achievement_texts.title(a.id).to_owned()),
                    )
                    .child(
                        div()
                            .line_clamp(2)
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(theme::muted())
                            .child(self.achievement_texts.description(a.id).to_owned()),
                    ),
            )
            .children(self.quest_buttons(model, a, cx))
            .child(v_flex().w(px(130.)).flex_shrink_0().gap(px(5.)).when(
                !done && a.progress > 1,
                |this| {
                    this.child(small_text(format!(
                        "{} / {}",
                        text.number(current as f64),
                        text.number(a.progress as f64)
                    )))
                    .child(h_flex().child(bar(current as f32 / a.progress as f32, theme::accent())))
                },
            ))
            .child(
                cell(76.)
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .children(date.map(|at| clock(at * 1000, "%d/%m/%Y"))),
            )
            .child(
                cell(44.)
                    .when(done, |this| this.opacity(0.45))
                    .child(primogems(text, a.primogems)),
            )
            .into_any_element()
    }

    /// Its quest, then the map: nothing for the achievements of something else.
    fn quest_buttons(
        &self,
        model: &Model,
        a: &Achievement,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let quest = self.quest_of(model, a)?;
        let open = Button::new(("achievement-quest", a.id))
            .quiet()
            .icon(Icon::new(IconName::BookOpen))
            .tooltip(self.text().quests.of_achievement)
            .on_click(cx.listener(move |this, _, window, cx| this.show_quest(quest, window, cx)));
        let buttons = h_flex().flex_shrink_0().gap_1().child(open);
        Some(buttons.children(self.map_button(quest, cx)))
    }
}

/// A round box, ticked once it is done.
pub(super) fn check(done: bool) -> Div {
    let check = h_flex()
        .size(px(16.))
        .flex_shrink_0()
        .justify_center()
        .rounded_full();
    if !done {
        return check.border_1().border_color(theme::muted().opacity(0.5));
    }
    check.bg(theme::green()).child(
        Icon::new(IconName::Check)
            .size(px(11.))
            .text_color(theme::background()),
    )
}
