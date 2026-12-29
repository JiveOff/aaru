//! Exports: writing a file, and what the game sent about the account in the GOOD format.

use aaru_core::good::{self, Part};
use gpui_kit::component::popover::Popover;

use super::*;

/// What can be exported: always whole lists, whatever a page's filters, see `Part`.
#[derive(Clone, Copy)]
pub(super) struct Export {
    /// Of its buttons.
    save: &'static str,
    copy: &'static str,
    /// Start of the file's name.
    file: &'static str,
    parts: &'static [Part],
}

pub(super) const ACCOUNT: Export = Export {
    save: "save-account",
    copy: "copy-account",
    file: "aaru-account",
    parts: &Part::ALL,
};
pub(super) const CHARACTERS: Export = Export {
    save: "save-characters",
    copy: "copy-characters",
    file: "aaru-characters",
    parts: &[Part::Characters],
};
pub(super) const ARTIFACTS: Export = Export {
    save: "save-artifacts",
    copy: "copy-artifacts",
    file: "aaru-artifacts",
    parts: &[Part::Artifacts],
};
pub(super) const INVENTORY: Export = Export {
    save: "save-inventory",
    copy: "copy-inventory",
    file: "aaru-inventory",
    parts: &[Part::Weapons, Part::Materials],
};

impl Export {
    fn content(self, engine: &Engine) -> String {
        // This format requires the English names.
        good::export(&engine.model().roster, &ENGLISH_NAMES, self.parts)
    }
}

impl Stats {
    /// Icon and name of a button that saves, which tell for a while how it went.
    fn save_state(&self, id: &'static str, label: &'static str) -> (IconName, &'static str) {
        let text = self.text();
        match self.exported {
            Some((button, true, _)) if button == id => (IconName::Check, text.export.exported),
            Some((button, false, _)) if button == id => {
                (IconName::TriangleAlert, text.export.export_failed)
            }
            _ => (IconName::Download, label),
        }
    }

    /// To complete with its look. Its click should end in `save_file`, with the same `id`.
    pub(super) fn save_button(&self, id: &'static str, label: &'static str) -> Button {
        let (icon, label) = self.save_state(id, label);
        Button::new(id).icon(Icon::new(icon)).label(label)
    }

