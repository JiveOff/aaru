//! Inventory page: kinds of items on the left, what the bag holds on the right.

use std::cmp::Reverse;
use std::collections::HashMap;

use aaru_core::account::materials::{self, Kind};

use super::wishes::star_color;
use super::*;

const CARD: (f32, f32) = (220., 60.);
const GAP: f32 = 8.;
/// The two left columns and the margins.
const AROUND: f32 = SIDEBAR_WIDTH + LIST_WIDTH + 48.;

/// What the left column filters by. Artifacts have their own page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Shelf {
    Ascension(Kind),
    Weapons,
    Other(Kind),
}

#[derive(Clone)]
struct Item {
    shelf: Shelf,
    /// Folder and number of its picture.
    picture: (&'static str, u64),
    name: String,
    stars: u64,
    /// How many, or the level of a weapon.
    detail: String,
    owner: Option<u64>,
}

impl Shelf {
    fn of(kind: Kind) -> Self {
        match Kind::ASCENSION.contains(&kind) {
            true => Self::Ascension(kind),
            false => Self::Other(kind),
        }
    }

    fn label(self, text: &Text) -> &'static str {
        match self {
            Self::Weapons => text.weapons,
            Self::Ascension(kind) | Self::Other(kind) => text.kind(kind),
        }
    }
}

