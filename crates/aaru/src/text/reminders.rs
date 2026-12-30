//! What is about to be lost.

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

    pub fn expiring_fights(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, 1) => "1 fight expires soon".into(),
            (Lang::French, 1) => "1 combat expire bientôt".into(),
            (Lang::English, _) => format!("{count} fights expire soon"),
            (Lang::French, _) => format!("{count} combats expirent bientôt"),
        }
    }

    /// `late`: they only wait for Aaru to start again.
    pub fn expiring_fights_detail(&self, day: NaiveDate, late: bool) -> String {
        let day = self.date(day);
        match (self.lang, late) {
            (Lang::English, false) => {
                format!("Their details go from {day}, the totals stay.")
            }
            (Lang::French, false) => {
                format!("Leur détail disparaît à partir du {day}, les totaux restent.")
            }
            (Lang::English, true) => {
                "Their details go the next time Aaru starts, the totals stay.".into()
            }
            (Lang::French, true) => {
                "Leur détail disparaît au prochain lancement d'Aaru, les totaux restent.".into()
            }
        }
    }

    pub fn keep_fights_longer(&self) -> &'static str {
        match self.lang {
            Lang::English => "Change how long",
            Lang::French => "Changer la durée",
        }
    }
}
