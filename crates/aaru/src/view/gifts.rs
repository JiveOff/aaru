//! The characters that no wish gave, in the Wishes page, and the window to say where one of them
//! came from.

use aaru_core::wishes::gifts::{Copies, Gift, Source};
use gpui_kit::component::Disableable as _;

use super::settings::choices;
use super::wishes::star_color;
use super::*;

const ROW: f32 = 52.;
/// Long enough for the name of an event, short enough for a row.
const LONGEST_NOTE: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Show {
    #[default]
    All,
    ToTell,
    Told,
}

pub(super) struct GiftRow {
    copies: Copies,
    name: String,
    stars: u8,
    detail: String,
    told: Vec<String>,
    left: Option<String>,
}

pub(super) struct GiftWindow {
    avatar: u64,
    source: Source,
    copies: u32,
    /// The one to replace, rather than adding another.
    editing: Option<Gift>,
    note: Entity<InputState>,
    focus: FocusHandle,
    failed: bool,
    _listening: Subscription,
}

impl Stats {
    pub(super) fn gift_rows(&self, copies: &[Copies], model: &Model, search: &str) -> Vec<GiftRow> {
        let text = self.text();
        let shown = copies.iter().filter(|c| match self.wish_view.gifts_shown {
            Show::All => true,
            Show::ToTell => c.left() > 0,
            Show::Told => c.told > 0,
        });
        let rows = shown.map(|copies| GiftRow {
            copies: *copies,
            name: self.names.avatar(copies.avatar),
            stars: stars(copies.avatar),
            detail: text.copies(copies),
            told: model
                .gifts
                .of(copies.avatar)
                .map(|g| text.gift(g, model.wishes.timezone))
                .collect(),
            left: (copies.left() > 0).then(|| text.copies_to_tell(copies.left())),
        });
        let mut rows: Vec<_> = rows
            .filter(|row| search.is_empty() || row.name.to_lowercase().contains(search))
            .collect();
        rows.sort_by_key(|row| {
            let release = gear::avatar_release(row.copies.avatar);
            std::cmp::Reverse((row.stars, release))
        });
        rows
    }

