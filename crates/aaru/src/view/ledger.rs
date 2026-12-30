//! What the player earned and spent, in the Inventory page: by week, by source, line by line.

use aaru_core::account::materials;
use aaru_core::wishes::ledger::{self, Coin, Totals, Week};
use aaru_core::wishes::ledger_files;
use aaru_core::wishes::wish_log::Problem;
use chrono::{DateTime, Datelike, Days, NaiveDateTime, TimeDelta, Utc};

use gpui_kit::component::Disableable as _;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use crate::ledger::Outcome;

use super::sweep::{sweep, swept_line};
use super::*;

/// Of the button that exports, which tells how it went.
const SAVE: &str = "save-ledger";
const ROW: f32 = 34.;
/// Height of the bars, both ways together.
const CHART: f32 = 130.;
/// Weeks on the chart, unless everything is asked for: six months.
const WEEKS: usize = 26;
const WISH: i64 = 160;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Period {
    #[default]
    Month,
    HalfYear,
    All,
}

impl Period {
    const ALL: [Self; 3] = [Self::Month, Self::HalfYear, Self::All];

    fn days(self) -> Option<u64> {
        match self {
            Self::Month => Some(30),
            Self::HalfYear => Some(180),
            Self::All => None,
        }
    }
}

pub(super) fn file_name() -> String {
    format!("aaru-history-{}.csv", Local::now().format("%Y-%m-%d"))
}

fn picture_of(coin: Coin) -> u64 {
    match coin {
        Coin::Primogem => materials::PRIMOGEM,
        Coin::Crystal => materials::GENESIS_CRYSTAL,
        Coin::Resin => materials::RESIN,
    }
}

