//! All fights: characters on the left, fights on the right, with filters.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};

use aaru_core::combat::Count;
use aaru_core::combat::history::Summary;

use super::listing::{Ends, ListingWindow};
use super::*;
use crate::listing::{Listing, Place};

const ROW: f32 = 40.;
/// Places in a team, so that the columns stay aligned.
const TEAM_WIDTH: f32 = 4. * 24. + 3. * 3.;
/// How long a deletion can be undone from the bottom of the window.
const UNDO_FOR: Duration = Duration::from_secs(10);

/// Which fights the page is about.
#[derive(Clone, Copy, Default, PartialEq)]
enum Shelf {
    #[default]
    Listed,
    /// By the settings, see `Listing`.
    Hidden,
    Deleted,
}

/// What the player chose on this page.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Filter {
    place: Option<Place>,
    /// All of them in the same team.
    characters: Vec<u64>,
    shelf: Shelf,
}

impl Filter {
    fn holds(&self, fight: &Summary) -> bool {
        let here = Place::of(fight.endgame);
        self.place.is_none_or(|place| place == here)
            && self.characters.iter().all(|id| fight.part(*id).is_some())
    }

    fn toggle(&mut self, character: u64) {
        match self.characters.iter().position(|id| *id == character) {
            Some(place) => {
                self.characters.remove(place);
            }
            None => self.characters.push(character),
        }
    }
}

/// What the page depends on.
#[derive(PartialEq)]
pub(super) struct FightsKey {
    version: u64,
    language: Lang,
    /// It changes how long some fights lasted.
    count: Count,
    listing: Listing,
    filter: Filter,
    search: String,
}

enum Row {
    Pinned,
    Day(NaiveDate),
    /// By the time of its first hit. `dated`: not under the heading of its day.
    Fight {
        at: i64,
        dated: bool,
    },
}

/// To choose what becomes of its fights.
pub(super) struct Foe {
    pub(super) name: String,
    /// Those that have this name.
    pub(super) ids: Vec<u64>,
    /// In how many fights.
    pub(super) fights: usize,
}

pub(super) struct FightsPage {
    /// Fights shown, those that the settings hide, and deleted ones that can be brought back.
    shown: usize,
    pub(super) hidden: usize,
    deleted: usize,
    /// Characters of the fights shown, most used first, and in how many fights.
    characters: Vec<(u64, usize)>,
    rows: Rc<[Row]>,
    /// The most often fought first.
    pub(super) foes: Vec<Foe>,
}

/// Filters of the page of all fights, and what they give.
#[derive(Default)]
pub(super) struct FightsView {
    pub(super) filter: Filter,
    /// That page as last worked out, and from what.
    pub(super) page: RefCell<Option<(FightsKey, Rc<FightsPage>)>>,
    /// The fight just deleted, and when.
    pub(super) deleted: Option<(i64, Instant)>,
    /// Of the lengths listed, once shown.
    pub(super) ends: OnceCell<Ends>,
    /// The window that chooses the fights listed, while it is open.
    pub(super) window: Option<ListingWindow>,
}

impl Stats {
    pub(super) fn fights(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let page = self.fights_page(model, cx);
        let nothing = page.shown == 0 && page.hidden == 0 && page.deleted == 0;
        if nothing && self.fights_view.filter == Filter::default() && self.query(cx).is_empty() {
            let (icon, _, detail) = self.explain(&model.status);
            return self.nothing(icon, self.text().no_fight, detail);
        }
        h_flex()
            .size_full()
            .items_start()
            .child(self.fighters(&page, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.fights_header(&page, cx))
                    .child(self.places(cx))
                    .child(self.fights_columns())
                    .child(self.fights_list(&page, cx)),
            )
            .into_any_element()
    }

