//! The section of the settings with the times the game was played.

use aaru_core::account::sessions::Played;
use chrono::{Duration, NaiveDate};

use super::settings::setting;
use super::*;

/// More come with a click: a page lays out all it holds.
const SHOWN: usize = 40;

#[derive(Default)]
pub(super) struct SessionsView {
    more: usize,
    /// Waiting for a confirmation.
    erasing: bool,
    failed: bool,
}

fn day(unix: i64) -> NaiveDate {
    day_of(unix * 1000).unwrap_or_default()
}

/// The time played in sessions that started on the last days, today included.
fn total(list: &[Played], since: NaiveDate) -> i64 {
    let recent = list.iter().filter(|played| day(played.from) >= since);
    recent.map(Played::seconds).sum()
}

/// How many of these, in order, are within a session.
fn within(times: &[i64], played: &Played) -> usize {
    let before = |end: i64| times.partition_point(|at| *at < end);
    before((played.to + 1) * 1000).saturating_sub(before(played.from * 1000))
}

impl Stats {
    pub(super) fn sessions(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let list = model.sessions.list();
        let switch = Toggle::new("sessions")
            .checked(self.settings.sessions)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.sessions = *on;
                this.engine.model().keeps_sessions = *on;
                this.save();
                cx.notify();
            }));
        let page = v_flex()
            .gap_6()
            .child(switch.row(text.sessions.keep, Some(text.sessions.keep_detail)));
        if list.is_empty() {
            return page.child(small(text.sessions.none));
        }

        let today = Local::now().date_naive();
        let last = |days: i64| total(list, today - Duration::days(days - 1));
        let all = list.iter().map(Played::seconds).sum();
        let [week, month, ever] = text.sessions.periods;
        let figure = |label, seconds| {
            let value = big(text.long_duration(seconds));
            v_flex().child(small(label)).child(value)
        };
        let figures = h_flex()
            .gap_12()
            .child(figure(week, last(7)))
            .child(figure(month, last(30)))
            .child(figure(ever, all));

        let shown = SHOWN * (self.sessions_view.more + 1);
        let live = (model.linked() && self.settings.sessions).then(|| list.len() - 1);
        let mut fights: Vec<i64> = model.recent().map(|fight| fight.at).collect();
        fights.sort_unstable();
        let mut days = Vec::new();
        let numbered = list.iter().enumerate().rev().take(shown);
        let numbered: Vec<_> = numbered.collect();
        for group in numbered.chunk_by(|a, b| day(a.1.from) == day(b.1.from)) {
            let date = day(group[0].1.from);
            // The oldest day shown may have others further down.
            let played = list.iter().filter(|played| day(played.from) == date);
            let heading = h_flex()
                .justify_between()
                .pb(px(6.))
                .border_b_1()
                .border_color(theme::border())
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(text.long_day(date, today)),
                )
                .child(
                    div()
                        .text_color(theme::muted())
                        .child(text.long_duration(played.map(Played::seconds).sum())),
                );
            let rows = group.iter().map(|(index, played)| {
                let fights = within(&fights, played);
                self.session_row(played, live == Some(*index), fights)
            });
            days.push(v_flex().child(heading).children(rows));
        }
        let more = (list.len() > shown).then(|| {
            let more = Button::new("more-sessions")
                .framed()
                .label(text.sessions.more);
            h_flex().child(more.on_click(cx.listener(|this, _, _, cx| {
                this.sessions_view.more += 1;
                cx.notify();
            })))
        });
        page.child(figures)
            .child(v_flex().gap(px(18.)).children(days))
            .children(more)
            .child(self.erase_sessions(cx))
    }

    fn session_row(&self, played: &Played, live: bool, fights: usize) -> impl IntoElement + use<> {
        let text = self.text();
        let time = |unix: i64| clock(unix * 1000, "%H:%M");
        let end = if live {
            h_flex()
                .gap(px(6.))
                .text_color(theme::accent())
                .child(div().size(px(6.)).rounded_full().bg(theme::accent()))
                .child(text.sessions.live)
        } else {
            div().child(time(played.to))
        };
        h_flex()
            .h(px(34.))
            .text_color(theme::secondary())
            .child(
                h_flex()
                    .w(px(200.))
                    .gap_1()
                    .child(time(played.from))
                    .child(div().text_color(theme::muted()).child("–"))
                    .child(end),
            )
            .children((fights > 0).then(|| small_text(text.fight_count(fights))))
            .child(div().flex_1())
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text())
                    .child(text.long_duration(played.seconds())),
            )
    }

    fn erase_sessions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let view = &self.sessions_view;
        let buttons = if view.erasing {
            // Not under the mouse, for a double click to change nothing.
            let erase = Button::new("erase-sessions-now")
                .risky()
                .label(text.map.erase_now);
            let keep = Button::new("keep-sessions")
                .framed()
                .label(text.tools.cancel);
            h_flex()
                .gap_2()
                .child(erase.on_click(cx.listener(|this, _, _, cx| {
                    let erased = this.engine.model().erase_sessions();
                    this.sessions_view = SessionsView {
                        failed: erased.is_err(),
                        ..SessionsView::default()
                    };
                    cx.notify();
                })))
                .child(keep.on_click(cx.listener(|this, _, _, cx| {
                    this.sessions_view.erasing = false;
                    cx.notify();
                })))
        } else {
            let ask = Button::new("erase-sessions")
                .framed()
                .icon(Icon::new(IconName::Trash))
                .label(text.map.erase);
            h_flex().child(ask.on_click(cx.listener(|this, _, _, cx| {
                this.sessions_view.erasing = true;
                cx.notify();
            })))
        };
        let detail = if view.failed {
            text.map.not_erased
        } else {
            text.sessions.erase_detail
        };
        setting(text.sessions.erase, Some(detail), buttons)
    }
}

#[cfg(test)]
mod tests {
    use super::{Played, within};

    #[test]
    fn fights_belong_to_the_session_they_started_in() {
        let played = Played {
            from: 100,
            to: 200,
            away: 0,
        };
        assert_eq!(
            within(&[99_999, 100_000, 150_000, 200_900, 201_000], &played),
            3
        );
        assert_eq!(within(&[], &played), 0);
    }
}
