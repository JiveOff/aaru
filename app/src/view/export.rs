//! Exports: writing a file, and what the game sent about the account in the GOOD format.

use aaru_core::good::{self, Part};
use gpui_kit::component::popover::Popover;

use super::*;

/// What a page exports: always whole lists, whatever its filters, see `Part`.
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
            Some((button, true, _)) if button == id => (IconName::Check, text.exported),
            Some((button, false, _)) if button == id => {
                (IconName::TriangleAlert, text.export_failed)
            }
            _ => (IconName::Download, label),
        }
    }

    /// Its click should end in `save_file`, with the same `id`.
    pub(super) fn save_button(&self, id: &'static str, label: &'static str) -> Button {
        let (icon, label) = self.save_state(id, label);
        Button::new(id)
            .ghost()
            .small()
            .icon(Icon::new(icon))
            .label(label)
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

    /// To save or copy what a page shows.
    pub(super) fn good_buttons(&self, what: Export, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        self.good_pair(what, [text.save_good, text.copy_good], cx)
    }

    fn good_pair(
        &self,
        what: Export,
        [save, copy]: [&'static str; 2],
        cx: &mut Context<Self>,
    ) -> Div {
        let engine = self.engine.clone();
        h_flex()
            .flex_shrink_0()
            .child(
                self.save_button(what.save, save)
                    .on_click(cx.listener(move |this, _, _, cx| this.save_good(what, cx))),
            )
            .child(self.copy_button(what.copy, copy, move |_| what.content(&engine), cx))
    }

    /// The same without their names, where there is no room.
    pub(super) fn good_icons(&self, what: Export, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let copied = self.copied.is_some_and(|(button, _)| button == what.copy);
        let button = |id, icon, tip| {
            let button = Button::new(id).ghost().small();
            button.icon(Icon::new(icon)).tooltip(tip)
        };
        let (icon, tip) = self.save_state(what.save, text.save_good);
        h_flex()
            .flex_shrink_0()
            .child(
                button(what.save, icon, tip)
                    .on_click(cx.listener(move |this, _, _, cx| this.save_good(what, cx))),
            )
            .child(
                if copied {
                    button(what.copy, IconName::Check, text.copied)
                } else {
                    button(what.copy, IconName::Copy, text.copy_good)
                }
                .on_click(cx.listener(move |this, _, _, cx| {
                    let content = what.content(&this.engine);
                    cx.write_to_clipboard(ClipboardItem::new_string(content));
                    this.copied = Some((what.copy, Instant::now()));
                    cx.notify();
                })),
            )
    }

    /// In the menu, to save the whole account.
    pub(super) fn account_heading(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let heading = menu_heading(text.account);
        if model.roster.characters.is_empty() {
            return heading;
        }
        let (icon, tip) = self.save_state(ACCOUNT.save, text.export_account);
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
                        .ghost()
                        .small()
                        .icon(Icon::new(IconName::Download))
                        .label(self.text().export),
                )
                .content(move |_, _, cx| stats.update(cx, |this, cx| this.export_panel(cx))),
        )
    }

    fn export_panel(&self, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let model = self.engine.model();
        let rows = Part::ALL.map(|part| {
            let label = match part {
                Part::Characters => text.characters,
                Part::Artifacts => text.artifacts,
                Part::Weapons => text.weapons,
                Part::Materials => text.materials,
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
                    .child(text.export_account),
            )
            .child(small(text.export_account_detail))
            .child(v_flex().my(px(10.)).children(rows))
            .child(
                self.good_pair(ACCOUNT, [text.save_as_file, text.copy_address], cx)
                    .justify_between(),
            )
    }
}
