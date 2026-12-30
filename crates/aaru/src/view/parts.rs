//! Small pieces that the pages share.

use std::ops::Range;
use std::time::Instant;

use aaru_core::account::gear;
use aaru_core::combat::Element as Affinity;
use chrono::{DateTime, Local, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button as Press;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Stats;
use super::look::{CONTROL, CORNER};
use super::menu::menu_icon;
use super::motion::rise;
use super::press::press;
use crate::arrival::Arriving;
use crate::assets::has_image;
use crate::pictures::picture;
use crate::text::Text;
use crate::theme;

/// Width of the lists next to the menu.
pub(super) const LIST_WIDTH: f32 = 256.;

/// Pictures at most in front of a fight, in the history and on its page.
const ENEMY_ICONS: usize = 3;

/// Height of a line in the lists of a page.
pub(super) const ROW: f32 = 32.;

impl Stats {
    pub(super) fn search_box(&self) -> Div {
        h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .px_2()
            .border_b_1()
            .border_color(theme::border())
            .children(self.search.as_ref().map(|search| {
                Input::new(search).appearance(false).cleanable(true).prefix(
                    Icon::new(IconName::Search)
                        .size(px(14.))
                        .text_color(theme::muted()),
                )
            }))
    }

    /// Left column of a page: search, then list.
    pub(super) fn side_list(&self, rows: Vec<impl IntoElement>) -> impl IntoElement {
        self.side_list_with(rows, None, None)
    }

    /// The same, with buttons beside the search and filters under it.
    pub(super) fn side_list_with(
        &self,
        rows: Vec<impl IntoElement>,
        tools: Option<AnyElement>,
        filters: Option<AnyElement>,
    ) -> impl IntoElement {
        let blocks = self.blocks();
        let rows = rows.into_iter().enumerate();
        let rows = rows.map(|(i, row)| rise(blocks.step(i), row));
        v_flex()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme::border())
            .child(self.search_box().children(tools))
            .children(filters)
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .p(px(6.))
                        .children(rows)
                        .overflow_y_scrollbar(),
                ),
            )
    }

    /// Long list where only the visible rows are drawn.
    pub(super) fn long_list<R: IntoElement>(
        &self,
        id: &'static str,
        count: usize,
        rows: impl 'static + Fn(Range<usize>, &mut Window, &mut App) -> Vec<R>,
    ) -> AnyElement {
        // The rows come in one after the other.
        let blocks = self.blocks();
        let rows = move |range: Range<usize>, window: &mut Window, cx: &mut App| {
            let first = range.start;
            let rows = rows(range, window, cx).into_iter().enumerate();
            rows.map(|(i, row)| rise(blocks.step(first + i), row).w_full())
                .collect()
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                uniform_list(id, count, rows)
                    .size_full()
                    .track_scroll(&self.rows),
            )
            .vertical_scrollbar(&self.rows)
            .into_any_element()
    }

    /// To complete with its look.
    pub(super) fn copy_button(
        &self,
        id: &'static str,
        label: &'static str,
        content: impl Fn(&mut App) -> String + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        let copied = self.copied.is_some_and(|(button, _)| button == id);
        let (icon, label) = if copied {
            (IconName::Check, self.text().export.copied)
        } else {
            (IconName::Copy, label)
        };
        Button::new(id)
            .icon(Icon::new(icon))
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                let content = content(cx);
                cx.write_to_clipboard(ClipboardItem::new_string(content));
                this.copied = Some((id, Instant::now()));
                cx.notify();
            }))
    }

    /// An enemy's resistances, all eight. The usual 10% stays in the background. `now` when
    /// they can have changed: red when it resists more than usual, green when it is weaker.
    pub(super) fn resists(&self, enemy: u64, usual: [f32; 8], now: Option<[f32; 8]>) -> Div {
        let text = self.text();
        let now = now.unwrap_or(usual).into_iter().zip(usual);
        let values = gear::RESISTS.into_iter().zip(now).enumerate();
        h_flex()
            .flex_wrap()
            .gap_x(px(14.))
            .gap_y(px(4.))
            .child(small(text.fight.resistances))
            .children(values.map(|(i, (element, (value, usual)))| {
                let color = match value - usual {
                    change if change > 0.001 => theme::red(),
                    change if change < -0.001 => theme::green(),
                    _ if (value - 0.1).abs() < 0.001 => theme::muted(),
                    _ => theme::text(),
                };
                h_flex()
                    .id(("resist", enemy * 8 + i as u64))
                    .gap(px(5.))
                    .text_size(px(12.))
                    .text_color(color)
                    .child(element_icon(element, 14.))
                    .child(text.percent(f64::from(value)))
                    .tooltip(move |window, cx| {
                        Tooltip::new(text.element(element)).build(window, cx)
                    })
            }))
    }

    /// The fight's enemies, most numerous first.
    pub(super) fn title(&self, enemies: &[(u64, usize)]) -> String {
        let names = enemies.iter().map(|(id, n)| (self.names.monster(*id), *n));
        let names: Vec<String> = most_numerous(names)
            .into_iter()
            .map(|(name, count)| match count {
                1 => name,
                _ => format!("{name} ×{count}"),
            })
            .collect();
        match names.is_empty() {
            true => self.text().fight.name.into(),
            false => names.join(", "),
        }
    }

    pub(super) fn header(
        &self,
        icon: impl IntoElement,
        title: String,
        detail: Option<String>,
    ) -> Div {
        h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .px_5()
            .gap_2()
            .border_b_1()
            .border_color(theme::border())
            .child(icon)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .when_some(detail, |this, detail| {
                this.child(div().text_color(theme::muted()).child(detail))
            })
            .child(div().flex_1())
    }
}

