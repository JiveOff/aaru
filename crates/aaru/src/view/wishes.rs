//! Wishes page: banners and their pity on the left, wishes on the right.

use std::rc::Rc;

use aaru_core::wishes::banners::Luck;
use aaru_core::wishes::wish_log::Problem;
use aaru_core::wishes::{self, Banner, Pulls, Radiance};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use crate::wishes::{Format, Outcome};

use super::gifts::{GiftRow, Show};
use super::sweep::{sweep, swept_line};
use super::*;

const ROW: f32 = 48.;
const LINK: &str = "wish-link";
/// The odds of a 5-star rise from here on, by share of the hard pity.
const SOFT_PITY: f32 = 0.8;

pub(super) struct WishView {
    pub(super) banner: Option<Banner>,
    pub(super) least_stars: u8,
    /// The characters that no wish gave, in the place of the wishes.
    pub(super) gifts: bool,
    pub(super) gifts_shown: Show,
    /// The Wishes page as last worked out, and from what.
    pub(super) page: RefCell<Option<(WishKey, Rc<WishPage>)>>,
}

impl Default for WishView {
    fn default() -> Self {
        Self {
            banner: None,
            least_stars: 4,
            gifts: false,
            gifts_shown: Show::default(),
            page: RefCell::default(),
        }
    }
}