    /// Worked out again only when something changes: there may be thousands.
    pub(super) fn fights_page(&self, model: &Model, cx: &App) -> Rc<FightsPage> {
        let key = FightsKey {
            version: model.version,
            language: self.settings.language,
            count: self.settings.count(),
            listing: self.settings.listing.clone(),
            filter: self.fights_view.filter.clone(),
            search: self.query(cx),
        };
        let mut kept = self.fights_view.page.borrow_mut();
        match &*kept {
            Some((known, page)) if *known == key => page.clone(),
            _ => {
                let page = Rc::new(self.read_fights_page(model, &key.search));
                *kept = Some((key, page.clone()));
                page
            }
        }
    }

    fn read_fights_page(&self, model: &Model, search: &str) -> FightsPage {
        let now = Local::now().timestamp_millis();
        let marks = &model.marks;
        let deleted = || {
            let fights = model.history.iter().rev();
            fights.filter(|f| marks.is_restorable(f.at, now))
        };
        let filter = &self.fights_view.filter;
        let hidden = || model.recent().filter(|fight| model.is_hidden(fight));
        let fights: Vec<Cow<Summary>> = match filter.shelf {
            Shelf::Listed => model.listed().collect(),
            Shelf::Hidden => hidden().collect(),
            Shelf::Deleted => deleted().map(Cow::Borrowed).collect(),
        };
        let shown: Vec<&Summary> = fights
            .iter()
            .map(|fight| &**fight)
            .filter(|fight| filter.holds(fight) && self.found(fight, search))
            .collect();

        // Those chosen can always be removed, even when nothing is left.
        let mut characters: HashMap<u64, usize> = self
            .fights_view
            .filter
            .characters
            .iter()
            .map(|id| (*id, 0))
            .collect();
        for part in shown.iter().flat_map(|fight| &fight.characters) {
            *characters.entry(part.avatar).or_default() += 1;
        }
        let mut characters: Vec<(u64, usize)> = characters.into_iter().collect();
        characters.sort_by_cached_key(|(id, count)| {
            (std::cmp::Reverse(*count), self.names.avatar(*id), *id)
        });

        let is_pinned = |fight: &&&Summary| marks.pinned.contains(&fight.at);
        let mut rows = Vec::new();
        if shown.iter().any(|fight| is_pinned(&fight)) {
            rows.push(Row::Pinned);
            rows.extend(shown.iter().filter(is_pinned).map(|fight| Row::Fight {
                at: fight.at,
                dated: true,
            }));
        }
        let mut before = None;
        for fight in shown.iter().filter(|fight| !is_pinned(fight)) {
            let day = day_of(fight.at);
            if day != before {
                rows.extend(day.map(Row::Day));
                before = day;
            }
            rows.push(Row::Fight {
                at: fight.at,
                dated: false,
            });
        }
        FightsPage {
            shown: shown.len(),
            hidden: hidden().count(),
            deleted: deleted().count(),
            characters,
            rows: rows.into(),
            foes: self.foes(model),
        }
    }

    fn foes(&self, model: &Model) -> Vec<Foe> {
        // Those chosen can always be changed, even if this account never met them.
        let listing = &self.settings.listing;
        let chosen = listing.hidden_enemies.iter().chain(&listing.shown_enemies);
        let mut counts: BTreeMap<u64, usize> = chosen.map(|id| (*id, 0)).collect();
        for (id, _) in model.kept().flat_map(|fight| &fight.enemies) {
            *counts.entry(*id).or_default() += 1;
        }
        let mut foes: BTreeMap<String, Foe> = BTreeMap::new();
        for (id, fights) in counts {
            let name = self.names.monster(id);
            let foe = foes.entry(name.clone()).or_insert_with(|| Foe {
                name,
                ids: Vec::new(),
                fights: 0,
            });
            foe.ids.push(id);
            foe.fights += fights;
        }
        let mut foes: Vec<Foe> = foes.into_values().collect();
        foes.sort_by_key(|foe| std::cmp::Reverse(foe.fights));
        foes
    }