/// Groups what is identical, largest groups first.
pub(super) fn most_numerous<T: PartialEq>(
    items: impl Iterator<Item = (T, usize)>,
) -> Vec<(T, usize)> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for (item, n) in items {
        match counts.iter_mut().find(|(known, _)| *known == item) {
            Some((_, count)) => *count += n,
            None => counts.push((item, n)),
        }
    }
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    counts
}

/// The enemies hit, in the order of the fight's title. Crossed swords when
/// there is no picture of them, for example right after a game update.
pub(super) fn enemy_icons(enemies: &[(u64, usize)]) -> AnyElement {
    let icons = enemies.iter();
    let icons = icons.filter_map(|(id, n)| Some((gear::monster_icon(*id)?, *n)));
    let icons = icons.filter(|(icon, _)| has_image(&format!("monsters/{icon}")));
    let icons = most_numerous(icons);
    if icons.is_empty() {
        return menu_icon(IconName::Swords).into_any_element();
    }
    // The last place tells how many are left out.
    let shown = match icons.len() {
        0..=ENEMY_ICONS => icons.len(),
        _ => ENEMY_ICONS - 1,
    };
    let left_out = icons.len() - shown;
    let badge = || {
        h_flex()
            .size(px(20.))
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .overflow_hidden()
            .bg(theme::raised())
    };
    h_flex()
        .flex_shrink_0()
        .gap(px(2.))
        .children(
            icons.iter().take(shown).map(|(icon, _)| {
                badge().child(picture("monsters", icon).size(px(20.)).rounded_full())
            }),
        )
        .when(left_out > 0, |this| {
            this.child(
                badge()
                    .text_size(px(10.))
                    .text_color(theme::muted())
                    .child(format!("+{left_out}")),
            )
        })
        .into_any_element()
}

pub(super) fn portrait(avatar: u64, size: f32) -> impl IntoElement {
    round(picture("avatars", avatar), size)
}

pub(super) fn round(face: Arriving, size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(theme::selected())
        .child(face.size(px(size)).rounded_full())
}

/// Profile picture chosen in game.
pub(super) fn avatar_picture(id: u64, size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(theme::raised())
        .child(picture("pictures", id).size(px(size)).rounded_full())
}

