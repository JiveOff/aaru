//! The menu on the left.

use std::ops::Range;
use std::rc::Rc;

use aaru_core::account::quests::QUESTS;
use aaru_core::combat::{Count, Fight};
use aaru_core::local::discord::Link;
use chrono::{Local, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button as Press;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::look::CONTROL;
use super::motion::Spot;
use super::parts::{clock, day_of, dot, enemy_icons, small};
use super::press::press;
use super::settings::Tab;
use super::waiting::status;
use super::{Page, SIDEBAR_WIDTH, Stats, exploration, inner_size};
use crate::engine::Model;
use crate::listing::Listing;
use crate::theme;

pub(super) const MENU_ROW: f32 = CONTROL;

pub(super) const MENU_GAP: f32 = 2.;

pub(super) const MENU_PITCH: f32 = MENU_ROW + MENU_GAP;

/// Above the first row.
pub(super) const MENU_MARGIN: f32 = 6.;

/// This length once laid out. GPUI rounds each one to whole pixels of the screen: at 125%, a
/// row is half a pixel shorter than its number says, and that adds up along a list.
pub(super) fn laid_out(length: f32, window: &Window) -> f32 {
    window.pixel_snap(px(length)).as_f32()
}

/// Height of the rows that stay, above the list.
pub(super) fn menu_top_height(window: &Window) -> f32 {
    let rows = Page::MENU[0].len() as f32;
    laid_out(MENU_MARGIN, window) + rows * laid_out(MENU_PITCH, window)
}

/// Of the account at the top of the menu, in the lowest window and in a high enough one.
const PROFILE_HEIGHTS: (f32, f32) = (60., 112.);

/// What the menu needs besides the account, with a past fight in sight.
const MENU_HEIGHT: f32 = 590. + MENU_PITCH * 2.;

/// Height of the settings row, over the bottom of the past fights.
pub(super) const SETTINGS_ROW: f32 = MENU_ROW + SETTINGS_PADDING * 2.;

pub(super) const SETTINGS_PADDING: f32 = 8.;

pub(super) const SETTINGS_GAP: f32 = 4.;

/// Bottom of that row where nothing shows through, behind its text.
const SETTINGS_SOLID: f32 = 28.;

/// Height over which the past fights fade out above the settings row: four rows.
const PAST_FADE: f32 = 120.;

/// The same at the top, under the rows that stay.
const TOP_FADE: f32 = 20.;

/// GPUI's gradients have two colours: a curve takes several, one above the other.
const FADE_STEPS: u8 = 12;

/// Line of the title of a group.
const HEADING_LINE: f32 = 22.;

/// Over the bottom of the list: its rows melt into the menu, slowly at both ends
/// so that no edge shows. At the end of the list, only the settings row is covered.
fn fade_out(list: &UniformListScrollHandle) -> impl IntoElement {
    let scroll = list.0.borrow().base_handle.clone();
    // Painted after the list, which has just updated its position.
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let below = scroll.max_offset().y + scroll.offset().y;
        let height = SETTINGS_ROW - SETTINGS_SOLID + below.as_f32().clamp(0., PAST_FADE);
        let shade = |place: f32| {
            let eased = place * place * (3. - 2. * place);
            theme::sidebar().opacity(eased)
        };
        // On whole pixels of the screen, or lines show between the steps.
        let scale = window.scale_factor();
        let edge = |place: f32| {
            let y = bounds.bottom() - px(SETTINGS_SOLID + height * (1. - place));
            px((y.as_f32() * scale).round() / scale)
        };
        for step in 0..FADE_STEPS {
            let from = f32::from(step) / f32::from(FADE_STEPS);
            let to = f32::from(step + 1) / f32::from(FADE_STEPS);
            let area = Bounds::from_corners(
                point(bounds.left(), edge(from)),
                point(bounds.right(), edge(to)),
            );
            let gradient = linear_gradient(
                180.,
                linear_color_stop(shade(from), 0.),
                linear_color_stop(shade(to), 1.),
            );
            window.paint_quad(fill(area, gradient));
        }
        let solid = Bounds::from_corners(point(bounds.left(), edge(1.)), bounds.bottom_right());
        window.paint_quad(fill(solid, theme::sidebar()));
        // At the top too, once something is hidden there.
        let above = (-scroll.offset().y).clamp(px(0.), px(TOP_FADE));
        let area = Bounds::new(bounds.origin, size(bounds.size.width, above));
        let gradient = linear_gradient(
            180.,
            linear_color_stop(theme::sidebar(), 0.),
            linear_color_stop(theme::sidebar().opacity(0.), 1.),
        );
        window.paint_quad(fill(area, gradient));
    };
    canvas(|_, _, _| (), paint).absolute().inset_0()
}

