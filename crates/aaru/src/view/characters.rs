//! Characters page: list on the left, details on the right.

mod list;
mod sheet;

pub(super) use self::list::{character_row, list_title};
pub(super) use self::sheet::{heading, tint, trial_tag};
use super::*;

pub(super) const MARGIN: f32 = 32.;

/// Below this, the gear wraps onto two rows.
const WIDE_WINDOW: f32 = 1380.;

pub(super) const AFFINITIES: [Affinity; 7] = [
    Affinity::Pyro,
    Affinity::Hydro,
    Affinity::Anemo,
    Affinity::Electro,
    Affinity::Dendro,
    Affinity::Cryo,
    Affinity::Geo,
];

/// What the Characters page shows.
#[derive(Default)]
pub(super) struct CharacterView {
    /// Displayed character; otherwise the first in the list.
    pub(super) shown: Option<u64>,
    /// The one lent by the game, and not the player's own.
    pub(super) lent: bool,
    /// What the site says of the characters shown so far.
    pub(super) sheets: RefCell<Sheets>,
    /// Talent or constellation described.
    pub(super) talent: usize,
    /// Only this element.
    pub(super) affinity: Option<Affinity>,
}

impl Stats {
    pub(super) fn characters(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if model.roster.characters.is_empty() && self.upcoming(model).next().is_none() {
            return self.nothing_yet(IconName::Users, self.text().characters.empty);
        }
        let list = self.sorted(model, self.character_view.affinity, cx);
        let selected = self
            .character_view
            .shown
            .and_then(|id| match self.character_view.lent {
                true => model.roster.played(id),
                false => model.roster.character(id),
            })
            .or(list.first().copied());
        let upcoming = self.upcoming_sheet(model, cx);
        let selected = selected.filter(|_| upcoming.is_none());
        let wide = inner_size(window).width >= px(WIDE_WINDOW);
        h_flex()
            .size_full()
            .items_start()
            .child(self.list(model, &list, selected, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(upcoming)
                    .children(selected.map(|c| self.sheet(model, c, wide, cx))),
            )
            .into_any_element()
    }

    /// Changes the character on display, the first in the list by default.
    pub(super) fn select(&mut self, character: Option<u64>, cx: &mut Context<Self>) {
        self.pick(character, false, cx);
    }

    fn pick(&mut self, character: Option<u64>, lent: bool, cx: &mut Context<Self>) {
        if (self.character_view.shown, self.character_view.lent) != (character, lent) {
            self.character_view.shown = character;
            self.character_view.lent = lent;
            self.character_view.talent = 0;
            self.change_sheet();
        }
        cx.notify();
    }

    /// Opens the page of the character being played: the lent one, if there is one.
    pub(super) fn open_played(&mut self, avatar: u64, window: &mut Window, cx: &mut Context<Self>) {
        let played = self.engine.model().roster.played(avatar).map(|c| c.lent);
        self.character_view.shown = Some(avatar);
        self.character_view.lent = played == Some(true);
        self.go(Page::Characters, window, cx);
    }
}