/// An element's icon, or a grey dot for physical damage.
pub(super) fn element_icon(element: Affinity, size: f32) -> AnyElement {
    match element.key() {
        Some(name) => picture("elements", name)
            .size(px(size))
            .flex_shrink_0()
            .into_any_element(),
        None => h_flex()
            .size(px(size))
            .flex_shrink_0()
            .justify_center()
            .child(dot(theme::element(element)))
            .into_any_element(),
    }
}

pub(super) fn primogems(text: &Text, count: u64) -> impl IntoElement {
    h_flex()
        .gap(px(4.))
        .text_color(theme::secondary())
        .child(text.number(count as f64))
        .child(picture("items", "primogem").size(px(16.)))
}

pub(super) fn small(label: &'static str) -> Div {
    small_text(label.to_owned())
}

/// A remark beside a label.
pub(super) fn faint(label: &'static str) -> Div {
    // Any fainter cannot be read by everyone: 4.5 to 1 at least.
    small(label).opacity(0.88)
}

/// First row of a side list, which removes its filter.
pub(super) fn all_row(label: &'static str, count: String, active: bool) -> Press {
    press("all-rows", label)
        .min_h(px(36.))
        .flex_shrink_0()
        .px_2()
        .gap(px(10.))
        .rounded(px(6.))
        .hover(|style| style.bg(theme::hover()))
        .when(active, |this| this.bg(theme::selected()))
        .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(label))
        .child(small_text(count))
}

pub(super) fn small_text(label: String) -> Div {
    div()
        .text_size(px(12.))
        .text_color(theme::muted())
        .child(label)
}

pub(super) fn big(value: String) -> impl IntoElement {
    div()
        .text_size(px(22.))
        .line_height(px(30.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(value)
}

/// One choice in a row, to complete with `on_click`.
pub(super) fn chip(label: impl Into<SharedString>, active: bool) -> Press {
    let label = label.into();
    press(label.clone(), label.clone())
        .selected(active)
        .flex_shrink_0()
        .h(px(CONTROL))
        .px(px(9.))
        .rounded(px(CORNER))
        .text_color(if active {
            theme::text()
        } else {
            theme::muted()
        })
        .when(active, |this| this.bg(theme::selected()))
        .hover(|style| style.bg(theme::hover()))
        .child(label)
}

pub(super) fn page_header(title: String) -> Div {
    h_flex()
        .h(px(44.))
        .flex_shrink_0()
        .pl_6()
        .pr_4()
        .gap(px(2.))
        .border_b_1()
        .border_color(theme::border())
        .child(
            div()
                .mr_3()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

pub(super) fn section(title: &'static str) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px_5()
        .pt_4()
        .pb_2()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::muted())
        .child(title)
}

pub(super) fn row() -> Div {
    as_row(h_flex())
}

pub(super) fn as_row<T: Styled>(row: T) -> T {
    row.h(px(ROW)).flex_shrink_0().px_5().gap_3()
}

/// Column of figures, right-aligned.
pub(super) fn cell(width: f32) -> Div {
    h_flex().w(px(width)).flex_shrink_0().justify_end()
}

pub(super) fn dot(color: Hsla) -> impl IntoElement {
    div().size(px(7.)).flex_shrink_0().rounded_full().bg(color)
}

/// For what is not sure.
pub(super) fn hollow_dot(color: Hsla) -> impl IntoElement {
    let ring = div().size(px(7.)).flex_shrink_0().rounded_full();
    ring.border_1().border_color(color)
}

pub(super) fn bar(ratio: f32, color: Hsla) -> impl IntoElement {
    div()
        .flex_1()
        .h(px(4.))
        .rounded_full()
        .bg(theme::selected())
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(color)
                .w(relative(ratio.clamp(0.0, 1.0))),
        )
}

pub(super) fn day_of(at: i64) -> Option<NaiveDate> {
    let at = DateTime::from_timestamp_millis(at)?;
    Some(at.with_timezone(&Local).date_naive())
}

pub(super) fn clock(at: i64, format: &str) -> String {
    DateTime::from_timestamp_millis(at)
        .map(|at| at.with_timezone(&Local).format(format).to_string())
        .unwrap_or_default()
}
