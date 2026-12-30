//! The window that takes the points ticked on the official map: the player opens their lists in
//! their browser, copies them and pastes them here. See `aaru_core::map::ticks`.

use aaru_core::map::teyvat_map::{Failure, TOKENS, Token};
use aaru_core::map::ticks::{self, Refusal, Ticked};

use super::*;
use crate::teyvat;
use crate::view::dialog::dialog_scroll;

const WIDTH: f32 = 540.;
/// Height of the window that the steps cannot take: the title bar and what is around them.
const AROUND_STEPS: f32 = 320.;
/// Where the player signs in, for the lists to be theirs.
const SITE: &str = "https://act.hoyolab.com/ys/app/interactive-map/index.html";

/// It is open.
pub(in crate::view) struct ImportWindow {
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// What was wrong with the last thing pasted.
    refusal: Option<Refusal>,
    teyvat: Teyvat,
}

/// The points of Teyvat.me's map.
#[derive(Clone, Copy, Default, PartialEq)]
enum Teyvat {
    #[default]
    No,
    Asking,
    Added,
    Failed(Failure),
}

fn rows() -> Div {
    v_flex()
        .rounded(px(7.))
        .border_1()
        .border_color(theme::border())
}

fn row(first: bool) -> Div {
    let row = h_flex()
        .min_h(px(46.))
        .py(px(6.))
        .pl(px(14.))
        .pr(px(8.))
        .gap_2();
    row.when(!first, |row| {
        row.border_t_1().border_color(theme::border().opacity(0.6))
    })
}