    /// The search looks at the enemies and at the team.
    fn found(&self, fight: &Summary, search: &str) -> bool {
        if search.is_empty() {
            return true;
        }
        let enemies = fight.enemies.iter().map(|(id, _)| self.names.monster(*id));
        let team = fight.characters.iter().map(|p| self.names.avatar(p.avatar));
        let mut names = enemies.chain(team);
        names.any(|name| name.to_lowercase().contains(search))
    }

    fn fighters(&self, page: &FightsPage, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let count = text.number(page.shown as f64);
        let none = self.fights_view.filter.characters.is_empty();
        let mut rows =
            vec![
                all_row(text.fights.all_characters, count, none).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.fights_view.filter.characters.clear();
                        this.filtered(cx);
                    },
                )),
            ];
        for &(id, count) in &page.characters {
            let active = self.fights_view.filter.characters.contains(&id);
            rows.push(
                press(("fighter", id), self.names.avatar(id))
                    .min_h(px(40.))
                    .flex_shrink_0()
                    .px_2()
                    .gap(px(10.))
                    .rounded(px(6.))
                    .hover(|style| style.bg(theme::hover()))
                    .when(active, |this| this.bg(theme::selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.fights_view.filter.toggle(id);
                        this.filtered(cx);
                    }))
                    .child(portrait(id, 28.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.names.avatar(id)),
                    )
                    .child(small_text(text.number(count as f64))),
            );
        }
        self.side_list(rows)
    }

    fn fights_header(&self, page: &FightsPage, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let shelf = self.fights_view.filter.shelf;
        let shelves = [
            (Shelf::Hidden, text.fights.hidden_fights, page.hidden),
            (Shelf::Deleted, text.fights.deleted_fights, page.deleted),
        ];
        let shelves = shelves
            .into_iter()
            .filter(|(this, _, count)| *count > 0 || *this == shelf);
        let shelves = shelves.map(|(this, label, count)| {
            let label = format!("{label} ({})", text.number(count as f64));
            let next = if this == shelf { Shelf::Listed } else { this };
            chip(label, this == shelf).on_click(cx.listener(move |stats, _, _, cx| {
                stats.fights_view.filter.shelf = next;
                stats.filtered(cx);
            }))
        });
        let shelves: Vec<_> = shelves.collect();
        page_header(text.fights.all_fights.into())
            .child(small_text(text.number(page.shown as f64)))
            .child(div().flex_1())
            .child(self.listing_button(cx))
            .children(shelves)
    }

    fn places(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let mut chips = Vec::new();
        for place in [None].into_iter().chain(Place::ALL.map(Some)) {
            let label = match place {
                None => text.fights.everywhere.to_owned(),
                Some(place) => self.place_name(place),
            };
            let active = self.fights_view.filter.place == place;
            let hidden = place.is_some_and(|place| self.settings.listing.hidden.contains(&place));
            if hidden && !active && self.fights_view.filter.shelf == Shelf::Listed {
                continue;
            }
            chips.push(
                chip(label, active).on_click(cx.listener(move |this, _, _, cx| {
                    this.fights_view.filter.place = place;
                    this.filtered(cx);
                })),
            );
        }
        h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .px(px(15.))
            .py(px(10.))
            .gap(px(2.))
            .children(chips)
    }

    fn fights_columns(&self) -> impl IntoElement {
        let text = self.text();
        fight_line(h_flex())
            .h(px(24.))
            .mx_3()
            .flex_shrink_0()
            .text_size(px(11.))
            .text_color(theme::muted())
            .child(div().flex_1().child(text.enemies))
            .child(div().w(px(TEAM_WIDTH)).flex_shrink_0().child(text.team))
            .child(cell(60.).child(text.duration))
            .child(cell(84.).child(text.damage))
            .child(cell(64.).child(text.dps))
            .child(cell(84.).child(text.when))
            // Above the two buttons.
            .child(cell(58.))
    }

    fn fights_list(&self, page: &FightsPage, cx: &mut Context<Self>) -> AnyElement {
        if page.rows.is_empty() {
            return div()
                .px_6()
                .pt_2()
                .text_color(theme::muted())
                .child(self.text().nothing_here)
                .into_any_element();
        }
        let rows = page.rows.clone();
        let count = rows.len();
        let draw = cx.processor(move |this, range: Range<usize>, _, cx| {
            let engine = this.engine.clone();
            let model = engine.model();
            let today = Local::now().date_naive();
            let shown = rows.get(range).unwrap_or_default().iter();
            let shown = shown.map(|row| {
                let line = match *row {
                    Row::Pinned => heading(this.text().fights.pinned_fights.into()),
                    Row::Day(day) => heading(this.text().day(day, today)),
                    Row::Fight { at, dated } => this.fight_line(at, dated, &model, cx),
                };
                div().h(px(ROW)).w_full().px_3().child(line)
            });
            shown.collect::<Vec<_>>()
        });
        self.long_list("fights", count, draw)
    }

    fn fight_line(
        &self,
        at: i64,
        dated: bool,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(fight) = model.summary(at) else {
            return div().into_any_element();
        };
        let text = self.text();
        let tally = self.tally(&fight);
        let live = model.live_fight().and_then(Fight::started) == Some(at);
        let when = clock(at, if dated { "%d/%m  %H:%M" } else { "%H:%M" });
        let team = fight.characters.iter().map(|p| portrait(p.avatar, 24.));
        fight_line(press(("fight-line", at as u64), self.title(&fight.enemies)))
            .size_full()
            .rounded(px(6.))
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.go(Page::Past(at), window, cx);
            }))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(enemy_icons(&fight.enemies))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.title(&fight.enemies)),
                    )
                    .when(live, |this| this.child(dot(theme::red())))
                    // When room is short, the enemy matters more.
                    .children(
                        self.mode_tag(&fight)
                            .map(|tag| tag.flex_1().min_w_0().truncate()),
                    ),
            )
            .child(
                h_flex()
                    .w(px(TEAM_WIDTH))
                    .flex_shrink_0()
                    .gap(px(3.))
                    .overflow_hidden()
                    .children(team),
            )
            .child(
                cell(60.)
                    .text_color(theme::secondary())
                    .child(text.seconds(tally.seconds)),
            )
            .child(
                cell(84.)
                    .text_color(theme::secondary())
                    .child(text.number(tally.total)),
            )
            .child(
                cell(64.)
                    .font_weight(FontWeight::MEDIUM)
                    .child(text.number(tally.dps())),
            )
            .child(cell(84.).text_color(theme::muted()).child(when))
            .child(
                cell(58.)
                    .gap(px(2.))
                    .children(self.mark_buttons(at, live, model, cx)),
            )
            .into_any_element()
    }

    fn mark_buttons(
        &self,
        at: i64,
        live: bool,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let text = self.text();
        let id = at as u64;
        if model.marks.is_deleted(at) {
            let restore = mark_button(("restore", id), IconName::Undo2, text.fights.restore, false);
            let restore = restore.on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.restore_fight(at, cx);
            }));
            return vec![restore.into_any_element()];
        }
        let pinned = model.marks.pinned.contains(&at);
        let label = if pinned {
            text.fights.unpin
        } else {
            text.fights.pin
        };
        let pin = mark_button(("pin", id), IconName::Pin, label, pinned);
        let pin = pin.on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.pin_fight(at, cx);
        }));
        // A fight still going on would come back at the next hit.
        let delete = (!live).then(|| {
            let delete = mark_button(("delete", id), IconName::Trash, text.fights.delete, false);
            delete.on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.delete_fight(at, cx);
            }))
        });
        let delete = delete.map_or_else(
            // The pins stay aligned.
            || div().size(px(28.)).into_any_element(),
            IntoElement::into_any_element,
        );
        vec![pin.into_any_element(), delete]
    }

    /// Or no longer.
    pub(super) fn pin_fight(&mut self, at: i64, cx: &mut Context<Self>) {
        self.engine.model().mark(|marks| {
            if !marks.pinned.remove(&at) {
                marks.pinned.insert(at);
            }
        });
        cx.notify();
    }

    pub(super) fn delete_fight(&mut self, at: i64, cx: &mut Context<Self>) {
        let now = Local::now().timestamp_millis();
        self.engine.model().mark(|marks| {
            marks.deleted.insert(at, now);
        });
        self.fights_view.deleted = Some((at, Instant::now()));
        cx.notify();
    }

    fn restore_fight(&mut self, at: i64, cx: &mut Context<Self>) {
        self.engine.model().mark(|marks| {
            marks.deleted.remove(&at);
        });
        self.fights_view.deleted = self
            .fights_view
            .deleted
            .filter(|(deleted, _)| *deleted != at);
        cx.notify();
    }

    /// Whether the offer to undo has just expired.
    pub(super) fn forget_deleted(&mut self) -> bool {
        let over = self
            .fights_view
            .deleted
            .is_some_and(|(_, at)| at.elapsed() > UNDO_FOR);
        if over {
            self.fights_view.deleted = None;
        }
        over
    }

    /// Takes back the last deletion.
    pub(super) fn undo(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (at, _) = self.fights_view.deleted?;
        let text = self.text();
        Some(
            h_flex()
                .absolute()
                .bottom(px(20.))
                .left_0()
                .right_0()
                .justify_center()
                .child(
                    h_flex()
                        .occlude()
                        .h(px(44.))
                        .pl_4()
                        .pr_2()
                        .gap_3()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(theme::raised())
                        .shadow_lg()
                        .child(text.fights.fight_deleted)
                        .child(small(text.fights.fight_deleted_detail))
                        .child(
                            Button::new("undo")
                                .framed()
                                .icon(Icon::new(IconName::Undo2))
                                .label(text.fights.undo)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.restore_fight(at, cx);
                                })),
                        ),
                ),
        )
    }
}

