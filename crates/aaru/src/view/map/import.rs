//! The window that takes the points ticked on the official map: the player opens their lists in
//! their browser, copies them and pastes them here. See `aaru_core::map::ticks`.

use aaru_core::map::teyvat_map::{Failure, TOKENS, Token};
use aaru_core::map::ticks::{self, Refusal, Ticked};

use super::*;
use crate::teyvat;
use crate::view::dialog::{MARGIN, dialog_scroll};
use crate::view::settings::choices;

const WIDTH: f32 = 540.;
/// Height of the window that the steps cannot take: the title bar and what is around them.
const AROUND_STEPS: f32 = 368.;
/// Of the window on its longest tab. Both start where this one does, for the tabs to stay in place.
const HEIGHT: f32 = 745.;
const SITE: &str = "https://act.hoyolab.com/ys/app/interactive-map/index.html";

pub(in crate::view) struct ImportWindow {
    focus: FocusHandle,
    scroll: ScrollHandle,
    from: ImportFrom,
    refusal: Option<Refusal>,
    teyvat: Teyvat,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::view) enum ImportFrom {
    Hoyolab,
    Teyvat,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Teyvat {
    #[default]
    No,
    Asking,
    Added,
    NoToken,
    Failed(Failure),
}

fn row() -> Div {
    h_flex()
        .min_h(px(46.))
        .py(px(6.))
        .pl(px(14.))
        .pr(px(8.))
        .gap_2()
}

fn page_row(name: &'static str, open: Button) -> AnyElement {
    row()
        .child(div().flex_1().child(name))
        .child(open.flex_shrink_0())
        .into_any_element()
}

/// Each with its rows, in a frame.
fn steps(steps: [(&'static str, Vec<AnyElement>); 2]) -> Div {
    v_flex().gap(px(18.)).children(steps.map(|(words, rows)| {
        let rows = rows.into_iter().enumerate().map(|(place, row)| {
            div()
                .when(place > 0, |line| {
                    line.border_t_1().border_color(theme::border().opacity(0.6))
                })
                .child(row)
        });
        let frame = (rows.len() > 0).then(|| {
            v_flex()
                .rounded(px(7.))
                .border_1()
                .border_color(theme::border())
                .children(rows)
        });
        v_flex()
            .gap_2()
            .child(with_keys(words).text_color(theme::muted()))
            .children(frame)
    }))
}

fn warning(words: &'static str) -> Div {
    div().text_color(theme::yellow()).child(words)
}

fn note(words: &'static str) -> Div {
    let about = Icon::new(IconName::Info).size(px(15.)).mt(px(2.));
    h_flex()
        .items_start()
        .gap(px(10.))
        .text_color(theme::muted())
        .child(about.flex_shrink_0())
        .child(div().flex_1().min_w_0().child(words))
}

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
        let import =
            Button::new("open-import")
                .quiet()
                .w_full()
                .icon(Icon::new(IconName::Download))
                .label(self.text().map.import.open)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_import(ImportFrom::Hoyolab, window, cx)
                }));
        let row = div().flex_shrink_0().px(px(6.)).py(px(6.));
        let row = row.border_b_1().border_color(theme::border());
        Some(row.child(import))
    }

    pub(in crate::view) fn open_import(
        &mut self,
        from: ImportFrom,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        // For the keys.
        focus.focus(window, cx);
        self.import_window = Some(ImportWindow {
            focus,
            scroll: ScrollHandle::new(),
            from,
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

    /// What is pasted says where it comes from, whatever the tab.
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
                (open.from, open.refusal) = (ImportFrom::Hoyolab, None);
                let now = Local::now().timestamp_millis();
                self.engine.model().tick(|ticks| ticks.add(pasted, now));
            }
            Err(_) if open.from == ImportFrom::Teyvat => open.teyvat = Teyvat::NoToken,
            Err(refusal) => open.refusal = Some(refusal),
        }
        cx.notify();
    }

    /// The token is only kept until the answer, unless the points are to be kept up to date.
    fn ask_teyvat(&mut self, token: Token, cx: &mut Context<Self>) {
        let uid = self.engine.model().uid;
        let (Some(open), Some(uid)) = (&mut self.import_window, uid) else {
            return;
        };
        (open.from, open.teyvat) = (ImportFrom::Teyvat, Teyvat::Asking);
        cx.notify();
        let named = self.settings.images;
        cx.spawn(async move |this, cx| {
            let asked = token.clone();
            let ask = async move { teyvat::ask_marks(&asked, uid, named) };
            let answer = cx.background_executor().spawn(ask).await;
            let _ = this.update(cx, |this, cx| {
                if this.settings.teyvat.follow && matches!(answer, Ok(_) | Err(Failure::Nothing)) {
                    this.set_teyvat_token(Some(token), true, cx);
                }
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
            from,
            refusal,
            teyvat,
        } = self.import_window.as_ref()?;
        let text = self.text().map.import;
        let steps = match from {
            ImportFrom::Hoyolab => self.hoyolab_steps(model, cx),
            ImportFrom::Teyvat => self.teyvat_steps(model, cx),
        };
        let word = match (from, refusal, teyvat) {
            (ImportFrom::Hoyolab, Some(refusal), _) => warning(text.refusal(*refusal)),
            (ImportFrom::Hoyolab, None, _) => note(text.privacy),
            (ImportFrom::Teyvat, _, Teyvat::No) if self.settings.teyvat.follow => {
                note(text.kept_token_privacy)
            }
            (ImportFrom::Teyvat, _, Teyvat::No) => note(text.token_privacy),
            (ImportFrom::Teyvat, _, Teyvat::Asking) => {
                div().text_color(theme::muted()).child(text.asking)
            }
            (ImportFrom::Teyvat, _, Teyvat::Added) => {
                div().text_color(theme::green()).child(text.added)
            }
            (ImportFrom::Teyvat, _, Teyvat::NoToken) => warning(text.no_token),
            (ImportFrom::Teyvat, _, Teyvat::Failed(failure)) => warning(text.failure(*failure)),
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
        let height = window.viewport_size().height.as_f32();
        let free = height - TITLE_BAR_HEIGHT.as_f32();
        let room = height - AROUND_STEPS;
        let panel = self
            .dialog_panel(WIDTH, text.title, Self::close_import, cx)
            .self_start()
            .mt(px(((free - HEIGHT) / 2.).max(MARGIN)))
            .child(self.import_tabs(*from, cx))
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

    fn import_tabs(&self, from: ImportFrom, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tab = |name: &'static str, to: ImportFrom| {
            chip(name, from == to)
                .flex_1()
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(open) = &mut this.import_window {
                        open.from = to;
                    }
                    cx.notify();
                }))
        };
        let tabs = vec![
            tab("HoYoLAB", ImportFrom::Hoyolab),
            tab("Teyvat.me", ImportFrom::Teyvat),
        ];
        choices("import-from", tabs)
    }

    fn hoyolab_steps(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text().map.import;
        let site = open_button("open-site", text.open_page, SITE.to_owned());
        let maps = MAPS
            .iter()
            .map(|map| self.import_map(map, true, model, cx).into_any_element());
        steps([
            (text.sign_in, vec![page_row(text.site, site)]),
            (text.copy, maps.collect()),
        ])
    }

    fn teyvat_steps(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text().map.import;
        let tokens = open_button("open-tokens", text.open_page, TOKENS.to_owned());
        let known = MAPS.iter().filter(|map| model.ticks.of(map).is_some());
        let known = known.map(|map| self.import_map(map, false, model, cx).into_any_element());
        steps([
            (text.make_token, vec![page_row(text.teyvat_page, tokens)]),
            (text.paste_token, known.collect()),
        ])
        .child(self.teyvat_follow(cx))
        .children(
            model
                .teyvat
                .points
                .has_token()
                .then(|| self.points_state(model)),
        )
    }

    /// A map: what was imported of it, and the page to copy.
    fn import_map(
        &self,
        map: &'static Map,
        page: bool,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Div {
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
        let page = page.then(|| {
            let page = ticks::page(map, self.settings.language);
            open_button(("open-map", map.scene), text.import.open_page, page)
        });
        row().child(name).children(remove).children(page)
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

    pub(super) fn ticked_words(&self, model: &Model) -> Option<Div> {
        let ticked = model.ticks.of(self.map_view.map)?;
        let day = clock(ticked.at, "%d/%m/%Y");
        let words = format!("{} {day}.", self.text().map.import.ticked_detail);
        Some(div().text_color(theme::secondary()).child(words))
    }
}
