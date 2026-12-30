//! What the game is about to forget.

use aaru_core::lang::Lang;
use chrono::NaiveDate;

use crate::view::Reminder;

use super::Text;

impl Text {
    pub fn reminder(&self, reminder: Reminder) -> &'static str {
        match (self.lang, reminder) {
            (Lang::English, Reminder::Currencies) => "Your primogem history is getting old",
            (Lang::French, Reminder::Currencies) => "Ton historique de primo-gemmes date",
            (Lang::English, Reminder::Wishes) => "Your wish history is getting old",
            (Lang::French, Reminder::Wishes) => "Ton historique de vœux date",
        }
    }

    /// `day` is when the game starts to forget what Aaru did not read, `late` once it is past.
    pub fn reminder_detail(&self, reminder: Reminder, day: NaiveDate, late: bool) -> String {
        let day = self.date(day);
        let place = match (self.lang, reminder) {
            (Lang::English, Reminder::Currencies) => "Feedback",
            (Lang::French, Reminder::Currencies) => "Feedback",
            (Lang::English, Reminder::Wishes) => "the wish history",
            (Lang::French, Reminder::Wishes) => "l'historique des vœux",
        };
        match (self.lang, late) {
            (Lang::English, false) => format!("Open {place} in game before {day} to lose nothing."),
            (Lang::French, false) => {
                format!("Ouvre {place} en jeu avant le {day} pour ne rien perdre.")
            }
            (Lang::English, true) => format!(
                "The game has been forgetting it since {day}. Open {place} to keep the rest."
            ),
            (Lang::French, true) => {
                format!("Le jeu en oublie depuis le {day}. Ouvre {place} pour garder le reste.")
            }
        }
    }
}
