//! On the overview, what is about to be lost: what the game forgets for lack of having been
//! read, and the details of old fights.

use aaru_core::wishes::ledger::Coin;
use aaru_core::wishes::wish_log::Problem;

use crate::wishes;

use super::*;

const DAY: i64 = 24 * 3600 * 1000;
/// How long before the first loss.
const WARNING: i64 = 30 * DAY;
/// The same for the fights, a quarter of the time they are kept at most.
const FIGHTS_WARNING: i64 = 7 * DAY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reminder {
    Currencies,
    Wishes,
}

impl Reminder {
    /// How long the game keeps it: a year for the wishes since version 4.5
    /// (genshin.hoyoverse.com/en/news/detail/122817).
    fn kept(self) -> i64 {
        match self {
            Self::Currencies => 180 * DAY,
            Self::Wishes => 365 * DAY,
        }
    }

    /// When what followed the last reading starts to be forgotten, if that is soon or past.
    /// All in Unix milliseconds.
    fn due(self, read_at: Option<i64>, now: i64) -> Option<i64> {
        let lost = read_at? + self.kept();
        (now >= lost - WARNING).then_some(lost)
    }
}

/// How long before the first fight goes.
fn fights_warning(days: u32) -> i64 {
    FIGHTS_WARNING.min(i64::from(days) * DAY / 4)
}

impl Stats {
    /// Nothing for who never read these histories.
    pub(super) fn reminders(&self, model: &Model, cx: &mut Context<Self>) -> Option<Div> {
        let now = Local::now().timestamp_millis();
        // Without the switch, opening Feedback would change nothing.
        let read_at = model.ledger.read_at.filter(|_| self.settings.read_pages);
        let reading = model.is_reading_ledger();
        let currencies = Reminder::Currencies.due(read_at.filter(|_| !reading), now);
        // Read, but with no wish left there.
        let up_to_date = matches!(
            model.wish_outcome,
            wishes::Outcome::Reading(_) | wishes::Outcome::Failed(Problem::Empty)
        );
        let read_at = model.wishes.last_read().filter(|_| !up_to_date);
        let wishes = Reminder::Wishes.due(read_at, now);
        let due = [
            (Reminder::Currencies, currencies),
            (Reminder::Wishes, wishes),
        ];
        let rows = due.into_iter().filter_map(|(reminder, lost)| {
            let day = day_of(lost?)?;
            let late = lost? <= now;
            Some(self.reminder(reminder, day, late, cx).into_any_element())
        });
        let mut rows: Vec<_> = rows.collect();
        rows.extend(self.expiring_fights(model, now, cx));
        (!rows.is_empty()).then(|| {
            v_flex()
                .flex_shrink_0()
                .mb(px(18.))
                .gap(px(2.))
                .children(rows)
        })
    }

    /// Closed, it stays so until another length is chosen: who plays every day would
    /// always have it.
    fn expiring_fights(
        &self,
        model: &Model,
        now: i64,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let days = self.settings.keep_fights;
        if self.settings.closed_expiry == Some(days) {
            return None;
        }
        let (count, first) = model.expiring(days, now + fights_warning(days))?;
        let lost = first + i64::from(days) * DAY;
        let text = self.text();
        let row = h_flex()
            .py(px(2.))
            .gap(px(8.))
            .text_size(px(12.5))
            .child(clock())
            .child(div().flex_shrink_0().child(text.expiring_fights(count)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::muted())
                    .child(text.expiring_fights_detail(day_of(lost)?, lost <= now)),
            )
            .child(
                Button::new("keep-fights-longer")
                    .framed()
                    .flex_shrink_0()
                    .label(text.keep_fights_longer())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_settings(Tab::Fights, window, cx);
                    })),
            )
            .child(
                Button::new("close-expiry")
                    .quiet()
                    .flex_shrink_0()
                    .icon(Icon::new(IconName::X))
                    .tooltip(text.close)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.closed_expiry = Some(days);
                        this.save();
                        cx.notify();
                    })),
            );
        Some(row.into_any_element())
    }

    fn reminder(
        &self,
        reminder: Reminder,
        day: NaiveDate,
        late: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let title = text.reminder(reminder);
        press(("reminder", reminder as u64), title)
            .role(Role::Link)
            .mx(px(-8.))
            .px(px(8.))
            .py(px(5.))
            .gap(px(8.))
            .rounded(px(6.))
            .text_size(px(12.5))
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, window, cx| match reminder {
                Reminder::Currencies => {
                    this.go(Page::Inventory, window, cx);
                    this.open_coin(Some(Coin::Primogem), window, cx);
                }
                Reminder::Wishes => this.go(Page::Wishes, window, cx),
            }))
            .child(clock())
            .child(div().flex_shrink_0().child(title))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::muted())
                    .child(text.reminder_detail(reminder, day, late)),
            )
    }
}

fn clock() -> Icon {
    Icon::new(IconName::Clock)
        .size(px(14.))
        .flex_shrink_0()
        .text_color(theme::orange())
}

#[cfg(test)]
mod tests {
    use super::{DAY, Reminder, fights_warning};

    #[test]
    fn a_short_time_does_not_warn_of_every_fight() {
        assert_eq!(fights_warning(90), 7 * DAY);
        assert!(fights_warning(7) < 2 * DAY);
    }

    #[test]
    fn warns_a_month_before_the_first_loss() {
        let due = |reminder: Reminder, days| reminder.due(Some(0), days * DAY);
        assert_eq!(due(Reminder::Currencies, 149), None);
        assert_eq!(due(Reminder::Currencies, 150), Some(180 * DAY));
        assert_eq!(due(Reminder::Currencies, 400), Some(180 * DAY));
        assert_eq!(due(Reminder::Wishes, 334), None);
        assert_eq!(due(Reminder::Wishes, 335), Some(365 * DAY));
        // Never read.
        assert_eq!(Reminder::Wishes.due(None, 400 * DAY), None);
    }
}