#[derive(PartialEq)]
pub(super) struct PastKey {
    pub(super) account: Option<u64>,
    pub(super) saved: usize,
    pub(super) deleted: usize,
    pub(super) pinned: usize,
    pub(super) last: Option<i64>,
    /// The last one of this session, and whether it still goes on: it may be hidden after.
    pub(super) current: Option<i64>,
    pub(super) fighting: bool,
    pub(super) listing: Listing,
    pub(super) count: Count,
    pub(super) live: bool,
}

/// A row of the part of the menu that scrolls. They all have the same height.
pub(super) enum MenuRow {
    Account,
    World,
    Fights,
    Page(Page),
    Day(NaiveDate),
    Fight(i64),
    NoFight,
    /// Nothing, at the end.
    Space,
}

impl MenuRow {
    pub(super) fn page(&self) -> Option<Page> {
        match *self {
            Self::Page(page) => Some(page),
            Self::Fight(at) => Some(Page::Past(at)),
            _ => None,
        }
    }
}

impl Stats {
    fn nav(
        &self,
        id: impl Into<ElementId>,
        icon: IconName,
        label: String,
        detail: Option<String>,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Press {
        self.nav_with(id, menu_icon(icon), label, detail, page, cx)
    }

    fn nav_with(
        &self,
        id: impl Into<ElementId>,
        lead: impl IntoElement,
        label: String,
        detail: Option<String>,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Press {
        let active = self.page == page;
        self.menu_spot(
            menu_line(id, label.clone(), lead, active),
            Spot::Page(page),
            cx,
        )
        .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when_some(detail, |this, detail| {
            this.child(
                div()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(detail),
            )
        })
    }

    pub(super) fn sidebar(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let text = self.text();
        let (color, label) = status(&model.status, text);
        let (discord, hint) = match model.link {
            Link::Off => (theme::muted(), text.discord.off),
            Link::Searching => (theme::yellow(), text.discord.searching),
            Link::Connected => (theme::green(), text.discord.connected),
        };
        // A low window takes from the namecard, not from the fights.
        let (low, high) = PROFILE_HEIGHTS;
        let height = (f32::from(inner_size(window).height) - MENU_HEIGHT).clamp(low, high);

        v_flex()
            .w(px(SIDEBAR_WIDTH))
            .flex_shrink_0()
            .h_full()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::border())
            .children(self.account_header(model, height, cx))
            .child(
                v_flex()
                    .id("menu")
                    .flex_1()
                    .min_h_0()
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over {
                            this.point_at(None, cx);
                        }
                    }))
                    .relative()
                    .child(self.menu_marks())
                    .child(self.menu_top(model, cx))
                    .child(
                        v_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(self.menu_list(model, cx))
                            .child(self.menu_marks_above())
                            .child(self.settings_row(cx)),
                    ),
            )
            .child(
                h_flex()
                    .h(px(36.))
                    .flex_shrink_0()
                    .px_4()
                    .gap_2()
                    .border_t_1()
                    .border_color(theme::border())
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(dot(color))
                    .child(label)
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .id("discord-link")
                            .flex_shrink_0()
                            .gap_2()
                            .child(dot(discord))
                            .child("Discord")
                            .tooltip(move |window, cx| Tooltip::new(hint).build(window, cx)),
                    ),
            )
            .child(self.build_info(cx))
    }

    /// A row of the menu, whose background is drawn apart: one for all of them, which slides
    /// to the row under the mouse.
    fn menu_spot(&self, row: Press, spot: Spot, cx: &mut Context<Self>) -> Press {
        // Not `hover`: it stays on a row that the wheel took away from the mouse.
        let lit = self.motion.menu.is_lit(spot);
        row.when(lit, |this| this.text_color(theme::text()))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                // The menu itself tells when the mouse leaves: going from one row to the
                // next must not send the background back.
                if *over {
                    this.point_at(Some(spot), cx);
                }
            }))
    }

    pub(super) fn point_at(&mut self, spot: Option<Spot>, cx: &mut Context<Self>) {
        if self.motion.menu.pointed != spot {
            self.motion.menu.pointed = spot;
            cx.notify();
        }
    }

    /// Keeps a row lit until its context menu closes.
    fn hold_row(&mut self, spot: Spot, menu: &Entity<PopupMenu>, cx: &mut Context<Self>) {
        let id = menu.entity_id();
        self.motion.menu.held = Some((spot, id));
        cx.subscribe(menu, move |this, _, _: &DismissEvent, cx| {
            this.release_row(id, cx);
        })
        .detach();
        // A menu whose row is gone never says that it closes.
        cx.observe_release(menu, move |this, _, cx| this.release_row(id, cx))
            .detach();
        cx.notify();
    }

    fn release_row(&mut self, menu: EntityId, cx: &mut Context<Self>) {
        // Another row may have opened its own since.
        if self.motion.menu.held.is_some_and(|(_, held)| held == menu) {
            self.motion.menu.held = None;
            self.motion.menu.released = true;
            cx.notify();
        }
    }

    fn menu_top(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = Page::MENU[0].iter();
        v_flex()
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .pt(px(MENU_MARGIN))
            .children(rows.map(|page| menu_slot().child(self.page_row(*page, model, cx))))
    }

    /// One of the pages of `Page::MENU`.
    fn page_row(&self, page: Page, model: &Model, cx: &mut Context<Self>) -> Press {
        let text = self.text();
        let count = |n: usize| (n > 0).then(|| text.number(n as f64));
        let (icon, label, detail) = match page {
            Page::Overview => (IconName::House, text.menu.overview, None),
            Page::Goals => (
                IconName::ListTodo,
                text.menu.to_do,
                count(model.plans().len()),
            ),
            Page::Characters => (
                IconName::Users,
                text.menu.characters,
                count(model.roster.characters.len()),
            ),
            Page::Artifacts => (
                IconName::Gem,
                text.menu.artifacts,
                count(
                    model
                        .roster
                        .shown_artifacts(&self.settings.hidden_rarities)
                        .count(),
                ),
            ),
            Page::Inventory => (IconName::Backpack, text.menu.inventory, None),
            Page::Achievements => {
                let done = model.account.achievements.values().filter(|p| p.done);
                (
                    IconName::Trophy,
                    text.menu.achievements,
                    count(done.count()),
                )
            }
            Page::Quests => {
                let done = &model.account.quests;
                let done = QUESTS.iter().filter(|quest| quest.is_done(done));
                (IconName::BookOpen, text.quests.title, count(done.count()))
            }
            Page::Wishes => (
                IconName::Sparkles,
                text.menu.wishes,
                count(model.wishes.wishes.len()),
            ),
            Page::Currencies => (IconName::Coins, text.ledger.title, None),
            Page::Exploration => {
                let ratio = exploration::explored(model);
                let detail = ratio.map(|ratio| text.explored(ratio));
                (IconName::Compass, text.menu.exploration, detail)
            }
            Page::Map => (IconName::Map, text.map.title, None),
            Page::Live => (IconName::Activity, text.menu.live, None),
            Page::Training => (IconName::Target, text.menu.training, None),
            Page::Fights => {
                let rows = self.menu_rows(model);
                let fights = rows.iter().filter(|row| matches!(row, MenuRow::Fight(_)));
                (
                    IconName::List,
                    text.fights.all_fights,
                    count(fights.count()),
                )
            }
            Page::Past(_) | Page::Settings => unreachable!("not in the menu"),
        };
        let fighting = page == Page::Live && model.live_fight().is_some();
        self.nav(label, icon, label.into(), detail, page, cx)
            .when(fighting, |this| this.child(dot(theme::red())))
    }

    /// Alone at the bottom, with no background: the past fights go on under it, and
    /// one gradient hides them both above and behind it.
    fn settings_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let (settings, help) = (text.menu.settings, text.settings.help);
        let shown = self.page == Page::Settings;
        let helped = shown && self.tab == Tab::Help;
        h_flex()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(SETTINGS_ROW))
            .px_2()
            .py(px(SETTINGS_PADDING))
            .gap(px(SETTINGS_GAP))
            // A click here is never for the fight behind.
            .block_mouse_except_scroll()
            .child(
                self.menu_spot(
                    menu_line(
                        "settings",
                        settings,
                        menu_icon(IconName::Settings),
                        shown && !helped,
                    ),
                    Spot::Page(Page::Settings),
                    cx,
                )
                .flex_1()
                .min_w_0()
                .on_click(cx.listener(|this, _, window, cx| {
                    // The help has its own button.
                    let tab = match this.tab {
                        Tab::Help => Tab::General,
                        tab => tab,
                    };
                    this.open_settings(tab, window, cx);
                }))
                .child(settings),
            )
            .child(
                self.menu_spot(
                    menu_line("help", help, menu_icon(IconName::LifeBuoy), helped),
                    Spot::Help,
                    cx,
                )
                .w(px(MENU_ROW))
                .flex_shrink_0()
                .px_0()
                .justify_center()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_settings(Tab::Help, window, cx);
                }))
                .tooltip(move |window, cx| Tooltip::new(help).build(window, cx)),
            )
    }

    /// The groups of pages, then every fight by day, which scroll together. Only the
    /// visible rows are drawn.
    fn menu_list(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.menu_rows(model);
        let count = rows.len();
        let draw =
            move |this: &mut Self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
                let engine = this.engine.clone();
                let model = engine.model();
                let today = Local::now().date_naive();
                let shown = rows.get(range).unwrap_or_default().iter();
                let shown = shown.map(|row| {
                    let text = this.text();
                    let line = match *row {
                        MenuRow::Account => menu_heading(text.export.account).into_any_element(),
                        MenuRow::World => menu_heading(text.menu.world).into_any_element(),
                        MenuRow::Fights => menu_heading(text.menu.fights).into_any_element(),
                        MenuRow::Page(page) => this.page_row(page, &model, cx).into_any_element(),
                        MenuRow::Day(day) => h_flex()
                            .size_full()
                            .px_2()
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(text.day(day, today))
                            .into_any_element(),
                        MenuRow::Fight(at) => this.past_row(at, &model, cx),
                        MenuRow::NoFight => h_flex()
                            .h(px(MENU_ROW))
                            .px_2()
                            .text_color(theme::muted())
                            .child(text.no_fight)
                            .into_any_element(),
                        MenuRow::Space => div().into_any_element(),
                    };
                    menu_slot().child(line)
                });
                shown.collect::<Vec<_>>()
            };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(
                uniform_list("menu-list", count, cx.processor(draw))
                    .size_full()
                    .track_scroll(&self.menu),
            )
            .child(fade_out(&self.menu))
            .vertical_scrollbar(&self.menu)
    }

    fn past_row(&self, at: i64, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let Some(fight) = model.summary(at) else {
            return div().into_any_element();
        };
        let text = self.text();
        let stats = cx.entity();
        let pinned = model.marks.pinned.contains(&at);
        // A fight still going on would come back at the next hit.
        let live = model.live_fight().and_then(Fight::started) == Some(at);
        self.nav_with(
            ("fight", at as u64),
            enemy_icons(&fight.enemies),
            self.title(&fight.enemies),
            Some(clock(at, "%H:%M")),
            Page::Past(at),
            cx,
        )
        .context_menu(move |menu, _, cx| {
            let open = cx.entity();
            stats.update(cx, |this, cx| {
                this.hold_row(Spot::Page(Page::Past(at)), &open, cx);
            });
            let (pin, delete) = (stats.clone(), stats.clone());
            let label = if pinned {
                text.fights.unpin
            } else {
                text.fights.pin_short
            };
            let item = PopupMenuItem::new(label).icon(Icon::new(IconName::Pin));
            let menu = menu.item(item.on_click(move |_, _, cx| {
                pin.update(cx, |this, cx| this.pin_fight(at, cx));
            }));
            let item = PopupMenuItem::new(text.fights.delete).icon(Icon::new(IconName::Trash));
            menu.item(item.disabled(live).on_click(move |_, _, cx| {
                delete.update(cx, |this, cx| this.delete_fight(at, cx));
            }))
        })
        .into_any_element()
    }

    /// Worked out again only when a fight is added, or when the game comes or goes.
    pub(super) fn menu_rows(&self, model: &Model) -> Rc<[MenuRow]> {
        let current = model.combat.fights.back().and_then(Fight::started);
        let last = model.history.last().map(|f| f.at);
        let live = self.shows_live(model);
        let key = PastKey {
            account: model.uid,
            saved: model.history.len(),
            deleted: model.marks.deleted.len(),
            pinned: model.marks.pinned.len(),
            last,
            current,
            fighting: model.live_fight().is_some(),
            listing: model.listing.clone(),
            count: model.count,
            live,
        };
        if let Some((known, rows)) = &*self.menu_rows.borrow()
            && *known == key
        {
            return rows.clone();
        }
        let pages = |group: usize| {
            let shown = Page::MENU[group].iter();
            let shown = shown.filter(|page| page.exists() && (live || !page.needs_game()));
            shown.map(|page| MenuRow::Page(*page))
        };
        let mut rows = vec![MenuRow::Account];
        rows.extend(pages(1));
        rows.push(MenuRow::World);
        rows.extend(pages(2));
        rows.push(MenuRow::Fights);
        rows.extend(pages(3));
        let mut before = None;
        for fight in model.listed() {
            let day = day_of(fight.at);
            if day != before {
                rows.extend(day.map(MenuRow::Day));
                before = day;
            }
            rows.push(MenuRow::Fight(fight.at));
        }
        if before.is_none() {
            rows.push(MenuRow::NoFight);
        }
        // At the end of the list, the last fights rise above the settings row.
        let height = SETTINGS_ROW / MENU_PITCH;
        rows.extend((0..height.ceil() as usize).map(|_| MenuRow::Space));
        let rows: Rc<[MenuRow]> = rows.into();
        *self.menu_rows.borrow_mut() = Some((key, rows.clone()));
        rows
    }
}