/// A key of the keyboard, as it looks.
fn keycap(name: &str) -> Div {
    div()
        .px(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_b_2()
        .border_color(theme::muted().opacity(0.4))
        .text_size(px(11.))
        .line_height(px(15.))
        .text_color(theme::secondary())
        .child(name.to_owned())
}

/// A sentence whose keys, written between backquotes, are drawn. Each word is an element, for
/// the line to break between them.
fn with_keys(sentence: &str) -> Div {
    let words = sentence.split(' ').map(|word| {
        let parts = word.split('`').enumerate();
        let parts = parts.filter(|(_, part)| !part.is_empty());
        h_flex().children(parts.map(|(place, part)| match place % 2 {
            1 => keycap(part),
            _ => div().child(part.to_owned()),
        }))
    });
    h_flex().flex_wrap().gap_x(px(3.)).children(words)
}

fn open_button(id: impl Into<ElementId>, label: &'static str, page: String) -> Button {
    Button::new(id)
        .framed()
        .icon(Icon::new(IconName::ExternalLink))
        .label(label)
        .on_click(move |_, _, cx| cx.open_url(&page))
}

impl Stats {
    /// Always in sight above the list. Without an account, there is nobody to import for.
    pub(super) fn import_row(&self, model: &Model, cx: &mut Context<Self>) -> Option<Div> {
        model.uid?;
        let import = Button::new("open-import")
            .quiet()
            .w_full()
            .icon(Icon::new(IconName::Download))
            .label(self.text().map.import.open)
            .on_click(cx.listener(|this, _, window, cx| this.open_import(window, cx)));
        let row = div().flex_shrink_0().px(px(6.)).py(px(6.));
        let row = row.border_b_1().border_color(theme::border());
        Some(row.child(import))
    }

    pub(in crate::view) fn open_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        // For the keys.
        focus.focus(window, cx);
        self.import_window = Some(ImportWindow {
            focus,
            scroll: ScrollHandle::new(),
            refusal: None,
            teyvat: Teyvat::No,
        });
        cx.notify();
    }

    fn close_import(&mut self, cx: &mut Context<Self>) {
        self.import_window = None;
        cx.notify();
    }

    fn import_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.secondary(cx) && key.key == "v" {
            self.paste_ticks(cx);
        }
    }

    /// Saved at once: pasting a map again replaces it, and it can be removed.
    fn paste_ticks(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &mut self.import_window else {
            return;
        };
        if open.teyvat == Teyvat::Asking {
            return;
        }
        open.teyvat = Teyvat::No;
        let pasted = cx.read_from_clipboard().and_then(|item| item.text());
        let pasted = pasted.unwrap_or_default();
        if let Some(token) = Token::new(&pasted) {
            self.ask_teyvat(token, cx);
            return;
        }
        match ticks::read(&pasted) {
            Ok(pasted) => {
                open.refusal = None;
                let now = Local::now().timestamp_millis();
                self.engine.model().tick(|ticks| ticks.add(pasted, now));
            }
            Err(refusal) => open.refusal = Some(refusal),
        }
        cx.notify();
    }

    /// The token is only kept until the answer.
    fn ask_teyvat(&mut self, token: Token, cx: &mut Context<Self>) {
        let uid = self.engine.model().uid;
        let (Some(open), Some(uid)) = (&mut self.import_window, uid) else {
            return;
        };
        (open.refusal, open.teyvat) = (None, Teyvat::Asking);
        cx.notify();
        let named = self.settings.images;
        cx.spawn(async move |this, cx| {
            let ask = async move { teyvat::ask_marks(&token, uid, named) };
            let answer = cx.background_executor().spawn(ask).await;
            let _ = this.update(cx, |this, cx| {
                let state = match answer {
                    Ok(points) => {
                        let mut model = this.engine.model();
                        // Another account may have come on display meanwhile.
                        if model.uid == Some(uid) {
                            let now = Local::now().timestamp_millis();
                            model.tick(|ticks| ticks.join(points, now));
                            Teyvat::Added
                        } else {
                            Teyvat::No
                        }
                    }
                    Err(failure) => Teyvat::Failed(failure),
                };
                if let Some(open) = &mut this.import_window {
                    open.teyvat = state;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::view) fn import_window(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let ImportWindow {
            focus,
            scroll,
            refusal,
            teyvat,
        } = self.import_window.as_ref()?;
        let text = self.text().map.import;
        let step = |step| with_keys(step).text_color(theme::muted());
        let site = open_button("open-site", text.open_page, SITE.to_owned());
        let maps = MAPS.iter().map(|map| self.import_map(map, model, cx));
        let first = v_flex().gap_2().child(step(text.sign_in)).child(
            rows().child(
                row(true)
                    .child(div().flex_1().child(text.site))
                    .child(site.flex_shrink_0()),
            ),
        );
        let second = v_flex()
            .gap_2()
            .child(step(text.copy))
            .child(rows().children(maps));
        let tokens = open_button("open-tokens", text.open_page, TOKENS.to_owned());
        let third = v_flex().gap_2().child(step(text.teyvat)).child(
            rows().child(
                row(true)
                    .child(div().flex_1().child(text.teyvat_page))
                    .child(tokens.flex_shrink_0()),
            ),
        );
        let steps = v_flex()
            .gap(px(18.))
            .child(first)
            .child(second)
            .child(third);
        let room = window.viewport_size().height.as_f32() - AROUND_STEPS;
        let warning = match (refusal, teyvat) {
            (Some(refusal), _) => Some(text.refusal(*refusal)),
            (None, Teyvat::Failed(failure)) => Some(text.failure(*failure)),
            _ => None,
        };
        let word = match (warning, teyvat) {
            (Some(warning), _) => div().text_color(theme::yellow()).child(warning),
            (None, Teyvat::Asking) => div().text_color(theme::muted()).child(text.asking),
            (None, Teyvat::Added) => div().text_color(theme::green()).child(text.added),
            (None, _) => {
                let about = Icon::new(IconName::Info).size(px(15.)).mt(px(2.));
                h_flex()
                    .items_start()
                    .gap(px(10.))
                    .text_color(theme::muted())
                    .child(about.flex_shrink_0())
                    .child(div().flex_1().min_w_0().child(text.privacy))
            }
        };
        let paste = Button::new("paste-points")
            .main()
            .icon(Icon::new(IconName::Clipboard))
            .label(text.paste)
            .on_click(cx.listener(|this, _, _, cx| this.paste_ticks(cx)));
        let close = Button::new("close-import")
            .framed()
            .label(self.text().close)
            .on_click(cx.listener(|this, _, _, cx| this.close_import(cx)));
        let buttons = h_flex()
            .gap_2()
            .child(
                with_keys(text.keys)
                    .flex_1()
                    .text_size(px(12.))
                    .text_color(theme::muted()),
            )
            .child(close)
            .child(paste);
        let panel = self
            .dialog_panel(WIDTH, text.title, Self::close_import, cx)
            .child(dialog_scroll("import-steps", room, scroll, steps))
            .child(word)
            .child(buttons);
        Some(self.dialog(
            "import-window",
            focus,
            Self::close_import,
            Self::import_key,
            panel,
            cx,
        ))
    }

    /// A map: what was imported of it, and the page to copy.
    fn import_map(&self, map: &'static Map, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text().map;
        let ticked = model.ticks.of(map);
        let known = ticked.map(|ticked| {
            h_flex()
                .gap(px(6.))
                .child(
                    Icon::new(IconName::Check)
                        .size(px(13.))
                        .text_color(theme::green()),
                )
                .child(small_text(self.ticked_line(ticked)))
        });
        let name = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().truncate().child(text.world(map)))
            .children(known);
        let remove = ticked.map(|_| {
            Button::new(("remove-map", map.scene))
                .quiet()
                .icon(Icon::new(IconName::Trash))
                .tooltip(text.import.remove)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.engine.model().tick(|ticks| ticks.remove(map));
                    cx.notify();
                }))
        });
        let page = ticks::page(map, self.settings.language);
        row(map.scene == MAPS[0].scene)
            .child(name)
            .children(remove)
            .child(open_button(
                ("open-map", map.scene),
                text.import.open_page,
                page,
            ))
    }

    /// Such as "1,560 chests · 1,136 oculi · 1,904 other points".
    fn ticked_line(&self, ticked: &Ticked) -> String {
        let text = self.text();
        let counts = ticked.counts();
        let [chests, oculi, others] = text.map.import.counted;
        let parts = [
            (counts.chests, chests),
            (counts.oculi, oculi),
            (counts.others, others),
        ];
        let parts = parts.into_iter().filter(|(count, _)| *count > 0);
        let parts = parts.map(|(count, name)| format!("{} {name}", text.number(count as f64)));
        let parts: Vec<_> = parts.collect();
        if parts.is_empty() {
            return text.number(0.);
        }
        parts.join(" · ")
    }

    /// On the card of a point ticked by the player.
    pub(super) fn ticked_words(&self, model: &Model) -> Option<Div> {
        let ticked = model.ticks.of(self.map_view.map)?;
        let day = clock(ticked.at, "%d/%m/%Y");
        let words = format!("{} {day}.", self.text().map.import.ticked_detail);
        Some(div().text_color(theme::secondary()).child(words))
    }
}