impl Stats {
    pub(super) fn inventory(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let all = self.items(model);
        if all.is_empty() && model.ledger.is_empty() {
            return self.nothing_yet(IconName::Backpack, text.inventory.empty);
        }
        let search = self.query(cx);
        let shelves = self.shelves(&all, model, cx);
        if let Some(coin) = self.coin {
            return h_flex()
                .size_full()
                .items_start()
                .child(shelves)
                .child(self.ledger(coin, model, cx))
                .into_any_element();
        }
        let shown = all.into_iter().filter(|item| {
            self.shelf.is_none_or(|shelf| item.shelf == shelf)
                && item.name.to_lowercase().contains(&search)
        });
        let grid = self.items_grid(shown.collect(), window, cx);
        h_flex()
            .size_full()
            .items_start()
            .child(shelves)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.inventory_header(cx))
                    .child(self.currencies(model))
                    .child(grid),
            )
            .into_any_element()
    }

    /// Everything in the bag, in the order shown.
    fn items(&self, model: &Model) -> Vec<Item> {
        let text = self.text();
        let materials = model.roster.materials().into_iter();
        let mut items: Vec<Item> = materials
            .filter_map(|(id, count)| {
                let material = materials::material(id)?;
                Some(Item {
                    shelf: Shelf::of(material.kind),
                    picture: ("materials", id),
                    name: self.names.material(id)?.to_owned(),
                    stars: material.stars,
                    detail: format!("×{}", text.number(count as f64)),
                    owner: None,
                })
            })
            .collect();
        let mut weapons: Vec<_> = model.roster.all_weapons().collect();
        weapons.sort_by_key(|(weapon, owner)| {
            let stars = gear::weapon(weapon.id).map_or(0, |w| w.stars);
            let rank = (stars, weapon.level, weapon.refinement);
            (Reverse(rank), weapon.id, Reverse(*owner))
        });
        items.extend(weapons.into_iter().map(|(weapon, owner)| Item {
            shelf: Shelf::Weapons,
            picture: ("weapons", weapon.id),
            name: self.names.weapon(weapon.id),
            stars: gear::weapon(weapon.id).map_or(1, |w| w.stars),
            detail: format!("{} {} · R{}", text.level, weapon.level, weapon.refinement),
            owner,
        }));
        // Those of a kind stay in the order of the game's numbers: its families.
        items.sort_by_key(|item| item.shelf);
        items
    }

    fn shelves(&self, all: &[Item], model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let mut counts: HashMap<Shelf, usize> = HashMap::new();
        for item in all {
            *counts.entry(item.shelf).or_default() += 1;
        }
        let total = text.number(all.len() as f64);
        let mut rows = vec![
            all_row(
                text.inventory.all_items,
                total,
                self.shelf.is_none() && self.coin.is_none(),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.shelf = None;
                this.open_coin(None, window, cx);
                this.filtered(cx);
            }))
            .into_any_element(),
        ];
        rows.extend(self.coin_rows(model, cx));
        let ascension = Kind::ASCENSION.map(Shelf::Ascension);
        let others = Kind::OTHERS.map(Shelf::Other);
        let groups = [
            (text.inventory.ascension, ascension.to_vec()),
            (
                text.inventory.bag,
                [&[Shelf::Weapons], &others[..]].concat(),
            ),
        ];
        for (title, shelves) in groups {
            let shelves = shelves.into_iter();
            let mut shelves = shelves
                .filter_map(|shelf| Some((shelf, *counts.get(&shelf)?)))
                .peekable();
            if shelves.peek().is_none() {
                continue;
            }
            rows.push(small(title).px_2().pt_3().pb_1().into_any_element());
            for (shelf, count) in shelves {
                let active = self.shelf == Some(shelf);
                rows.push(
                    menu_row(shelf.label(text), shelf.label(text), div(), active)
                        .gap_0()
                        .child(div().flex_1().min_w_0().truncate().child(shelf.label(text)))
                        .child(small_text(text.number(count as f64)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.shelf = (!active).then_some(shelf);
                            this.open_coin(None, window, cx);
                            this.filtered(cx);
                        }))
                        .into_any_element(),
                );
            }
        }
        self.side_list(rows).into_any_element()
    }

    fn inventory_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let title = self
            .shelf
            .map_or(text.inventory.all_items, |shelf| shelf.label(text));
        page_header(title.to_owned())
            .child(div().flex_1())
            .child(self.good_buttons(export::INVENTORY, cx))
    }

    fn currencies(&self, model: &Model) -> impl IntoElement {
        let text = self.text();
        let shown = [
            materials::MORA,
            materials::PRIMOGEM,
            materials::GENESIS_CRYSTAL,
            materials::REALM_CURRENCY,
        ];
        let shown = shown.into_iter().filter_map(|id| {
            let count = model.roster.currency(id)?;
            let label = self.names.material(id)?.to_owned();
            let value = h_flex()
                .gap(px(6.))
                .child(picture("materials", id).size(px(22.)))
                .child(big(text.number(count as f64)));
            Some(v_flex().child(small_text(label)).child(value))
        });
        h_flex()
            .flex_shrink_0()
            .px_6()
            .pt(px(20.))
            .pb(px(12.))
            .gap(px(44.))
            .children(shown)
    }

    fn items_grid(&self, items: Vec<Item>, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if items.is_empty() {
            return div()
                .px_6()
                .text_color(theme::muted())
                .child(self.text().nothing_here)
                .into_any_element();
        }
        let width = f32::from(inner_size(window).width) - AROUND;
        let columns = (((width + GAP) / (CARD.0 + GAP)) as usize).max(1);
        let count = items.len().div_ceil(columns);
        let rows = cx.processor(move |_, range: Range<usize>, _, _| {
            range
                .filter_map(|row| items.chunks(columns).nth(row))
                .map(|row| {
                    let missing = columns - row.len();
                    h_flex()
                        .h(px(CARD.1 + GAP))
                        .w_full()
                        .px_6()
                        .items_start()
                        .gap(px(GAP))
                        .children(row.iter().map(item_card))
                        // The last row keeps the same card width.
                        .children((0..missing).map(|_| div().flex_1()))
                })
                .collect::<Vec<_>>()
        });
        self.long_list("inventory", count, rows)
    }
}

fn item_card(item: &Item) -> Div {
    let (folder, id) = item.picture;
    let color = star_color(item.stars as u8);
    h_flex()
        .flex_1()
        .min_w_0()
        .h(px(CARD.1))
        .px(px(8.))
        .gap(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::raised())
        .child(
            div()
                .flex_shrink_0()
                .size(px(44.))
                .rounded(px(6.))
                .bg(color.opacity(0.16))
                .child(picture(folder, id).size(px(44.))),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::secondary())
                        .child(item.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(item.detail.clone()),
                ),
        )
        .children(item.owner.map(|avatar| portrait(avatar, 24.)))
}