impl Stats {
    pub(super) fn wishes(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let history = &model.wishes;
        if history.wishes.is_empty() {
            return self.no_wishes(model, cx);
        }
        let page = self.wish_page(model, cx);
        h_flex()
            .size_full()
            .items_start()
            .child(self.banners(&page, cx))
            .child(if self.wish_view.gifts {
                self.gifts(&page.gifts, cx).flex_1().min_w_0().h_full()
            } else {
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.wishes_header(model, cx))
                    .children(self.wish_outcome(model))
                    .children(self.not_ready(&page))
                    .child(self.wishes_summary(&page))
                    .children(self.radiance_note(&page))
                    .child(self.wishes_list(&page))
            })
            .into_any_element()
    }

    /// Going through thousands of wishes for each frame would slow down the
    /// animations, and the row under the mouse.
    fn wish_page(&self, model: &Model, cx: &App) -> Rc<WishPage> {
        let key = WishKey {
            version: model.version,
            language: self.settings.language,
            banner: self.wish_view.banner,
            least_stars: self.wish_view.least_stars,
            gifts_shown: self.wish_view.gifts_shown,
            search: self.query(cx),
        };
        let mut kept = self.wish_view.page.borrow_mut();
        match &*kept {
            Some((known, page)) if *known == key => page.clone(),
            _ => {
                let page = Rc::new(self.read_wish_page(model, &key.search));
                *kept = Some((key, page.clone()));
                page
            }
        }
    }

    fn read_wish_page(&self, model: &Model, search: &str) -> WishPage {
        let history = &model.wishes;
        let copies = model.gifts.copies(&model.roster, history);
        let banners = Banner::ALL.map(|banner| {
            let pulls = history.pulls(banner);
            (banner, pulls.all.len(), pulls.since_five)
        });
        let pulls = match self.wish_view.banner {
            Some(banner) => history.pulls(banner),
            None => history.all_pulls(),
        };
        WishPage {
            count: history.wishes.len(),
            not_ready: history.wishes.iter().filter(|w| w.live).count(),
            banners: banners.into(),
            shown: pulls.all.len(),
            fives: pulls.count(5),
            fours: pulls.count(4),
            since_five: pulls.since_five,
            since_four: pulls.since_four,
            average: pulls.average(),
            odds: match self.wish_view.banner {
                Some(_) => pulls.odds(),
                None => history.pulls(Banner::Character).odds(),
            },
            radiance: match self.wish_view.banner {
                None | Some(Banner::Character) => history.radiance(),
                Some(_) => None,
            },
            rows: self.wish_rows(&pulls, search).into(),
            gift_count: copies.len(),
            gifts: self.gift_rows(&copies, model, search).into(),
        }
    }

    fn no_wishes(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let how = if self.settings.read_pages {
            text.wishes.how
        } else {
            text.ledger.turned_off
        };
        let page = match model.wish_outcome {
            Outcome::Nothing => self.nothing(IconName::Sparkles, text.wishes.open_history, how),
            _ => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .text_center()
                .children(self.wish_state(model))
                .children(self.wish_outcome(model))
                .when(self.animated && is_reading(model), |this| {
                    this.child(swept_line())
                })
                .child(div().max_w(px(420.)).text_color(theme::muted()).child(
                    if is_reading(model) {
                        text.wishes.go_on
                    } else {
                        how
                    },
                ))
                .into_any_element(),
        };
        v_flex()
            .size_full()
            .child(
                page_header(text.wishes.all_wishes.into())
                    .child(div().flex_1())
                    .child(self.transfer_menu(model, cx)),
            )
            .child(div().flex_1().min_h_0().child(page))
            .into_any_element()
    }

    fn banners(&self, page: &WishPage, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let count = text.number(page.count as f64);
        let mut rows = vec![
            all_row(
                text.wishes.all_wishes,
                count,
                self.wish_view.banner.is_none() && !self.wish_view.gifts,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                (this.wish_view.banner, this.wish_view.gifts) = (None, false);
                this.filtered(cx);
            })),
        ];
        for &(banner, count, since_five) in &page.banners {
            let active = self.wish_view.banner == Some(banner);
            if count == 0 && !active {
                continue;
            }
            let pity = banner.hard_pity();
            rows.push(
                press_column(("banner", u64::from(banner.code())), text.banner(banner))
                    .flex_shrink_0()
                    .px_2()
                    .py(px(8.))
                    .gap(px(6.))
                    .rounded(px(6.))
                    .hover(|style| style.bg(theme::hover()))
                    .when(active, |this| this.bg(theme::selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wish_view.banner = (!active).then_some(banner);
                        this.wish_view.gifts = false;
                        this.filtered(cx);
                    }))
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(text.banner(banner)),
                            )
                            .child(small_text(match pity {
                                Some(pity) => format!("{since_five} / {pity}"),
                                None => text.number(count as f64),
                            })),
                    )
                    .children(pity.map(|pity| {
                        let ratio = since_five as f32 / pity as f32;
                        h_flex().child(bar(ratio, pity_color(ratio)))
                    })),
            );
        }
        if page.gift_count > 0 || self.wish_view.gifts {
            let count = text.number(page.gift_count as f64);
            let row = all_row(text.gifts.title, count, self.wish_view.gifts);
            rows.push(row.mt(px(12.)).on_click(cx.listener(|this, _, _, cx| {
                (this.wish_view.banner, this.wish_view.gifts) = (None, true);
                this.filtered(cx);
            })));
        }
        self.side_list(rows)
    }

    fn wishes_header(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let mut chips = Vec::new();
        for (stars, label) in [(5, "5★"), (4, "4★ +"), (0, text.all)] {
            let active = self.wish_view.least_stars == stars;
            chips.push(
                chip(label, active).on_click(cx.listener(move |this, _, _, cx| {
                    this.wish_view.least_stars = stars;
                    this.filtered(cx);
                })),
            );
        }
        page_header(
            self.wish_view
                .banner
                .map_or(text.wishes.all_wishes, |b| text.banner(b))
                .into(),
        )
        .children(chips)
        .child(div().flex_1())
        .children(self.wish_state(model))
        .child(self.transfer_menu(model, cx))
        .when(self.animated && is_reading(model), |this| {
            this.relative().child(sweep())
        })
    }

    fn wish_state(&self, model: &Model) -> Option<Div> {
        let text = self.text();
        let count = |n: usize| text.number(n as f64);
        let (color, message) = match model.wish_outcome {
            Outcome::Reading(n) => (
                theme::yellow(),
                format!("{} {}", text.wishes.reading_wishes, count(n)),
            ),
            Outcome::Added(0) => (theme::muted(), text.wishes.no_new_wish.into()),
            Outcome::Added(n) => (
                theme::green(),
                format!("{} {}", text.wishes.added, count(n)),
            ),
            Outcome::Nothing => (
                theme::muted(),
                self.last_reading(model.wishes.read_at, text.wishes.open_again)?,
            ),
            _ => return None,
        };
        Some(small_text(message).text_color(color).truncate())
    }

    /// From the page that the game's browser kept: for who opened it before Aaru, or without the
    /// automatic reading.
    fn read_kept_page(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let read = async move { engine.read_wishes() };
        cx.background_executor().spawn(read).detach();
    }

    fn transfer_menu(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        type Act = fn(&mut Stats, &mut Context<Stats>);
        let text = self.text();
        // The menu is closed by then: its button tells it.
        let (icon, label) = if self.link_copied() {
            (IconName::Check, text.export.copied)
        } else {
            (IconName::ArrowDownUp, text.wishes.transfer)
        };
        let export = |format| format!("{} {format}", text.wishes.export);
        let choices: [(IconName, SharedString, Act); 5] = [
            (
                IconName::RefreshCw,
                text.wishes.read_kept_page.into(),
                Self::read_kept_page,
            ),
            (
                IconName::Link,
                text.wishes.copy_link.into(),
                Self::copy_link,
            ),
            (IconName::Download, text.wishes.import.into(), Self::import),
            (IconName::Upload, export("UIGF").into(), |this, cx| {
                this.export_wishes(Format::Uigf, cx);
            }),
            (IconName::Upload, export("CSV").into(), |this, cx| {
                this.export_wishes(Format::Csv, cx);
            }),
        ];
        let stats = cx.entity();
        Button::new("wish-transfer")
            .quiet()
            .icon(Icon::new(icon))
            .label(label)
            .dropdown_caret(true)
            .disabled(is_reading(model))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                choices.iter().fold(menu, |menu, (icon, label, act)| {
                    let (stats, act) = (stats.clone(), *act);
                    menu.item(
                        PopupMenuItem::new(label.clone())
                            .icon(Icon::new(*icon))
                            .on_click(move |_, _, cx| stats.update(cx, act)),
                    )
                })
            })
    }

    fn link_copied(&self) -> bool {
        self.copied.is_some_and(|(button, _)| button == LINK)
    }

    /// The address opens the wishes to whoever has it: it only goes to the
    /// clipboard, and only on request.
    fn copy_link(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let find = async move { engine.wish_link() };
        let link = cx.background_executor().spawn(find);
        cx.spawn(async move |this, cx| {
            let Some(link) = link.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(link.reveal().to_owned()));
                this.copied = Some((LINK, Instant::now()));
                cx.notify();
            });
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.background_executor()
            .spawn(async move {
                if let Ok(Ok(Some(paths))) = chosen.await {
                    for path in paths {
                        engine.import_wishes(&path);
                    }
                }
            })
            .detach();
    }

    fn export_wishes(&mut self, format: Format, cx: &mut Context<Self>) {
        let extension = match format {
            Format::Uigf => "json",
            Format::Csv => "csv",
        };
        let engine = self.engine.clone();
        let folder = ["USERPROFILE", "HOME"]
            .into_iter()
            .find_map(std::env::var_os);
        let folder = std::path::PathBuf::from(folder.unwrap_or_default());
        let name = format!(
            "aaru-wishes-{}.{extension}",
            Local::now().format("%Y-%m-%d")
        );
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.background_executor()
            .spawn(async move {
                if let Ok(Ok(Some(path))) = chosen.await {
                    engine.export_wishes(&path, format);
                }
            })
            .detach();
    }

    fn wish_outcome(&self, model: &Model) -> Option<impl IntoElement> {
        let text = self.text();
        let count = |n: usize| text.number(n as f64);
        let (color, message) = match &model.wish_outcome {
            Outcome::Nothing | Outcome::Reading(_) | Outcome::Added(_) => return None,
            Outcome::Shared(accounts) => {
                let each = accounts
                    .iter()
                    .map(|(uid, n)| format!("UID {uid} : {}", count(*n)));
                let each = each.collect::<Vec<_>>().join(", ");
                (theme::green(), format!("{} {each}", text.wishes.added))
            }
            Outcome::Exported(0) => (theme::green(), text.wishes.exported.into()),
            Outcome::Exported(n) => (
                theme::yellow(),
                format!(
                    "{} {} {}",
                    text.wishes.exported,
                    text.wishes.left_out,
                    count(*n)
                ),
            ),
            Outcome::Failed(problem) => (
                theme::red(),
                match problem {
                    Problem::NoGame => text.wishes.no_game.into(),
                    Problem::NoLink => text.wishes.no_link.into(),
                    Problem::Expired => text.wishes.expired.into(),
                    Problem::Offline => text.wishes.offline.into(),
                    Problem::TooFast => text.wishes.too_fast.into(),
                    Problem::Saved => text.wishes.not_saved.into(),
                    Problem::Empty => text.wishes.none.into(),
                    Problem::Refused(None) => text.wishes.refused.into(),
                    Problem::Refused(Some(code)) => format!("{} ({code})", text.wishes.refused),
                },
            ),
            Outcome::Unreadable => (theme::red(), text.wishes.unreadable.into()),
            Outcome::NotSaved => (theme::red(), text.wishes.not_saved.into()),
        };
        Some(
            div()
                .flex_shrink_0()
                .px_6()
                .pt_3()
                .text_color(color)
                .child(message),
        )
    }

    /// Counts every banner, whichever is chosen: an export holds them all.
    fn not_ready(&self, page: &WishPage) -> Option<impl IntoElement> {
        (page.not_ready > 0).then(|| {
            div()
                .flex_shrink_0()
                .px_6()
                .pt_3()
                .text_color(theme::muted())
                .child(self.text().wishes_not_ready(page.not_ready))
        })
    }

    fn wishes_summary(&self, page: &WishPage) -> impl IntoElement {
        let text = self.text();
        let of = |count: u32, most: Option<u32>| {
            most.map_or(count.to_string(), |most| format!("{count} / {most}"))
        };
        let pity = self.wish_view.banner.and_then(Banner::hard_pity);
        // The weapon banner has other odds: never mixed with the 50/50s.
        let odds = match self.wish_view.banner {
            Some(Banner::Weapon) => "75/25",
            _ => "50/50",
        };
        let (won, played) = page.odds;
        let figure = |label: String, value: String| {
            v_flex()
                .flex_shrink_0()
                .child(small_text(label))
                .child(big(value))
        };
        h_flex()
            .flex_shrink_0()
            .px_6()
            .pt(px(22.))
            .pb(px(16.))
            .gap(px(40.))
            .when(self.wish_view.banner.is_some(), |this| {
                this.child(figure(
                    text.wishes.since_five.into(),
                    of(page.since_five, pity),
                ))
                .child(figure(
                    text.wishes.since_four.into(),
                    of(page.since_four, pity.map(|_| 10)),
                ))
            })
            .child(figure(
                text.wishes.average_pity.into(),
                page.average
                    .map_or("–".into(), |average| text.decimal(average)),
            ))
            .when(played > 0, |this| {
                this.child(figure(
                    format!("{odds} {}", text.wishes.odds_won),
                    format!("{won} / {played}"),
                ))
            })
            .children(page.radiance.map(|radiance| {
                let sign = if radiance.at_least { "≥ " } else { "" };
                figure(
                    text.wishes.radiance.into(),
                    format!("{sign}{} / {}", radiance.losses, Radiance::CERTAIN),
                )
            }))
            .child(figure("5★".into(), text.number(page.fives as f64)))
            .child(figure("4★".into(), text.number(page.fours as f64)))
            .child(figure(
                text.wishes.total.into(),
                text.number(page.shown as f64),
            ))
    }

    /// What the count is, and that the game does not give it.
    fn radiance_note(&self, page: &WishPage) -> Option<impl IntoElement> {
        let text = self.text();
        let (color, note) = if page.radiance?.is_certain() {
            (theme::yellow(), text.wishes.radiance_certain)
        } else {
            (theme::muted(), text.wishes.radiance_rule)
        };
        Some(
            div()
                .flex_shrink_0()
                .px_6()
                .pb(px(16.))
                .text_size(px(12.))
                .text_color(color)
                .child(note),
        )
    }

    fn wish_rows(&self, pulls: &Pulls, search: &str) -> Vec<Row> {
        let text = self.text();
        let mut list = Vec::new();
        for pull in pulls.all.iter().rev() {
            let wish = pull.wish;
            if wish.stars < self.wish_view.least_stars {
                continue;
            }
            let name = match (wish.item, wish.name.as_str()) {
                (0, "") => self.text().wishes.unknown_item.to_owned(),
                (0, name) => name.to_owned(),
                (item, _) => self.names.item(item),
            };
            if search.is_empty() || name.to_lowercase().contains(search) {
                let time = wish.time.format("%d/%m/%Y %H:%M").to_string();
                let hard = match wish.stars {
                    5 => wish.banner().and_then(Banner::hard_pity).unwrap_or(90),
                    _ => 10,
                };
                let luck = pull.luck.map(|luck| match luck {
                    Luck::Won => (text.wishes.luck_won, theme::green()),
                    Luck::Radiance => (text.wishes.radiance, theme::yellow()),
                    Luck::Lost => (text.wishes.luck_lost, theme::red()),
                    Luck::Guaranteed => (text.wishes.luck_guaranteed, theme::muted()),
                });
                // Without a banner chosen, each wish says which one it is from.
                let banner = match self.wish_view.banner {
                    None => wish.banner().map(|b| text.banner(b)),
                    Some(_) => None,
                };
                list.push(Row {
                    item: wish.item,
                    name,
                    stars: wish.stars,
                    pity: pull.pity,
                    ratio: pull.pity as f32 / hard as f32,
                    luck,
                    banner,
                    not_ready: wish.live.then_some(text.wishes.wish_not_ready),
                    time,
                });
            }
        }
        list
    }

    fn wishes_list(&self, page: &WishPage) -> AnyElement {
        let list = page.rows.clone();
        if list.is_empty() {
            return div()
                .px_6()
                .text_color(theme::muted())
                .child(self.text().nothing_here)
                .into_any_element();
        }
        let count = list.len();
        let rows = move |range: Range<usize>, _: &mut Window, _: &mut App| {
            let shown = range.filter_map(|i| Some((i, list.get(i)?)));
            shown.map(|(i, row)| wish_row(i, row)).collect::<Vec<_>>()
        };
        self.long_list("wishes", count, rows)
    }
}

