//! Characters that no wish gave.

use aaru_core::lang::Lang;
use aaru_core::wishes;
use aaru_core::wishes::gifts::{Copies, Gift, Source};

use chrono::NaiveDate;

use super::Text;

pub struct Gifts {
    pub title: &'static str,
    /// Above the list: what it holds, and why Aaru does not decide.
    pub about: &'static str,
    pub to_tell: &'static str,
    pub told: &'static str,
    pub nothing_left: &'static str,
    pub question: &'static str,
    pub how_many: &'static str,
    pub note: &'static str,
    pub add: &'static str,
    pub edit: &'static str,
    pub keep: &'static str,
    pub remove: &'static str,
    pub event: &'static str,
    pub shop: &'static str,
    pub quest: &'static str,
    pub old_wish: &'static str,
    pub other: &'static str,
}

pub(super) static ENGLISH: Gifts = Gifts {
    title: "Not from a wish",
    about: "Characters and constellations that no wish in your history explains. The game only keeps a year of wishes, so Aaru cannot tell an older gift from an old wish: click one to say where it came from. What you receive while Aaru is open fills itself in.",
    to_tell: "To fill in",
    told: "Filled in",
    nothing_left: "Every copy is explained.",
    question: "Source",
    how_many: "How many copies?",
    note: "Name of the event, date… (optional)",
    add: "Add",
    edit: "Change",
    keep: "Save",
    remove: "Remove",
    event: "Event",
    shop: "Paimon's Bargains",
    quest: "Quest or gift",
    old_wish: "Old wish",
    other: "Other",
};

pub(super) static FRENCH: Gifts = Gifts {
    title: "Obtenus sans vœu",
    about: "Les personnages et constellations qu'aucun vœu de ton historique n'explique. Le jeu ne garde qu'un an de vœux, donc Aaru ne peut pas distinguer un ancien cadeau d'un vieux vœu : clique sur un personnage pour dire d'où il vient. Ce que tu reçois pendant qu'Aaru est ouvert se remplit tout seul.",
    to_tell: "À préciser",
    told: "Précisés",
    nothing_left: "Tous les exemplaires sont expliqués.",
    question: "Origine",
    how_many: "Combien d'exemplaires ?",
    note: "Nom de l'événement, date… (facultatif)",
    add: "Ajouter",
    edit: "Modifier",
    keep: "Enregistrer",
    remove: "Retirer",
    event: "Événement",
    shop: "Boutique de Paimon",
    quest: "Quête ou cadeau",
    old_wish: "Ancien vœu",
    other: "Autre",
};

impl Text {
    pub fn gift_source(&self, source: Source) -> &'static str {
        match source {
            Source::Event => self.gifts.event,
            Source::Shop => self.gifts.shop,
            Source::Quest => self.gifts.quest,
            Source::OldWish => self.gifts.old_wish,
            Source::Other => self.gifts.other,
        }
    }

    /// "Event · Lantern Rite · 02/01/2027 ×2".
    pub fn gift(&self, gift: &Gift, timezone: i32) -> String {
        let mut words = self.gift_source(gift.source).to_owned();
        if !gift.note.is_empty() {
            words = format!("{words} · {}", gift.note);
        }
        if let Some(time) = gift.at.and_then(|at| wishes::server_time(at, timezone)) {
            words = format!("{words} · {}", time.format("%d/%m/%Y"));
        }
        if gift.copies > 1 {
            words = format!("{words} ×{}", gift.copies);
        }
        words
    }

    pub fn copies(&self, copies: &Copies) -> String {
        let owned = copies.owned;
        let wished = match (self.lang, copies.wished) {
            (Lang::English, 0) => "none".into(),
            (Lang::French, 0) => "aucun".into(),
            (_, wished) => wished.to_string(),
        };
        let words = match (self.lang, owned) {
            (Lang::English, 1) => format!("1 copy, {wished} from wishes"),
            (Lang::English, _) => format!("{owned} copies, {wished} from wishes"),
            (Lang::French, 1) => format!("1 exemplaire, {wished} par vœu"),
            (Lang::French, _) => format!("{owned} exemplaires, {wished} par vœu"),
        };
        match copies.since {
            Some(since) => format!("{words} · {}", self.obtained(since)),
            None => words,
        }
    }

    pub fn obtained(&self, day: NaiveDate) -> String {
        let day = day.format("%d/%m/%Y");
        match self.lang {
            Lang::English => format!("Obtained {day}"),
            Lang::French => format!("Obtenu le {day}"),
        }
    }

    pub fn copies_to_tell(&self, left: u32) -> String {
        match self.lang {
            Lang::English => format!("{left} to fill in"),
            Lang::French => format!("{left} à préciser"),
        }
    }
}