    pub(super) fn gifts(&self, rows: &Rc<[GiftRow]>, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let chips = [
            (Show::All, text.all),
            (Show::ToTell, text.gifts.to_tell),
            (Show::Told, text.gifts.told),
        ];
        let chips = chips.map(|(show, label)| {
            chip(label, self.wish_view.gifts_shown == show).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.wish_view.gifts_shown = show;
                    this.filtered(cx);
                },
            ))
        });
        v_flex()
            .child(page_header(text.gifts.title.into()).children(chips))
            .child(
                small(text.gifts.about)
                    .flex_shrink_0()
                    .max_w(px(720.))
                    .px_6()
                    .py(px(16.)),
            )
            .child(self.gifts_list(rows.clone(), cx))
    }

    fn gifts_list(&self, list: Rc<[GiftRow]>, cx: &mut Context<Self>) -> AnyElement {
        if list.is_empty() {
            return div()
                .px_6()
                .text_color(theme::muted())
                .child(self.text().nothing_here)
                .into_any_element();
        }
        let stats = cx.entity();
        let count = list.len();
        let rows = move |range: Range<usize>, _: &mut Window, _: &mut App| {
            let shown = range.filter_map(|i| list.get(i));
            shown.map(|row| gift_row(row, &stats)).collect::<Vec<_>>()
        };
        self.long_list("gifts", count, rows)
    }

    fn open_gift(&mut self, copies: Copies, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = self.text().gifts.note;
        let note = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let listening = cx.subscribe_in(&note, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.add_gift(window, cx);
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.gift_window = Some(GiftWindow {
            avatar: copies.avatar,
            source: Source::Event,
            copies: copies.left().max(1),
            editing: None,
            note,
            focus,
            failed: false,
            _listening: listening,
        });
        cx.notify();
    }

    fn close_gift(&mut self, cx: &mut Context<Self>) {
        self.gift_window = None;
        cx.notify();
    }

    fn copies_of(model: &Model, avatar: u64) -> Option<Copies> {
        let copies = model.gifts.copies(&model.roster, &model.wishes);
        copies.into_iter().find(|c| c.avatar == avatar)
    }

    fn add_gift(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.gift_window else {
            return;
        };
        let note = open.note.read(cx).value();
        let gift = Gift {
            avatar: open.avatar,
            copies: open.copies,
            source: open.source,
            note: note.trim().chars().take(LONGEST_NOTE).collect(),
            at: open.editing.as_ref().and_then(|old| old.at),
        };
        let mut model = self.engine.model();
        let left = Self::copies_of(&model, open.avatar).map_or(0, |c| c.left());
        let most = left + open.editing.as_ref().map_or(0, |old| old.copies);
        if gift.copies > most {
            return;
        }
        let old = open.editing.clone();
        let told = model.tell_gifts(|gifts| match old {
            Some(old) => {
                gifts.replace(&old, gift);
            }
            None => gifts.add(gift),
        });
        open.failed = told.is_err();
        drop(model);
        if !open.failed {
            open.copies = (most - open.copies).max(1);
            open.editing = None;
            open.note
                .update(cx, |note, cx| note.set_value("", window, cx));
        }
        cx.notify();
    }

    fn remove_gift(&mut self, gift: &Gift, cx: &mut Context<Self>) {
        let mut model = self.engine.model();
        let failed = model.tell_gifts(|gifts| gifts.remove(gift)).is_err();
        drop(model);
        if let Some(open) = &mut self.gift_window {
            open.failed = failed;
            open.editing.take_if(|old| old == gift);
        }
        cx.notify();
    }

    fn edit_gift(&mut self, gift: &Gift, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.gift_window {
            (open.source, open.copies) = (gift.source, gift.copies);
            open.editing = Some(gift.clone());
            open.note.update(cx, |note, cx| {
                note.set_value(gift.note.clone(), window, cx);
                note.focus(window, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn gift_window(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let open = self.gift_window.as_ref()?;
        let text = self.text();
        // Without its last gift, a character that wishes explain is no longer in the list.
        let copies = Self::copies_of(model, open.avatar);
        let left = copies.map_or(0, |c| c.left());
        let gifts = model.gifts.of(open.avatar).cloned().enumerate();
        let gifts = gifts.map(|(i, gift)| {
            let label = text.gift(&gift, model.wishes.timezone);
            let edited = open.editing.as_ref() == Some(&gift);
            self.told_row(i, label, edited, gift, cx)
        });
        let gifts: Vec<_> = gifts.collect();
        let most = left + open.editing.as_ref().map_or(0, |old| old.copies);
        let about = h_flex()
            .gap(px(12.))
            .child(portrait(open.avatar, 44.))
            .child(
                v_flex()
                    .children(copies.map(|c| small_text(text.copies(&c))))
                    .child(match left {
                        0 => small(text.gifts.nothing_left),
                        _ => small_text(text.copies_to_tell(left)),
                    }),
            );
        let panel = self
            .dialog_panel(560., self.names.avatar(open.avatar), Self::close_gift, cx)
            .child(about)
            .children((!gifts.is_empty()).then(|| v_flex().gap(px(4.)).children(gifts)))
            .children((most > 0).then(|| self.gift_form(open, most, cx)))
            .children(
                open.failed
                    .then(|| small(text.wishes.not_saved).text_color(theme::red())),
            );
        Some(self.dialog(
            "gift-window",
            &open.focus,
            Self::close_gift,
            |_, _, _| {},
            panel,
            cx,
        ))
    }

    fn told_row(
        &self,
        place: usize,
        label: String,
        edited: bool,
        gift: Gift,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let old = gift.clone();
        h_flex()
            .pl(px(10.))
            .pr(px(4.))
            .h(px(36.))
            .gap_2()
            .rounded(px(CORNER))
            .bg(if edited {
                theme::selected()
            } else {
                theme::hover()
            })
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(
                Button::new(("edit-gift", place))
                    .quiet()
                    .icon(Icon::new(IconName::Pencil))
                    .tooltip(text.gifts.edit)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.edit_gift(&old, window, cx);
                    })),
            )
            .child(
                Button::new(("remove-gift", place))
                    .quiet()
                    .icon(Icon::new(IconName::X))
                    .tooltip(text.gifts.remove)
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_gift(&gift, cx))),
            )
    }

    fn gift_form(
        &self,
        open: &GiftWindow,
        most: u32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let sources = Source::ALL.map(|source| {
            chip(text.gift_source(source), open.source == source).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(open) = &mut this.gift_window {
                        open.source = source;
                    }
                    cx.notify();
                },
            ))
        });
        let counts = (1..=most).map(|count| {
            chip(count.to_string(), open.copies == count).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(open) = &mut this.gift_window {
                        open.copies = count;
                    }
                    cx.notify();
                },
            ))
        });
        let question = |question, chips| {
            v_flex()
                .gap(px(6.))
                .child(div().font_weight(FontWeight::MEDIUM).child(question))
                .child(h_flex().child(chips))
        };
        let note = Input::new(&open.note)
            .h(px(CONTROL))
            .rounded(px(CORNER))
            .aria_label(text.gifts.note);
        let (icon, label) = match open.editing {
            Some(_) => (IconName::Check, text.gifts.keep),
            None => (IconName::Plus, text.gifts.add),
        };
        let add = Button::new("add-gift")
            .framed()
            .icon(Icon::new(icon))
            .label(label)
            .disabled(open.copies > most)
            .on_click(cx.listener(|this, _, window, cx| this.add_gift(window, cx)));
        v_flex()
            .gap(px(14.))
            .child(question(
                text.gifts.question,
                choices("gift-source", sources.into()),
            ))
            .children((most > 1).then(|| {
                let counts = choices("gift-copies", counts.collect());
                question(text.gifts.how_many, counts)
            }))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(note))
                    .child(add),
            )
    }
}

fn stars(avatar: u64) -> u8 {
    let stars = gear::avatar_stars(avatar).unwrap_or_default();
    u8::try_from(stars).unwrap_or_default()
}

fn gift_row(row: &GiftRow, stats: &Entity<Stats>) -> Press {
    let (copies, stats) = (row.copies, stats.clone());
    press(("gift", copies.avatar), row.name.clone())
        .h(px(ROW))
        .w_full()
        .px_6()
        .gap_4()
        .hover(|style| style.bg(theme::hover()))
        .on_click(move |_, window, cx| {
            stats.update(cx, |this, cx| this.open_gift(copies, window, cx));
        })
        .child(portrait(copies.avatar, 32.))
        .child(
            v_flex()
                .w(px(320.))
                .flex_shrink_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(star_color(row.stars))
                        .child(row.name.clone()),
                )
                .child(small_text(row.detail.clone())),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(row.told.join(", ")),
        )
        .children(
            row.left
                .clone()
                .map(|left| small_text(left).flex_shrink_0()),
        )
}
