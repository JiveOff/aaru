//! Wishes page: banners and their pity on the left, wishes on the right.

use std::ops::Range;

use aaru_core::wish_log::Problem;
use aaru_core::wishes::{self, Banner, History, Pulls};
use gpui_kit::component::Disableable as _;

use crate::wishes::Outcome;

use super::*;

const ROW: f32 = 48.;
/// The odds of a 5-star rise from here on, by share of the hard pity.
const SOFT_PITY: f32 = 0.8;

impl Stats {
    pub(super) fn wishes(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let Some((uid, history)) = model.wishes.current() else {
            return self.no_wishes(model, cx);
        };
        let pulls = history.pulls(self.banner);
        h_flex()
            .size_full()
            .items_start()
            .child(self.banners(model, uid, history, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.wishes_header(model, cx))
                    .children(self.wish_outcome(model))
                    .child(self.wishes_summary(&pulls))
                    .child(self.wishes_list(&pulls, cx)),
            )
            .into_any_element()
    }

    fn no_wishes(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                Icon::new(IconName::Sparkles)
                    .size(px(24.))
                    .text_color(theme::muted()),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text.wishes_empty),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_color(theme::muted())
                    .child(text.wishes_how),
            )
            .child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .child(self.read_button(model, cx))
                    .child(self.link_button(model, cx))
                    .child(self.import_button(model, cx)),
            )
            .children(self.wish_outcome(model))
            .into_any_element()
    }

    fn banners(
        &self,
        model: &Model,
        shown: u64,
        history: &History,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let text = self.text();
        let mut rows = Vec::new();
        for banner in Banner::ALL {
            let pulls = history.pulls(banner);
            if pulls.all.is_empty() && banner != self.banner {
                continue;
            }
            let pity = banner.hard_pity();
            rows.push(
                v_flex()
                    .id(("banner", u64::from(banner.code())))
                    .flex_shrink_0()
                    .px_2()
                    .py(px(8.))
                    .gap(px(6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::hover()))
                    .when(self.banner == banner, |this| this.bg(theme::selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.banner = banner;
                        this.filtered(cx);
                    }))
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(text.banner(banner)),
                            )
                            .child(small_text(match pity {
                                Some(pity) => format!("{} / {pity}", pulls.since_five),
                                None => text.number(pulls.all.len() as f64),
                            })),
                    )
                    .children(pity.map(|pity| {
                        let ratio = pulls.since_five as f32 / pity as f32;
                        h_flex().child(bar(ratio, pity_color(ratio)))
                    })),
            );
        }
        let mut accounts = Vec::new();
        if model.wishes.accounts.len() > 1 {
            for uid in model.wishes.accounts.keys().copied() {
                accounts.push(chip(uid.to_string(), uid == shown).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.engine.show_account(uid);
                        this.filtered(cx);
                    },
                )));
            }
        }
        let accounts = (!accounts.is_empty()).then(|| {
            h_flex()
                .flex_shrink_0()
                .flex_wrap()
                .p_2()
                .gap(px(2.))
                .border_b_1()
                .border_color(theme::border())
                .children(accounts)
                .into_any_element()
        });
        self.side_list(rows, accounts)
    }

    fn wishes_header(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let mut chips = Vec::new();
        for (stars, label) in [(5, "5★"), (4, "4★ +"), (0, text.all)] {
            let active = self.least_stars == stars;
            chips.push(
                chip(label, active).on_click(cx.listener(move |this, _, _, cx| {
                    this.least_stars = stars;
                    this.filtered(cx);
                })),
            );
        }
        page_header(text.banner(self.banner).into())
            .children(chips)
            .child(div().flex_1())
            .child(self.link_button(model, cx))
            .child(self.import_button(model, cx))
            .child(self.export_button(model, cx))
            .child(self.read_button(model, cx))
    }

    fn read_button(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let reading = is_reading(model);
        Button::new("read-wishes")
            .primary()
            .small()
            .icon(Icon::new(IconName::RefreshCw))
            .label(self.text().read_wishes)
            .loading(reading)
            .disabled(reading)
            .on_click(cx.listener(|this, _, _, cx| {
                let engine = this.engine.clone();
                let read = async move { engine.read_wishes() };
                cx.background_executor().spawn(read).detach();
            }))
    }

    /// The address opens the wishes to whoever has it: it only goes to the
    /// clipboard, and only on request.
    fn link_button(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        const ID: &str = "wish-link";
        let copied = self.copied.is_some_and(|(button, _)| button == ID);
        let (icon, label) = if copied {
            (IconName::Check, self.text().copied)
        } else {
            (IconName::Link, self.text().copy_link)
        };
        Button::new(ID)
            .ghost()
            .small()
            .icon(Icon::new(icon))
            .label(label)
            .disabled(is_reading(model))
            .on_click(cx.listener(|this, _, _, cx| {
                let engine = this.engine.clone();
                let find = async move { engine.wish_link() };
                let link = cx.background_executor().spawn(find);
                cx.spawn(async move |this, cx| {
                    let Some(link) = link.await else {
                        return;
                    };
                    let _ = this.update(cx, |this, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.reveal().to_owned()));
                        this.copied = Some((ID, Instant::now()));
                        cx.notify();
                    });
                })
                .detach();
            }))
    }

    fn import_button(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("import-wishes")
            .ghost()
            .small()
            .icon(Icon::new(IconName::Download))
            .label(self.text().import)
            .disabled(is_reading(model))
            .on_click(cx.listener(|this, _, _, cx| {
                let engine = this.engine.clone();
                let chosen = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                });
                cx.background_executor()
                    .spawn(async move {
                        if let Ok(Ok(Some(paths))) = chosen.await {
                            for path in paths {
                                engine.import_wishes(&path);
                            }
                        }
                    })
                    .detach();
            }))
    }

    fn export_button(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("export-wishes")
            .ghost()
            .small()
            .icon(Icon::new(IconName::Upload))
            .label(self.text().export)
            .disabled(is_reading(model))
            .on_click(cx.listener(|this, _, _, cx| {
                let engine = this.engine.clone();
                let folder = ["USERPROFILE", "HOME"]
                    .into_iter()
                    .find_map(std::env::var_os);
                let folder = std::path::PathBuf::from(folder.unwrap_or_default());
                let name = format!("aaru-wishes-{}.json", Local::now().format("%Y-%m-%d"));
                let chosen = cx.prompt_for_new_path(&folder, Some(&name));
                cx.background_executor()
                    .spawn(async move {
                        if let Ok(Ok(Some(path))) = chosen.await {
                            engine.export_wishes(&path);
                        }
                    })
                    .detach();
            }))
    }

    fn wish_outcome(&self, model: &Model) -> Option<impl IntoElement> {
        let text = self.text();
        let count = |n: usize| text.number(n as f64);
        let (color, message) = match model.wish_outcome {
            Outcome::Nothing => return None,
            Outcome::Reading(n) => (
                theme::muted(),
                format!("{} {}", text.reading_wishes, count(n)),
            ),
            Outcome::Added(0) => (theme::muted(), text.no_new_wish.into()),
            Outcome::Added(n) => (
                theme::green(),
                format!("{} {}", text.wishes_added, count(n)),
            ),
            Outcome::Exported(0) => (theme::green(), text.wishes_exported.into()),
            Outcome::Exported(n) => (
                theme::yellow(),
                format!(
                    "{} {} {}",
                    text.wishes_exported,
                    text.wishes_left_out,
                    count(n)
                ),
            ),
            Outcome::Failed(problem) => (
                theme::red(),
                match problem {
                    Problem::NoGame => text.wishes_no_game.into(),
                    Problem::NoLink => text.wishes_no_link.into(),
                    Problem::Expired => text.wishes_expired.into(),
                    Problem::Offline => text.wishes_offline.into(),
                    Problem::TooFast => text.wishes_too_fast.into(),
                    Problem::Empty => text.wishes_none.into(),
                    Problem::Refused(None) => text.wishes_refused.into(),
                    Problem::Refused(Some(code)) => format!("{} ({code})", text.wishes_refused),
                },
            ),
            Outcome::Unreadable => (theme::red(), text.wishes_unreadable.into()),
            Outcome::NotSaved => (theme::red(), text.wishes_not_saved.into()),
        };
        Some(
            div()
                .flex_shrink_0()
                .px_6()
                .pt_3()
                .text_color(color)
                .child(message),
        )
    }

    fn wishes_summary(&self, pulls: &Pulls) -> impl IntoElement {
        let text = self.text();
        let of = |count: u32, most: Option<u32>| {
            most.map_or(count.to_string(), |most| format!("{count} / {most}"))
        };
        let pity = self.banner.hard_pity();
        let figure = |label, value: String| {
            v_flex()
                .flex_shrink_0()
                .child(small(label))
                .child(big(value))
        };
        h_flex()
            .flex_shrink_0()
            .px_6()
            .pt(px(22.))
            .pb(px(16.))
            .gap(px(40.))
            .child(figure(text.since_five, of(pulls.since_five, pity)))
            .child(figure(
                text.since_four,
                of(pulls.since_four, pity.map(|_| 10)),
            ))
            .child(figure(
                text.average_pity,
                pulls
                    .average()
                    .map_or("–".into(), |average| text.decimal(average)),
            ))
            .child(figure("5★", text.number(pulls.count(5) as f64)))
            .child(figure("4★", text.number(pulls.count(4) as f64)))
            .child(figure(text.total, text.number(pulls.all.len() as f64)))
    }

    fn wishes_list(&self, pulls: &Pulls, cx: &mut Context<Self>) -> AnyElement {
        let search = self.query(cx);
        let mut list = Vec::new();
        for pull in pulls.all.iter().rev() {
            let wish = pull.wish;
            if wish.stars < self.least_stars {
                continue;
            }
            let name = match (wish.item, wish.name.as_str()) {
                (0, "") => self.text().unknown_item.to_owned(),
                (0, name) => name.to_owned(),
                (item, _) => self.names.item(item),
            };
            if search.is_empty() || name.to_lowercase().contains(&search) {
                let time = wish.time.format("%d/%m/%Y %H:%M").to_string();
                list.push((wish.item, name, wish.stars, pull.pity, time));
            }
        }
        if list.is_empty() {
            return div()
                .px_6()
                .text_color(theme::muted())
                .child(self.text().nothing_here)
                .into_any_element();
        }
        let count = list.len();
        let pity = self.banner.hard_pity();
        let rows = move |range: Range<usize>, _: &mut Window, _: &mut App| {
            let shown = range.filter_map(|i| list.get(i));
            shown
                .map(|(item, name, stars, taken, time)| {
                    let color = star_color(*stars);
                    let hard = if *stars == 5 { pity } else { Some(10) };
                    let ratio = *taken as f32 / hard.unwrap_or(90) as f32;
                    h_flex()
                        .h(px(ROW))
                        .w_full()
                        .px_6()
                        .gap_4()
                        .hover(|style| style.bg(theme::hover()))
                        .child(item_picture(*item))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color)
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .w(px(40.))
                                .flex_shrink_0()
                                .text_color(color)
                                .child(format!("{stars}★")),
                        )
                        .child(
                            cell(60.)
                                .when(*stars > 3, |this| this.child(taken.to_string()))
                                .text_color(if *stars == 5 {
                                    pity_color(ratio)
                                } else {
                                    theme::muted()
                                }),
                        )
                        .child(
                            cell(130.)
                                .text_size(px(12.))
                                .text_color(theme::muted())
                                .child(time.clone()),
                        )
                })
                .collect::<Vec<_>>()
        };
        self.long_list("wishes", count, rows)
    }
}

fn is_reading(model: &Model) -> bool {
    matches!(model.wish_outcome, Outcome::Reading(_))
}

fn star_color(stars: u8) -> Hsla {
    match stars {
        5 => theme::yellow(),
        4 => theme::accent(),
        _ => theme::muted(),
    }
}

fn pity_color(ratio: f32) -> Hsla {
    if ratio >= SOFT_PITY {
        theme::orange()
    } else {
        theme::green()
    }
}

fn item_picture(item: u64) -> AnyElement {
    if wishes::is_character(item) {
        return portrait(item, 32.).into_any_element();
    }
    div()
        .size(px(32.))
        .flex_shrink_0()
        .when(item != 0, |this| {
            this.child(picture("weapons", item).size(px(32.)))
        })
        .into_any_element()
}
