//! Quests page: kinds and regions on the left, list on the right.

use aaru_core::account::quests::{self, Kind, QUESTS, Quest, Status};

use aaru_core::account::achievements::Achievement;

use super::achievements::check;
use super::*;

const ROW: f32 = 60.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Show {
    All,
    /// Those that the game has opened.
    Open,
    Todo,
    Done,
}

/// What the list shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Among {
    Kind(Kind),
    /// World Quests of a region.
    Region(u64),
}

impl Among {
    fn has(self, quest: &Quest) -> bool {
        match self {
            Self::Kind(kind) => quest.kind == kind,
            Self::Region(region) => quest.kind == Kind::World && quest.region == region,
        }
    }
}

/// Filters of the Quests page.
pub(super) struct QuestView {
    among: Among,
    show: Show,
    /// The one that another page sent the player to.
    pointed: Option<u64>,
}

impl Default for QuestView {
    fn default() -> Self {
        Self {
            among: Among::Kind(Kind::World),
            show: Show::All,
            pointed: None,
        }
    }
}

/// How many are finished, then how many there are.
fn count(model: &Model, among: Among) -> (usize, usize) {
    let finished = &model.account.quests;
    let quests = QUESTS.iter().filter(|quest| among.has(quest));
    let quests = quests.filter(|quest| quest.is_shown(&model.account, &model.roster));
    quests.fold((0, 0), |(done, all), quest| {
        let is_done = quest.is_done(finished);
        (done + usize::from(is_done), all + 1)
    })
}

impl Stats {
    pub(super) fn quests(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text().quests;
        if model.account.quests.is_empty() {
            return self.nothing(IconName::BookOpen, text.empty, text.empty_detail);
        }
        h_flex()
            .size_full()
            .items_start()
            .child(self.quest_groups(model, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.quests_header(cx))
                    .child(self.quests_summary(model))
                    .child(self.quests_list(model, cx)),
            )
            .into_any_element()
    }

    fn among_name(&self, among: Among) -> SharedString {
        let text = self.text().quests;
        match among {
            Among::Kind(Kind::World) => text.world.into(),
            Among::Kind(Kind::Archon) => text.archon.into(),
            Among::Kind(Kind::Story) => text.story.into(),
            Among::Kind(Kind::Homework) => text.homework.into(),
            Among::Kind(Kind::Revelation) => text.revelation.into(),
            Among::Kind(Kind::Naturalist) => text.naturalist.into(),
            Among::Kind(Kind::TeaParty) => text.tea_party.into(),
            Among::Region(region) => {
                let name = self.quest_texts.region(region).map(str::to_owned);
                name.map_or(text.elsewhere.into(), Into::into)
            }
        }
    }

