//! Exports: writing a file, and what the game sent about the account in the GOOD format.

use aaru_core::good::{self, Part};
use aaru_core::wish_files;
use gpui_kit::component::Disableable as _;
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

/// A format of the account's panel.
struct Choice {
    name: &'static str,
    /// The tools that read it.
    purpose: &'static str,
    /// Of its buttons: none where these tools do not take a file, or a copy.
    save: Option<&'static str>,
    copy: Option<&'static str>,
    /// Start of the file's name, and its extension.
    file: (&'static str, &'static str),
    /// Nothing to export yet.
    empty: bool,
    content: fn(&Engine) -> String,
}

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
            let button = Button::new(id).ghost().small().icon(Icon::new(icon));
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

    /// On the overview: what the export holds, then to save or copy it.
    pub(super) fn export_menu(&self, cx: &mut Context<Self>) -> Div {
        let stats = cx.entity();
        div().flex_shrink_0().child(
            Popover::new("export-account")
                .anchor(Anchor::TopRight)
                .trigger(
                    Button::new("open-export")
                        .icon(Icon::new(IconName::Download))
                        .label(self.text().export.export_account),
                )
                .content(move |_, _, cx| stats.update(cx, |this, cx| this.export_panel(cx))),
        )
    }

    fn export_panel(&self, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let model = self.engine.model();
        let number = |count: usize| text.number(count as f64);
        let parts = Part::ALL.map(|part| {
            let label = match part {
                Part::Characters => text.menu.characters,
                Part::Artifacts => text.menu.artifacts,
                Part::Weapons => text.weapons,
                Part::Materials => text.export.materials,
            };
            let count = part.count(&model.roster, &ENGLISH_NAMES);
            format!("{label} {}", number(count))
        });
        let achievements = model.account.achievements.values();
        let achievements = achievements.filter(|p| p.done).count();
        let wishes = model.wishes.wishes.iter();
        let wishes = wishes.filter(|wish| wish_files::is_ready(wish)).count();
        let rewards = model.account.knows_rewards();
        drop(model);

        let good = Choice {
            name: "GOOD",
            purpose: text.export.for_good,
            save: Some(ACCOUNT.save),
            copy: Some(ACCOUNT.copy),
            file: (ACCOUNT.file, "json"),
            empty: false,
            content: |engine| ACCOUNT.content(engine),
        };
        let uiaf = Choice {
            name: "UIAF",
            purpose: text.export.for_uiaf,
            save: Some("save-uiaf"),
            copy: Some("copy-uiaf"),
            file: ("aaru-achievements", "json"),
            empty: achievements == 0,
            content: |engine| engine.model().account.uiaf(Local::now().timestamp()),
        };
        let stardb = Choice {
            name: "StarDB",
            purpose: text.export.for_stardb,
            // Its site only has a box to paste into.
            save: None,
            copy: Some("copy-stardb"),
            file: ("aaru-stardb", "json"),
            empty: achievements == 0,
            content: |engine| engine.model().account.stardb(),
        };
        let uigf = Choice {
            name: "UIGF",
            purpose: text.export.for_uigf,
            save: Some("save-uigf"),
            copy: None,
            file: ("aaru-wishes", "json"),
            empty: wishes == 0,
            content: |engine| {
                let model = engine.model();
                let now = Local::now().timestamp();
                let file = model
                    .uid
                    .map(|uid| wish_files::uigf(uid, &model.wishes, now));
                file.unwrap_or_default().0
            },
        };
        let csv = Choice {
            name: "CSV",
            purpose: text.export.for_csv,
            save: Some("save-csv"),
            copy: None,
            file: ("aaru-wishes", "csv"),
            empty: wishes == 0,
            content: |engine| wish_files::csv(&engine.model().wishes).0,
        };
        let group = |label, count: String| {
            h_flex()
                .mt(px(14.))
                .justify_between()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                .child(small_text(count))
        };
        v_flex()
            .w(px(400.))
            .child(group(text.export.gear, String::new()).mt_0())
            .child(small_text(parts.join(" · ")))
            .child(self.export_choice(good, cx))
            .child(group(text.menu.achievements, number(achievements)))
            .child(self.export_choice(uiaf, cx))
            .children((!rewards).then(|| small(text.achievements.rewards_unknown)))
            .child(self.export_choice(stardb, cx))
            .child(group(text.menu.wishes, number(wishes)))
            .child(self.export_choice(uigf, cx))
            .child(self.export_choice(csv, cx))
    }

    fn export_choice(&self, choice: Choice, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let Choice {
            file: (file, extension),
            empty,
            content,
            ..
        } = choice;
        let button = |id, icon, tip| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .tooltip(tip)
                .disabled(empty)
        };
        let save = choice.save.map(|id| {
            let (icon, tip) = self.save_state(id, text.export.save_as_file);
            button(id, icon, tip).on_click(cx.listener(move |this, _, _, cx| {
                let day = Local::now().format("%Y-%m-%d");
                let content = content(&this.engine);
                this.save_file(id, &format!("{file}-{day}.{extension}"), Some(content), cx);
            }))
        });
        let copy = choice.copy.map(|id| {
            let copied = self.copied.is_some_and(|(button, _)| button == id);
            let (icon, tip) = if copied {
                (IconName::Check, text.export.copied)
            } else {
                (IconName::Copy, text.tools.copy_address)
            };
            button(id, icon, tip).on_click(cx.listener(move |this, _, _, cx| {
                let content = content(&this.engine);
                cx.write_to_clipboard(ClipboardItem::new_string(content));
                this.copied = Some((id, Instant::now()));
                cx.notify();
            }))
        });
        // One column for each button, even where one is missing.
        let slot = || h_flex().w(px(28.)).flex_shrink_0().justify_center();
        h_flex()
            .h(px(30.))
            .child(div().w(px(64.)).flex_shrink_0().child(choice.name))
            .child(small(choice.purpose).flex_1().min_w_0().truncate())
            .child(slot().children(save))
            .child(slot().children(copy))
    }
}