#[derive(PartialEq)]
pub(super) struct WishKey {
    version: u64,
    language: Lang,
    banner: Option<Banner>,
    least_stars: u8,
    gifts_shown: Show,
    search: String,
}

pub(super) struct WishPage {
    count: usize,
    /// Seen live: the exports leave them out until the next update.
    not_ready: usize,
    /// Each banner's wishes, and those since its last 5-star.
    banners: Vec<(Banner, usize, u32)>,
    shown: usize,
    fives: usize,
    fours: usize,
    since_five: u32,
    since_four: u32,
    average: Option<f32>,
    odds: (usize, usize),
    /// Only where the character banner is shown.
    radiance: Option<Radiance>,
    rows: Rc<[Row]>,
    gift_count: usize,
    gifts: Rc<[GiftRow]>,
}

struct Row {
    item: u64,
    name: String,
    stars: u8,
    pity: u32,
    /// Share of the hard pity.
    ratio: f32,
    luck: Option<(&'static str, Hsla)>,
    banner: Option<&'static str>,
    /// Shown when the exports leave this wish out for now.
    not_ready: Option<&'static str>,
    time: String,
}

fn wish_row(place: usize, row: &Row) -> Stateful<Div> {
    let color = star_color(row.stars);
    let shade = if row.stars == 5 {
        pity_color(row.ratio)
    } else {
        theme::muted()
    };
    h_flex()
        .id(place)
        .h(px(ROW))
        .w_full()
        .px_6()
        .gap_4()
        .hover(|style| style.bg(theme::hover()))
        .child(item_picture(row.item))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .child(row.name.clone()),
                )
                .children(row.banner.map(|banner| small_text(banner.into()))),
        )
        .children(
            row.not_ready
                .map(|label| small_text(label.into()).flex_shrink_0()),
        )
        .children(
            row.luck
                .map(|(label, color)| cell(80.).text_color(color).child(label)),
        )
        .child(
            div()
                .w(px(40.))
                .flex_shrink_0()
                .text_color(color)
                .child(format!("{}★", row.stars)),
        )
        .child(
            cell(40.)
                .when(row.stars > 3, |this| this.child(row.pity.to_string()))
                .text_color(shade),
        )
        .child(
            cell(130.)
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(row.time.clone()),
        )
}

fn is_reading(model: &Model) -> bool {
    matches!(model.wish_outcome, Outcome::Reading(_))
}

pub(super) fn star_color(stars: u8) -> Hsla {
    match stars {
        5 => theme::yellow(),
        4 => theme::violet(),
        _ => theme::muted(),
    }
}

fn pity_color(ratio: f32) -> Hsla {
    if ratio >= SOFT_PITY {
        theme::orange()
    } else {
        theme::green()
    }
}

fn item_picture(item: u64) -> AnyElement {
    if wishes::is_character(item) {
        return portrait(item, 32.).into_any_element();
    }
    div()
        .size(px(32.))
        .flex_shrink_0()
        .when(item != 0, |this| {
            this.child(picture("weapons", item).size(px(32.)))
        })
        .into_any_element()
}