fn heading(label: String) -> AnyElement {
    h_flex()
        .size_full()
        .items_end()
        .px_3()
        .pb_2()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::muted())
        .child(label)
        .into_any_element()
}

fn fight_line<T: Styled>(line: T) -> T {
    line.px_3().gap_3()
}

/// A small button at the end of a row, to complete with `on_click`.
fn mark_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
    active: bool,
) -> Press {
    press(id, label)
        .size(px(CONTROL))
        .flex_shrink_0()
        .justify_center()
        .rounded(px(CORNER))
        .hover(|style| style.bg(theme::selected()))
        .child(Icon::new(icon).size(px(14.)).text_color(if active {
            theme::accent()
        } else {
            theme::muted()
        }))
        .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
}

#[cfg(test)]
mod tests {
    // Not everything: `gpui_kit::test` would replace the usual `#[test]`.
    use super::{Filter, Place, Summary};

    fn fight(team: &[u64]) -> Summary {
        let part = |id: &u64| {
            serde_json::json!({
                "avatar": id, "damage": 1.0, "hits": 1, "crits": 0, "best": 1.0, "origins": [],
            })
        };
        let team: Vec<_> = team.iter().map(part).collect();
        serde_json::from_value(serde_json::json!({
            "at": 1, "seconds": 1.0, "total": 1.0, "enemies": [], "characters": team,
        }))
        .unwrap()
    }

    #[test]
    fn every_character_chosen_must_be_there() {
        let fight = fight(&[1, 2, 3]);
        let mut filter = Filter::default();
        assert!(filter.holds(&fight));
        filter.toggle(1);
        filter.toggle(3);
        assert!(filter.holds(&fight));
        filter.toggle(4);
        assert!(!filter.holds(&fight));
        filter.toggle(4);
        filter.place = Some(Place::Abyss);
        assert!(!filter.holds(&fight));
    }
}
