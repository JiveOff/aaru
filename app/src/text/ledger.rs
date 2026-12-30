//! What the player earned and spent.

use aaru_core::lang::Lang;
use aaru_core::ledger::Coin;

use super::Text;

pub struct Ledger {
    pub history: &'static str,
    pub month: &'static str,
    pub half_year: &'static str,
    pub all: &'static str,
    pub search: &'static str,
    pub gained: &'static str,
    pub spent: &'static str,
    pub gained_a_day: &'static str,
    pub spent_a_day: &'static str,
    pub in_wishes: &'static str,
    pub by_week: &'static str,
    pub sources: &'static str,
    pub uses: &'static str,
    pub lines: &'static str,
    pub open_feedback: &'static str,
    pub how: &'static str,
    pub turned_off: &'static str,
    pub open_again: &'static str,
    /// The lines are in the language of before.
    pub translate: &'static str,
    /// Before the number of lines.
    pub reading: &'static str,
    pub go_on: &'static str,
    pub expired: &'static str,
    pub not_saved: &'static str,
}

pub(super) static ENGLISH: Ledger = Ledger {
    history: "History",
    month: "30 days",
    half_year: "6 months",
    all: "Everything",
    search: "Search the lines",
    gained: "Gained",
    spent: "Spent",
    gained_a_day: "Gained a day",
    spent_a_day: "Spent a day",
    in_wishes: "Gained, in wishes",
    by_week: "By week",
    sources: "Where it comes from",
    uses: "Where it goes",
    lines: "Line by line",
    open_feedback: "Open Feedback in game",
    how: "Paimon menu, then Feedback. Aaru asks HoYoverse for your last six months, then forgets the key that allows it.",
    turned_off: "First turn on the reading of your history in the settings, under Third-party services.",
    open_again: "Open Feedback again to update",
    translate: "Open Feedback again to have it in English",
    reading: "Lines read:",
    go_on: "You can close Feedback and keep playing.",
    expired: "The game's key no longer works. Open Feedback again.",
    not_saved: "The history could not be saved.",
};

pub(super) static FRENCH: Ledger = Ledger {
    history: "Historique",
    month: "30 jours",
    half_year: "6 mois",
    all: "Tout",
    search: "Chercher une ligne",
    gained: "Gagné",
    spent: "Dépensé",
    gained_a_day: "Gagné par jour",
    spent_a_day: "Dépensé par jour",
    in_wishes: "Gagné, en vœux",
    by_week: "Par semaine",
    sources: "D'où ça vient",
    uses: "Où ça part",
    lines: "Ligne par ligne",
    open_feedback: "Ouvre Feedback en jeu",
    how: "Menu Paimon, puis Feedback. Aaru demande tes six derniers mois à HoYoverse, puis oublie la clé qui le permet.",
    turned_off: "Active d'abord la lecture de ton historique dans les réglages, dans Services tiers.",
    open_again: "Rouvre Feedback pour actualiser",
    translate: "Rouvre Feedback pour l'avoir en français",
    reading: "Lignes lues :",
    go_on: "Tu peux fermer Feedback et continuer à jouer.",
    expired: "La clé du jeu ne marche plus. Rouvre Feedback.",
    not_saved: "Impossible d'enregistrer l'historique.",
};

impl Text {
    pub fn coin(&self, coin: Coin) -> &'static str {
        let (english, french) = match coin {
            Coin::Primogem => ("Primogems", "Primo-gemmes"),
            Coin::Crystal => ("Genesis Crystals", "Cristaux primaires"),
            Coin::Resin => ("Resin", "Résine"),
        };
        match self.lang {
            Lang::English => english,
            Lang::French => french,
        }
    }

    /// Short, from 0 for January.
    pub fn month(&self, month: u32) -> &'static str {
        let names = match self.lang {
            Lang::English => [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ],
            Lang::French => [
                "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.",
                "nov.", "déc.",
            ],
        };
        names[month as usize % 12]
    }
}
