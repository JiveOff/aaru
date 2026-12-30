//! The list of the characters.

use aaru_core::account::gear;
use aaru_core::account::roster::{Character, Sort};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use super::AFFINITIES;
use super::sheet::{tint, trial_tag};
use crate::view::*;

impl Stats {
    /// Those lent for now, then the current team, then the order chosen.
    pub(in crate::view) fn sorted<'a>(
        &self,
        model: &'a Model,
        only: Option<Affinity>,
        cx: &App,
    ) -> Vec<&'a Character> {
        let team = model.combat.team_avatars();
        let search = self.query(cx);
        let all = model.roster.lent().chain(&model.roster.characters);
        let mut list: Vec<&Character> = all
            .filter(|c| only.is_none() || affinity(c) == only)
            .filter(|c| self.names.avatar(c.avatar).to_lowercase().contains(&search))
            .collect();
        let lent: Vec<u64> = model.roster.lent().map(|c| c.avatar).collect();
        list.sort_by_key(|c| {
            let place = team.iter().position(|id| *id == c.avatar);
            let place = place.filter(|_| c.lent || !lent.contains(&c.avatar));
            (
                place.unwrap_or(usize::MAX),
                c.sort_key(self.settings.characters_by),
            )
        });
        list
    }

    pub(super) fn list(
        &self,
        model: &Model,
        list: &[&Character],
        selected: Option<&Character>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut filters = vec![
            chip(self.text().all, self.character_view.affinity.is_none())
                .px(px(7.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.character_view.affinity = None;
                    this.select(None, cx);
                }))
                .into_any_element(),
        ];
        for affinity in AFFINITIES {
            let active = self.character_view.affinity == Some(affinity);
            filters.push(
                press(self.text().element(affinity), self.text().element(affinity))
                    .size(px(26.))
                    .justify_center()
                    .rounded(px(5.))
                    .when(active, |this| this.bg(theme::selected()))
                    .when(self.character_view.affinity.is_some() && !active, |this| {
                        this.opacity(0.45)
                    })
                    .hover(|style| style.bg(theme::hover()).opacity(1.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.character_view.affinity = (!active).then_some(affinity);
                        this.select(None, cx);
                    }))
                    .child(element_icon(affinity, 18.))
                    .into_any_element(),
            );
        }
        let team = model.combat.team_avatars();
        let (mut mates, mut rows) = (Vec::new(), Vec::new());
        for c in list {
            let avatar = c.avatar;
            let is_shown = selected.is_some_and(|s| std::ptr::eq(s, *c));
            // The player's own waits while a lent one plays.
            let plays = model.roster.played(avatar);
            if team.contains(&avatar) && plays.is_some_and(|p| std::ptr::eq(p, *c)) {
                let on_field = model.combat.on_field == Some(avatar);
                mates.push(self.mate(c, is_shown, on_field, cx));
                continue;
            }
            rows.push(
                character_row(avatar, self.names.avatar(avatar), is_shown)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select(Some(avatar), cx);
                    }))
                    .child(portrait(avatar, 30.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.names.avatar(avatar)),
                    )
                    .children(affinity(c).map(|a| element_icon(a, 16.)))
                    .child(
                        div()
                            // Levels of one or two digits: the icons stay aligned.
                            .min_w(px(16.))
                            .text_right()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(c.level.to_string()),
                    ),
            );
        }
        let text = self.text();
        let title = |label: &'static str| list_title(label.to_owned()).into_any_element();
        let mut content = self.upcoming_rows(model, cx);
        if !mates.is_empty() {
            content.push(title(text.characters.current_team));
            let grid = div().grid().grid_cols(2).gap(px(6.)).children(mates);
            content.push(grid.flex_shrink_0().into_any_element());
        }
        if !rows.is_empty() {
            content.push(self.others_title(content.is_empty(), cx).into_any_element());
        }
        // The filters above already leave room for a title.
        if !content.is_empty() {
            let title = content.remove(0);
            content.insert(0, div().mt(px(-8.)).child(title).into_any_element());
        }
        content.extend(rows.into_iter().map(IntoElement::into_any_element));
        let filters = h_flex()
            .flex_shrink_0()
            .justify_between()
            .px_3()
            .py(px(7.))
            .border_b_1()
            .border_color(theme::border())
            .children(filters);
        let owned = !model.roster.characters.is_empty();
        let tools = owned.then(|| self.good_icons(export::CHARACTERS, cx).into_any_element());
        self.side_list_with(content, tools, Some(filters.into_any_element()))
    }

    /// Above those who are not in the team, or above everyone when there is no team.
    fn others_title(&self, everyone: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let label = if everyone {
            text.menu.characters
        } else {
            text.characters.everyone_else
        };
        h_flex()
            .flex_shrink_0()
            .justify_between()
            .child(list_title(label.to_owned()))
            .child(over_scrollbar(self.order_button(cx), px(CONTROL)))
    }

    /// Chooses the order of the characters who are not in the team.
    fn order_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = &self.text().characters;
        let current = self.settings.characters_by;
        let choices = Sort::ALL.map(|sort| {
            let label = match sort {
                Sort::Release => text.by_release,
                Sort::Level => text.by_level,
                Sort::Rarity => text.by_rarity,
                Sort::Friendship => text.by_friendship,
            };
            (sort, label)
        });
        let stats = cx.entity();
        Button::new("sort-characters")
            .quiet()
            .icon(Icon::new(IconName::ArrowDownWideNarrow))
            .tooltip(text.sort)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                choices.iter().fold(menu, |menu, &(sort, label)| {
                    let stats = stats.clone();
                    menu.item(PopupMenuItem::new(label).checked(sort == current).on_click(
                        move |_, _, cx| {
                            stats.update(cx, |this, cx| {
                                this.settings.characters_by = sort;
                                this.save();
                                cx.notify();
                            });
                        },
                    ))
                })
            })
    }

    /// A team member, larger than the others.
    fn mate(
        &self,
        c: &Character,
        active: bool,
        on_field: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (avatar, lent) = (c.avatar, c.lent);
        let color = tint(c);
        let text = self.text();
        press_column(("mate", avatar), self.names.avatar(avatar))
            .min_w_0()
            .p(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(if active { color } else { theme::border() })
            .bg(if active {
                theme::selected()
            } else {
                theme::raised()
            })
            .hover(|style| style.border_color(color))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.pick(Some(avatar), lent, cx);
            }))
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .size(px(50.))
                            .rounded_full()
                            .border_2()
                            .border_color(color)
                            .child(portrait(avatar, 46.)),
                    )
                    .children(affinity(c).map(|a| element_icon(a, 18.))),
            )
            .child(
                div()
                    .mt(px(7.))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.names.avatar(avatar)),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(if on_field { color } else { theme::muted() })
                            .child(if on_field {
                                text.on_field.to_owned()
                            } else {
                                format!("{} {}", text.level, c.level)
                            }),
                    )
                    .when(lent, |this| this.child(trial_tag(text.characters.trial))),
            )
            .into_any_element()
    }
}