impl Stats {
    /// Rows of the left column of the inventory.
    pub(super) fn coin_rows(&self, model: &Model, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        let rows = Coin::ALL.map(|coin| {
            let active = self.coin == Some(coin);
            let name = text.coin(coin);
            let count = model.roster.currency(picture_of(coin));
            menu_row(
                name,
                name,
                picture("materials", picture_of(coin)).size(px(18.)),
                active,
            )
            .child(div().flex_1().min_w_0().truncate().child(name))
            .children(count.map(|count| small_text(text.number(count as f64))))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.shelf = None;
                this.open_coin((!active).then_some(coin), window, cx);
                this.change_blocks();
                this.filtered(cx);
            }))
            .into_any_element()
        });
        let title = small(text.ledger.history).px_2().pt_3().pb_1();
        std::iter::once(title.into_any_element())
            .chain(rows)
            .collect()
    }

    /// `None` goes back to the bag. The search is not for the same things there.
    pub(super) fn open_coin(
        &mut self,
        coin: Option<Coin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = self.coin.is_some() == coin.is_some();
        self.coin = coin;
        if !same {
            self.reset_search(window, cx);
        }
    }

    pub(super) fn ledger(&self, coin: Coin, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let known = &model.ledger;
        if known.is_empty() {
            return v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    page_header(self.text().coin(coin).into())
                        .child(div().flex_1())
                        .child(self.ledger_transfer(model, cx)),
                )
                .child(self.no_ledger(model))
                .into_any_element();
        }
        let now = Utc::now().naive_utc() + TimeDelta::hours(known.timezone.into());
        let from = self.period.days().and_then(|days| {
            let day = now.date().checked_sub_days(Days::new(days - 1))?;
            day.and_hms_opt(0, 0, 0)
        });
        let lines = known.since(coin, from);
        let totals = ledger::totals(lines);
        let start = from.max(known.lines(coin).first().map(|line| line.time));
        // What came after the last reading is not known.
        let read = known.read_at.and_then(DateTime::from_timestamp_millis);
        let zone = TimeDelta::hours(known.timezone.into());
        let end = read.map_or(now, |at| at.naive_utc() + zone);
        // A reading cut short may have brought some of the currencies.
        let newest = known.lines(coin).last().map(|line| line.time);
        let end = newest.map_or(end, |newest| newest.max(end)).date();
        let start = start.map_or(end, |start| start.date()).min(end);
        let days = (end - start).num_days() + 1;
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.ledger_header(coin, model, cx))
            .child(
                small_text(self.text().span(start, end))
                    .flex_shrink_0()
                    .px_6()
                    .pt(px(16.)),
            )
            .child(self.ledger_figures(coin, &totals, days))
            .child(self.ledger_chart(&known.weeks(coin), from))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .px_6()
                    .gap(px(36.))
                    .child(self.ledger_sources(coin, &totals))
                    .child(self.ledger_lines(coin, model, from, now, cx)),
            )
            .into_any_element()
    }

    fn ledger_transfer(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let stats = cx.entity();
        let (icon, label) = self.save_state(SAVE, text.wishes.transfer);
        let icon = if label == text.wishes.transfer {
            IconName::ArrowDownUp
        } else {
            icon
        };
        let empty = model.ledger.is_empty();
        Button::new("ledger-transfer")
            .quiet()
            .icon(Icon::new(icon))
            .label(label)
            .dropdown_caret(true)
            .disabled(model.is_reading_ledger())
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let (import, export) = (stats.clone(), stats.clone());
                menu.item(
                    PopupMenuItem::new(text.wishes.import)
                        .icon(Icon::new(IconName::Download))
                        .on_click(move |_, _, cx| import.update(cx, Self::import_ledger)),
                )
                .item(
                    PopupMenuItem::new(text.ledger.export)
                        .icon(Icon::new(IconName::Upload))
                        .disabled(empty)
                        .on_click(move |_, _, cx| export.update(cx, Self::export_ledger)),
                )
            })
    }

    fn export_ledger(&mut self, cx: &mut Context<Self>) {
        let ledger = self.engine.model().ledger.clone();
        self.save_file(SAVE, &file_name(), Some(ledger_files::csv(&ledger)), cx);
    }

    fn import_ledger(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.background_executor()
            .spawn(async move {
                if let Ok(Ok(Some(paths))) = chosen.await
                    && let Some(path) = paths.first()
                {
                    engine.import_ledger(path);
                }
            })
            .detach();
    }

    fn no_ledger(&self, model: &Model) -> AnyElement {
        let text = &self.text().ledger;
        let how = if self.settings.read_pages {
            text.how
        } else {
            text.turned_off
        };
        match model.ledger_outcome {
            Outcome::Nothing | Outcome::Done => {
                self.nothing(IconName::Gem, text.open_feedback, how)
            }
            _ => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .children(self.ledger_state(model))
                .when(self.animated && model.is_reading_ledger(), |this| {
                    this.child(swept_line())
                })
                .child(
                    div()
                        .text_color(theme::muted())
                        .child(match model.ledger_outcome {
                            Outcome::Reading(_) => text.go_on,
                            _ => how,
                        }),
                )
                .into_any_element(),
        }
    }

    fn ledger_header(&self, coin: Coin, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let chips = Period::ALL.map(|period| {
            let label = match period {
                Period::Month => text.ledger.month,
                Period::HalfYear => text.ledger.half_year,
                Period::All => text.ledger.all,
            };
            chip(label, self.period == period).on_click(cx.listener(move |this, _, _, cx| {
                this.period = period;
                this.filtered(cx);
            }))
        });
        page_header(self.text().coin(coin).into())
            .children(chips)
            .child(div().flex_1())
            .children(self.ledger_state(model))
            .child(self.ledger_transfer(model, cx))
            .when(self.animated && model.is_reading_ledger(), |this| {
                this.relative().child(sweep())
            })
    }

    /// When a history was read, and how to read it `again`.
    pub(super) fn last_reading(&self, read_at: Option<i64>, again: &str) -> Option<String> {
        let text = self.text();
        let again = if self.settings.read_pages {
            again
        } else {
            text.ledger.off
        };
        let Some(at) = read_at else {
            return Some(again.to_owned());
        };
        let at = DateTime::from_timestamp_millis(at)?.with_timezone(&Local);
        let day = text.day(at.date_naive(), Local::now().date_naive());
        Some(format!("{day} {} · {again}", at.format("%H:%M")))
    }

    /// When it was read, or what is going on.
    fn ledger_state(&self, model: &Model) -> Option<Div> {
        let text = self.text();
        let (color, message) = match model.ledger_outcome {
            Outcome::Reading(count) => {
                let count = text.number(count as f64);
                (theme::yellow(), format!("{} {count}", text.ledger.reading))
            }
            Outcome::Failed(problem) => (theme::red(), text.ledger_problem(problem)),
            Outcome::NotSaved => (theme::red(), text.ledger.not_saved.into()),
            Outcome::Unreadable(why) => (theme::red(), text.unreadable_ledger(why)),
            Outcome::Added(0) => (theme::muted(), text.ledger.nothing_new.into()),
            Outcome::Added(count) => {
                let count = text.number(count as f64);
                (theme::green(), format!("{} {count}", text.ledger.added))
            }
            Outcome::Nothing | Outcome::Done => {
                let again = if model.ledger.translatable(self.settings.language) {
                    text.ledger.translate
                } else {
                    text.ledger.open_again
                };
                let state = self.last_reading(Some(model.ledger.read_at?), again)?;
                (theme::muted(), state)
            }
        };
        Some(small_text(message).text_color(color).truncate())
    }

    fn ledger_figures(&self, coin: Coin, totals: &Totals, days: i64) -> impl IntoElement {
        let text = self.text();
        let number = |n: i64| text.number(n as f64);
        let mean = match coin {
            Coin::Resin => totals.spent,
            _ => totals.gained,
        };
        let mut figures = vec![
            (text.ledger.gained, number(totals.gained), true),
            (text.ledger.spent, number(totals.spent), true),
            (
                match coin {
                    Coin::Resin => text.ledger.spent_a_day,
                    _ => text.ledger.gained_a_day,
                },
                number((mean + days / 2) / days),
                true,
            ),
        ];
        if coin == Coin::Primogem {
            let wishes = number(totals.gained / WISH);
            figures.push((text.ledger.in_wishes, wishes, false));
        }
        let figures = figures.into_iter().map(|(label, value, pictured)| {
            let picture = picture("materials", picture_of(coin)).size(px(22.));
            v_flex().child(small(label)).child(
                h_flex()
                    .gap(px(6.))
                    .when(pictured, |this| this.child(picture))
                    .child(big(value)),
            )
        });
        h_flex()
            .flex_shrink_0()
            .px_6()
            .pt(px(10.))
            .pb(px(16.))
            .gap(px(44.))
            .children(figures)
    }

    /// Above the line, what was gained; below, what was spent. Same scale.
    fn ledger_chart(&self, weeks: &[Week], from: Option<NaiveDateTime>) -> impl IntoElement {
        let text = self.text();
        let first = match self.period {
            Period::All => 0,
            _ => weeks.len().saturating_sub(WEEKS),
        };
        let weeks = &weeks[first..];
        let up = weeks.iter().map(|w| w.gained).max().unwrap_or(0);
        let down = weeks.iter().map(|w| w.spent).max().unwrap_or(0);
        let scale = CHART / (up + down).max(1) as f32;
        // Anything at all deserves to be seen.
        let height = |n: i64| {
            if n == 0 {
                0.
            } else {
                (n as f32 * scale).max(2.)
            }
        };
        let (mut month, mut year) = (None, None);
        // A label needs the room of several weeks.
        let every = weeks.len().div_ceil(WEEKS + WEEKS / 2).max(1) as u32;
        let columns = weeks.iter().map(|week| {
            let inside = from.is_none_or(|from| week.monday + Days::new(7) > from.date());
            let new = month.replace(week.monday.month()) != Some(week.monday.month());
            let named = new && week.monday.month0() % every == 0;
            let label = named.then(|| {
                let month = text.month(week.monday.month0());
                if year.replace(week.monday.year()) == Some(week.monday.year()) {
                    month.to_owned()
                } else {
                    format!("{month} {}", week.monday.year())
                }
            });
            let bar = |height: f32, color: Hsla| {
                div()
                    .w_full()
                    .h(px(height))
                    .rounded(px(2.))
                    .bg(color.opacity(if inside { 1. } else { 0.38 }))
            };
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    v_flex()
                        .h(px(up as f32 * scale + 2.))
                        .justify_end()
                        .child(bar(height(week.gained), theme::accent())),
                )
                .child(
                    v_flex()
                        .pt(px(3.))
                        .h(px(down as f32 * scale + 5.))
                        .child(bar(height(week.spent), theme::muted())),
                )
                .child(
                    div()
                        .h(px(18.))
                        .children(label.map(|label| small_text(label).whitespace_nowrap())),
                )
        });
        v_flex()
            .flex_shrink_0()
            .px_6()
            .pb(px(16.))
            .gap_2()
            .child(title(text.ledger.by_week))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(px(5.))
                    .children(columns),
            )
    }

    fn ledger_sources(&self, coin: Coin, totals: &Totals) -> impl IntoElement {
        let text = self.text();
        let (label, from, all) = match coin {
            Coin::Resin => (text.ledger.uses, &totals.uses, totals.spent),
            _ => (text.ledger.sources, &totals.sources, totals.gained),
        };
        let largest = from.first().map_or(1, |(_, n)| *n).max(1);
        let rows = from.iter().map(|(name, n)| {
            v_flex()
                .flex_shrink_0()
                .gap(px(6.))
                .py(px(6.))
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                        .child(text.number(*n as f64))
                        .child(
                            small_text(text.percent(*n as f64 / all.max(1) as f64))
                                .w(px(36.))
                                .text_right(),
                        ),
                )
                .child(h_flex().child(bar(*n as f32 / largest as f32, theme::accent())))
        });
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(title(label))
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .pr_3()
                        .children(rows)
                        .overflow_y_scrollbar(),
                ),
            )
    }

    fn ledger_lines(
        &self,
        coin: Coin,
        model: &Model,
        from: Option<NaiveDateTime>,
        now: NaiveDateTime,
        cx: &App,
    ) -> impl IntoElement {
        let text = self.text();
        let known = model.ledger.clone();
        let search = self.query(cx);
        let start = known.lines(coin).len() - known.since(coin, from).len();
        let lines = known.since(coin, from).iter().enumerate();
        let shown: Vec<usize> = lines
            .filter(|(_, line)| line.reason.to_lowercase().contains(&search))
            .map(|(i, _)| start + i)
            .rev()
            .collect();
        let count = shown.len();
        let rows = move |range: Range<usize>, _: &mut Window, _: &mut App| {
            let lines = known.lines(coin);
            let lines = shown[range].iter().map(|i| &lines[*i]);
            lines
                .map(|line| {
                    let day = match (now.date() - line.time.date()).num_days() {
                        0..=1 => text.day(line.time.date(), now.date()),
                        _ => line.time.format("%d/%m/%Y").to_string(),
                    };
                    let amount = text.number(line.amount.unsigned_abs() as f64);
                    let (sign, color) = match line.amount {
                        1.. => ("+", theme::green()),
                        _ => ("−", theme::secondary()),
                    };
                    h_flex()
                        .h(px(ROW))
                        .gap_3()
                        .pr_4()
                        .border_b_1()
                        .border_color(theme::border())
                        .child(
                            small_text(format!("{day} {}", line.time.format("%H:%M")))
                                .w(px(118.))
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(line.reason.clone()),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color)
                                .child(format!("{sign}{amount}")),
                        )
                })
                .collect()
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(title(text.ledger.lines))
            .child(self.long_list("ledger", count, rows))
    }
}

fn title(label: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .pb_1()
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

impl Text {
    fn ledger_problem(&self, problem: Problem) -> String {
        match problem {
            Problem::Expired | Problem::NoGame | Problem::NoLink => self.ledger.expired.into(),
            Problem::Offline => self.wishes.offline.into(),
            Problem::TooFast => self.wishes.too_fast.into(),
            Problem::Refused(Some(code)) => format!("{} ({code})", self.wishes.refused),
            Problem::Saved => self.ledger.not_saved.into(),
            Problem::Refused(None) | Problem::Empty => self.wishes.refused.into(),
        }
    }
}