pub(super) fn menu_icon(icon: IconName) -> Icon {
    Icon::new(icon).size(px(14.)).text_color(theme::muted())
}

/// A row of the menu or of the settings, to complete with `on_click`.
pub(super) fn menu_row(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    lead: impl IntoElement,
    active: bool,
) -> Press {
    menu_line(id, name, lead, active)
        .when(active, |this| this.bg(theme::selected()))
        .hover(|style| style.bg(theme::hover()))
}

/// The same without a background.
pub(super) fn menu_line(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    lead: impl IntoElement,
    active: bool,
) -> Press {
    press(id, name)
        .selected(active)
        .h(px(MENU_ROW))
        .px_2()
        .gap_2()
        .rounded(px(6.))
        .text_color(if active {
            theme::text()
        } else {
            theme::secondary()
        })
        .child(lead)
}

pub(super) fn menu_heading(label: &'static str) -> Div {
    h_flex()
        .h(px(MENU_PITCH))
        .flex_shrink_0()
        .items_end()
        .px_2()
        .pb_1()
        .child(
            small(label)
                .line_height(px(HEADING_LINE))
                .font_weight(FontWeight::MEDIUM),
        )
}

/// `end` at the right, on the middle of the words.
pub(super) fn heading_with(label: &'static str, end: Div) -> Div {
    let end = end.h(px(HEADING_LINE)).items_center();
    menu_heading(label).justify_between().child(end)
}

fn menu_slot() -> Div {
    div().w_full().flex_shrink_0().h(px(MENU_PITCH)).px_2()
}