    fn quest_groups(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let regions = self.quest_texts.regions().into_iter().chain([0]);
        let world = [Among::Kind(Kind::World)].into_iter();
        let world = world.chain(regions.map(Among::Region));
        let others = [Kind::Archon, Kind::Story].map(Among::Kind);
        // Those of a character that the player does not own are left out.
        let of_characters = [
            Kind::Homework,
            Kind::Revelation,
            Kind::Naturalist,
            Kind::TeaParty,
        ];
        let of_characters = of_characters.map(Among::Kind).into_iter();
        let of_characters = of_characters.filter(|among| count(model, *among).1 > 0);
        let rows = world.chain(others).chain(of_characters).map(|among| {
            let (done, all) = count(model, among);
            let active = self.quest_view.among == among;
            let color = if done == all {
                theme::green()
            } else {
                theme::accent()
            };
            let name = self.among_name(among);
            let icon = match among {
                Among::Region(region) => {
                    Some(self.region_icon(self.quest_texts.region(region), 24.))
                }
                Among::Kind(_) => None,
            };
            press(format!("quests-{name}"), name.clone())
                .flex_shrink_0()
                .pr_2()
                // The regions are inside the World Quests.
                .pl(px(if icon.is_some() { 14. } else { 8. }))
                .gap(px(10.))
                .py(px(7.))
                .rounded(px(6.))
                .hover(|style| style.bg(theme::hover()))
                .when(active, |this| this.bg(theme::selected()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.quest_view.among = among;
                    this.quest_view.pointed = None;
                    this.filtered(cx);
                }))
                .children(icon)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(5.))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(name),
                                )
                                .child(small_text(format!("{done}/{all}"))),
                        )
                        .child(h_flex().child(bar(done as f32 / all.max(1) as f32, color))),
                )
        });
        self.side_list(rows.collect())
    }

    fn quests_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let choices = [
            (Show::All, text.quests.all),
            (Show::Open, text.quests.open),
            (Show::Todo, text.quests.todo),
            (Show::Done, text.quests.done),
        ];
        let chips = choices.map(|(show, label)| {
            chip(label, self.quest_view.show == show).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.quest_view.show = show;
                    this.quest_view.pointed = None;
                    this.filtered(cx);
                },
            ))
        });
        page_header(self.among_name(self.quest_view.among).to_string()).children(chips)
    }

    fn quests_summary(&self, model: &Model) -> impl IntoElement + use<> {
        let (mut done, mut count, mut left, mut earned) = (0, 0, 0, 0);
        let quests = QUESTS.iter().filter(|q| self.quest_view.among.has(q));
        for quest in quests.filter(|q| q.is_shown(&model.account, &model.roster)) {
            count += 1;
            if quest.is_done(&model.account.quests) {
                done += 1;
                earned += quest.primogems;
            } else {
                left += quest.primogems;
            }
        }
        let remark = small(self.text().quests.primogems);
        v_flex()
            .flex_shrink_0()
            .child(self.progress_summary((done, count), (left, earned)))
            .child(div().px_6().pb(px(12.)).child(remark))
    }

    /// Those of the list, what is left to do first.
    fn quests_shown(&self, model: &Model, search: &str) -> Vec<&'static Quest> {
        let texts = &self.quest_texts;
        let finds = |words: &str| words.to_lowercase().contains(search);
        let matches = |quest: &&Quest| {
            search.is_empty()
                || finds(texts.title(quest))
                || finds(texts.description(quest))
                || texts.chapter(quest).is_some_and(|chapter| finds(&chapter))
        };
        let is_done = |quest: &&Quest| quest.is_done(&model.account.quests);
        let shown = |quest: &&Quest| match self.quest_view.show {
            Show::All => true,
            Show::Open => quest.is_open(&model.account),
            Show::Todo => !is_done(quest),
            Show::Done => is_done(quest),
        };
        let quests = QUESTS.iter().filter(|q| self.quest_view.among.has(q));
        let out_of_reach = |q: &Quest| q.is_out_of_reach(&model.account, &model.roster);
        let all = self.quest_view.show == Show::All;
        let quests = quests
            .filter(|q| q.is_shown(&model.account, &model.roster) || (all && out_of_reach(q)));
        let mut list: Vec<&Quest> = quests.filter(shown).filter(matches).collect();
        list.sort_by_key(|quest| {
            let account = &model.account;
            (
                out_of_reach(quest),
                is_done(quest),
                !quest.is_open(account),
                !quest.is_received(account),
            )
        });
        list
    }

    fn quests_list(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let list = self.quests_shown(model, &self.query(cx));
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
                .map(|quest| this.quest(&model, quest, cx))
                .collect::<Vec<_>>()
        });
        self.long_list("quests", count, rows)
    }

    fn quest(&self, model: &Model, quest: &'static Quest, cx: &mut Context<Self>) -> AnyElement {
        let done = quest.is_done(&model.account.quests);
        let title = SharedString::from(self.quest_texts.title(quest).to_owned());
        let chapter = self.quest_texts.chapter(quest);
        let description = self.quest_texts.description(quest).to_owned();
        let detail = chapter.into_iter().chain([description]);
        let detail: Vec<_> = detail.filter(|words| !words.is_empty()).collect();
        let pointed = self.quest_view.pointed == Some(quest.id());
        let out_of_reach = quest.is_out_of_reach(&model.account, &model.roster);
        h_flex()
            .id(("quest", quest.id()))
            .h(px(ROW))
            .w_full()
            .px_6()
            .gap_4()
            .hover(|style| style.bg(theme::hover()))
            .when(pointed, |this| this.bg(theme::selected()))
            .when(out_of_reach, |this| this.opacity(0.45))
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
                            .child(title),
                    )
                    .child(
                        div()
                            .line_clamp(2)
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(theme::muted())
                            .child(detail.join(" · ")),
                    ),
            )
            .children(self.quest_status(model, quest, cx))
            .child(
                cell(44.)
                    .when(done, |this| this.opacity(0.45))
                    .when(quest.primogems > 0, |this| {
                        this.child(primogems(self.text(), quest.primogems))
                    }),
            )
            .child(cell(32.).children(self.map_button(quest, cx)))
            .into_any_element()
    }

    /// What to do about a quest that is not finished, when that is known.
    fn quest_status(
        &self,
        model: &Model,
        quest: &'static Quest,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let status = quest.status(&model.account, &model.roster);
        let words = self.status_words(status)?;
        Some(match status {
            Status::After(first) => press(("quest-first", quest.id()), words.clone())
                .flex_shrink_0()
                .max_w(px(260.))
                .px_2()
                .py_1()
                .rounded(px(6.))
                .hover(|style| style.bg(theme::selected()))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.show_quest(first, window, cx)),
                )
                .child(small_text(words).truncate())
                .into_any_element(),
            Status::Open => small_text(words)
                .flex_shrink_0()
                .text_color(theme::accent())
                .into_any_element(),
            _ => small_text(words).flex_shrink_0().into_any_element(),
        })
    }

    pub(super) fn status_words(&self, status: Status) -> Option<String> {
        let text = self.text();
        match status {
            Status::Open => Some(text.quests.is_open.to_owned()),
            Status::Waiting => Some(text.quests.waiting.to_owned()),
            Status::After(first) => {
                let title = self.quest_texts.title(first);
                Some(format!("{} {title}", text.quests.first))
            }
            Status::Rank(rank) => Some(format!("{} {rank}", text.adventure_rank)),
            Status::Level(avatar, level) => {
                let name = self.names.avatar(avatar);
                Some(format!(
                    "{} {name} {} {level}",
                    text.quests.needs, text.level
                ))
            }
            Status::Done | Status::Unknown => None,
        }
    }

    /// Opens the map where a quest starts, when that is known.
    pub(super) fn map_button(
        &self,
        quest: &'static Quest,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        let known = self.quest_map(quest)?;
        let button = Button::new(("quest-map", quest.id()))
            .quiet()
            .icon(Icon::new(IconName::MapPin))
            .tooltip(self.text().quests.on_map)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_on_map(quest, known, window, cx);
            }));
        Some(button)
    }

    /// Opens this page on a quest.
    pub(super) fn show_quest(
        &mut self,
        quest: &'static Quest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quest_view = QuestView {
            among: match quest.kind {
                Kind::World => Among::Region(quest.region),
                kind => Among::Kind(kind),
            },
            show: Show::All,
            pointed: Some(quest.id()),
        };
        self.go(Page::Quests, window, cx);
        let engine = self.engine.clone();
        let list = self.quests_shown(&engine.model(), "");
        if let Some(at) = list.iter().position(|other| other.id() == quest.id()) {
            self.rows.scroll_to_item(at, ScrollStrategy::Center);
        }
        cx.notify();
    }

    /// The quest to open for an achievement: the first one left to do.
    pub(super) fn quest_of(
        &self,
        model: &Model,
        achievement: &Achievement,
    ) -> Option<&'static Quest> {
        let quests = achievement.quests.iter().filter_map(|id| quests::find(*id));
        let quests: Vec<_> = quests
            .filter(|q| q.is_shown(&model.account, &model.roster))
            .collect();
        let left = quests.iter().find(|q| !q.is_done(&model.account.quests));
        left.or(quests.first()).copied()
    }
}