    /// Asks where to save, then writes the file. No content counts as a failure.
    pub(super) fn save_file(
        &mut self,
        id: &'static str,
        name: &str,
        content: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let folder = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&folder, Some(name));
        cx.spawn(async move |this, cx| {
            let saved = match path.await {
                Ok(Ok(Some(path))) => {
                    content.is_some_and(|content| std::fs::write(path, content).is_ok())
                }
                // Cancelled.
                Ok(Ok(None)) => return,
                _ => false,
            };
            let _ = this.update(cx, |this, cx| {
                this.exported = Some((id, saved, Instant::now()));
                cx.notify();
            });
        })
        .detach();
    }

    fn save_good(&mut self, what: Export, cx: &mut Context<Self>) {
        let name = format!("{}-{}.json", what.file, Local::now().format("%Y-%m-%d"));
        let content = what.content(&self.engine);
        self.save_file(what.save, &name, Some(content), cx);
    }

    fn copy_good(&mut self, what: Export, cx: &mut Context<Self>) {
        let content = what.content(&self.engine);
        cx.write_to_clipboard(ClipboardItem::new_string(content));
        self.copied = Some((what.copy, Instant::now()));
        cx.notify();
    }

    /// To save or copy what a page holds, or the whole account: each button asks which.
    pub(super) fn good_buttons(&self, page: Export, cx: &mut Context<Self>) -> Div {
        self.good_pair(page, |button, label| button.label(label), cx)
    }

    /// The same without their names, where there is no room.
    pub(super) fn good_icons(&self, page: Export, cx: &mut Context<Self>) -> Div {
        self.good_pair(page, |button, label| button.tooltip(label), cx)
    }

    fn good_pair(
        &self,
        page: Export,
        name: fn(Button, &'static str) -> Button,
        cx: &mut Context<Self>,
    ) -> Div {
        let text = self.text();
        // The last one used tells how it went.
        let used = |id| self.exported.is_some_and(|(button, ..)| button == id);
        let saved = if used(ACCOUNT.save) { ACCOUNT } else { page };
        let save = self.save_state(saved.save, text.export.save_good);
        let copied = self.copied.map(|(button, _)| button);
        let copy = if copied.is_some_and(|id| [page.copy, ACCOUNT.copy].contains(&id)) {
            (IconName::Check, text.export.copied)
        } else {
            (IconName::Copy, text.export.copy_good)
        };
        let button = |id: &'static str, (icon, label)| {
            let button = Button::new(id).quiet().icon(Icon::new(icon));
            name(button, label)
        };
        h_flex()
            .flex_shrink_0()
            .child(self.good_choice(
                page.save,
                button(page.save, save),
                page,
                Self::save_good,
                cx,
            ))
            .child(self.good_choice(
                page.copy,
                button(page.copy, copy),
                page,
                Self::copy_good,
                cx,
            ))
    }

    /// Under a button: only the page, or the whole account.
    fn good_choice(
        &self,
        id: &'static str,
        button: Button,
        page: Export,
        run: fn(&mut Self, Export, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let only = match page.parts {
            [Part::Characters] => text.export.only_characters,
            [Part::Artifacts] => text.export.only_artifacts,
            _ => text.export.only_inventory,
        };
        let choices = [(page, only), (ACCOUNT, text.export.whole_account)];
        let stats = cx.entity();
        Popover::new(SharedString::from(format!("choose-{id}")))
            .anchor(Anchor::TopRight)
            .p(px(4.))
            .trigger(button)
            .content(move |_, _, cx| {
                v_flex().children(choices.map(|(what, label)| {
                    let stats = stats.clone();
                    press(what.file, label)
                        .h(px(30.))
                        .px(px(10.))
                        .rounded(px(5.))
                        .hover(|style| style.bg(theme::hover()))
                        .on_click(cx.listener(move |menu, _, window, cx| {
                            menu.dismiss(window, cx);
                            stats.update(cx, |this, cx| run(this, what, cx));
                        }))
                        .child(label)
                }))
            })
    }

    /// In the menu, to save the whole account.
    pub(super) fn account_heading(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let heading = menu_heading(text.export.account);
        if model.roster.characters.is_empty() {
            return heading;
        }
        let (icon, tip) = self.save_state(ACCOUNT.save, text.export.export_account);
        heading.justify_between().child(
            heading_button("export-all", icon, false, tip)
                .on_click(cx.listener(|this, _, _, cx| this.save_good(ACCOUNT, cx))),
        )
    }

    /// On the overview: what the export holds, then to save or copy it.
    pub(super) fn export_menu(&self, cx: &mut Context<Self>) -> Div {
        let stats = cx.entity();
        div().flex_shrink_0().child(
            Popover::new("export-account")
                .anchor(Anchor::TopRight)
                .trigger(
                    Button::new("open-export")
                        .solid()
                        .icon(Icon::new(IconName::Download))
                        .label(self.text().wishes.export),
                )
                .content(move |_, _, cx| stats.update(cx, |this, cx| this.export_panel(cx))),
        )
    }

    fn export_panel(&self, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let engine = self.engine.clone();
        let model = self.engine.model();
        let rows = Part::ALL.map(|part| {
            let label = match part {
                Part::Characters => text.menu.characters,
                Part::Artifacts => text.menu.artifacts,
                Part::Weapons => text.weapons,
                Part::Materials => text.export.materials,
            };
            let count = part.count(&model.roster, &ENGLISH_NAMES);
            h_flex()
                .h(px(26.))
                .justify_between()
                .child(div().text_color(theme::secondary()).child(label))
                .child(text.number(count as f64))
        });
        v_flex()
            .w(px(290.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text.export.export_account),
            )
            .child(small(text.export.export_detail))
            .child(v_flex().my(px(10.)).children(rows))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        self.save_button(ACCOUNT.save, text.export.save_as_file)
                            .solid()
                            .on_click(cx.listener(|this, _, _, cx| this.save_good(ACCOUNT, cx))),
                    )
                    .child(
                        self.copy_button(
                            ACCOUNT.copy,
                            text.tools.copy_address,
                            move |_| ACCOUNT.content(&engine),
                            cx,
                        )
                        .solid(),
                    ),
            )
    }
}