pub(in crate::view) fn affinity(c: &Character) -> Option<Affinity> {
    gear::depot(c.depot)?.element()
}

/// A row of the list of characters.
pub(in crate::view) fn character_row(avatar: u64, name: String, active: bool) -> Press {
    press(("character", avatar), name)
        .h(px(40.))
        .flex_shrink_0()
        .px_2()
        .gap(px(10.))
        .rounded(px(6.))
        .hover(|style| style.bg(theme::hover()))
        .when(active, |this| this.bg(theme::selected()))
}

pub(in crate::view) fn list_title(label: String) -> Div {
    div()
        .px_2()
        .pt(px(8.))
        .pb(px(6.))
        .text_size(px(11.))
        .text_color(theme::muted())
        .child(label)
}

/// A square button at the very right of a list, where the scroll bar, even hidden, would
/// take the clicks. Drawn after it, but still cut where the list ends, unlike `deferred`.
fn over_scrollbar(button: impl IntoElement, side: Pixels) -> impl IntoElement {
    let button = div().block_mouse_except_scroll().child(button);
    let mut button = button.into_any_element();
    let place = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        button.layout_as_root(bounds.size.into(), window, cx);
        let mask = window.content_mask();
        window.defer_draw(button, bounds.origin, 0, Some(mask));
    };
    canvas(place, |_, (), _, _| {}).size(side).flex_shrink_0()
}
