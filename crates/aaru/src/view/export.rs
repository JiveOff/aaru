//! Exports: writing a file, and what the game sent about the account in the GOOD format.

use std::path::{Path, PathBuf};

use aaru_core::account::rarities::HiddenRarities;
use aaru_core::export::good::{self, Part};
use aaru_core::wishes::ledger::Coin;
use aaru_core::wishes::ledger_files;
use aaru_core::wishes::wish_files;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::popover::Popover;

use super::*;

/// What can be exported: always whole lists, whatever a page's filters, besides the hidden
/// rarities. See `Part`.
#[derive(Clone, Copy)]
pub(super) struct Export {
    save: &'static str,
    copy: &'static str,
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

/// The formats of the account's window, in its order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Good,
    Uiaf,
    Stardb,
    Uigf,
    Csv,
    Ledger,
}

impl Kind {
    const ALL: [Self; 6] = [
        Self::Good,
        Self::Uiaf,
        Self::Stardb,
        Self::Uigf,
        Self::Csv,
        Self::Ledger,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Good => "GOOD",
            Self::Uiaf => "UIAF",
            Self::Stardb => "StarDB",
            Self::Uigf => "UIGF",
            Self::Csv | Self::Ledger => "CSV",
        }
    }

    /// StarDB only has a box to paste achievements into, and the wish trackers only take files.
    fn can_save(self) -> bool {
        self != Self::Stardb
    }

    fn can_copy(self) -> bool {
        matches!(self, Self::Good | Self::Uiaf | Self::Stardb)
    }

    fn file(self) -> String {
        let (name, extension) = match self {
            Self::Good => (ACCOUNT.file, "json"),
            Self::Uiaf | Self::Stardb => ("aaru-achievements", "json"),
            Self::Uigf => ("aaru-wishes", "json"),
            Self::Csv => ("aaru-wishes", "csv"),
            Self::Ledger => return super::ledger::file_name(),
        };
        format!("{name}-{}.{extension}", Local::now().format("%Y-%m-%d"))
    }

    fn content(self, engine: &Engine, hidden: &HiddenRarities) -> Option<String> {
        if self == Self::Good {
            return Some(ACCOUNT.content(engine, hidden));
        }
        let now = Local::now().timestamp();
        let model = engine.model();
        Some(match self {
            Self::Good => return None,
            Self::Uiaf => model.account.uiaf(now),
            Self::Stardb => model.account.stardb(),
            Self::Uigf => wish_files::uigf(model.uid?, &model.wishes, now).0,
            Self::Csv => wish_files::csv(&model.wishes).0,
            Self::Ledger => ledger_files::csv(&model.ledger),
        })
    }
}

pub(super) struct ExportWindow {
    kind: Kind,
    focus: FocusHandle,
}

struct Held {
    parts: String,
    achievements: usize,
    wishes: usize,
    ledger: usize,
}

impl Held {
    fn has(&self, kind: Kind) -> bool {
        match kind {
            Kind::Good => true,
            Kind::Uiaf | Kind::Stardb => self.achievements > 0,
            Kind::Uigf | Kind::Csv => self.wishes > 0,
            Kind::Ledger => self.ledger > 0,
        }
    }
}

impl Export {
    fn content(self, engine: &Engine, hidden: &HiddenRarities) -> String {
        // This format requires the English names.
        good::export(&engine.model().roster, &ENGLISH_NAMES, self.parts, hidden)
    }
}

impl Stats {
    pub(super) fn save_state(
        &self,
        id: &'static str,
        label: &'static str,
    ) -> (IconName, &'static str) {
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

    pub(super) fn export_folder(&self) -> PathBuf {
        export_folder(self.settings.export_folder.as_deref())
    }

    /// The next export starts from the folder of this `file`.
    pub(super) fn keep_export_folder(&mut self, file: &Path) {
        let folder = file.parent().and_then(Path::to_str).map(String::from);
        if folder.is_some() && folder != self.settings.export_folder {
            self.settings.export_folder = folder;
            self.save();
        }
    }

    /// Asks where to save, then writes the file. No content counts as a failure.
    pub(super) fn save_file(
        &mut self,
        id: &'static str,
        name: &str,
        content: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let path = cx.prompt_for_new_path(&self.export_folder(), Some(name));
        cx.spawn(async move |this, cx| {
            let saved = match path.await {
                Ok(Ok(Some(path))) => {
                    let _ = this.update(cx, |this, _| this.keep_export_folder(&path));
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
        let content = what.content(&self.engine, &self.settings.hidden_rarities);
        self.save_file(what.save, &name, Some(content), cx);
    }

    fn copy_good(&mut self, what: Export, cx: &mut Context<Self>) {
        let content = what.content(&self.engine, &self.settings.hidden_rarities);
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
        let left_out = text.export.left_out(&self.settings.hidden_rarities);
        let stats = cx.entity();
        Popover::new(SharedString::from(format!("choose-{id}")))
            .anchor(Anchor::TopRight)
            .p(px(4.))
            .trigger(button)
            .content(move |_, _, cx| {
                v_flex().children(choices.map(|(what, label)| {
                    let stats = stats.clone();
                    let left_out = left_out.clone();
                    let left_out = left_out.filter(|_| what.parts.contains(&Part::Artifacts));
                    press(what.file, label)
                        .py(px(5.))
                        .px(px(10.))
                        .rounded(px(5.))
                        .hover(|style| style.bg(theme::hover()))
                        .on_click(cx.listener(move |menu, _, window, cx| {
                            menu.dismiss(window, cx);
                            stats.update(cx, |this, cx| run(this, what, cx));
                        }))
                        .child(v_flex().child(label).children(left_out.map(small_text)))
                }))
            })
    }

    pub(super) fn export_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new("open-export")
            .framed()
            .flex_shrink_0()
            .icon(Icon::new(IconName::Download))
            .label(self.text().export.export_account)
            .on_click(cx.listener(|this, _, window, cx| {
                let focus = cx.focus_handle();
                // For the keys.
                focus.focus(window, cx);
                let kind = Kind::Good;
                this.export_window = Some(ExportWindow { kind, focus });
                cx.notify();
            }))
    }

    fn close_export(&mut self, cx: &mut Context<Self>) {
        self.export_window = None;
        cx.notify();
    }

    fn choose_export(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.export_window {
            open.kind = kind;
            cx.notify();
        }
    }

    fn export_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(open) = &self.export_window else {
            return;
        };
        let at = Kind::ALL.iter().position(|kind| *kind == open.kind);
        let (before, after) = Kind::ALL.split_at(at.unwrap_or_default());
        let held = self.held(&self.engine.model());
        let usable = |kind: &&Kind| held.has(**kind);
        let next = match event.keystroke.key.as_str() {
            "up" => before.iter().rev().find(usable),
            "down" => after.iter().skip(1).find(usable),
            _ => None,
        };
        if let Some(next) = next {
            self.choose_export(*next, cx);
        }
    }

    fn held(&self, model: &Model) -> Held {
        let text = self.text();
        let parts = Part::ALL.map(|part| {
            let label = match part {
                Part::Characters => text.menu.characters,
                Part::Artifacts => text.menu.artifacts,
                Part::Weapons => text.weapons,
                Part::Materials => text.export.materials,
            };
            let count = part.count(
                &model.roster,
                &ENGLISH_NAMES,
                &self.settings.hidden_rarities,
            );
            format!("{label} {}", text.number(count as f64))
        });
        let achievements = model.account.achievements.values();
        let wishes = model.wishes.wishes.iter();
        Held {
            parts: parts.join(" · "),
            achievements: achievements.filter(|p| p.done).count(),
            wishes: wishes.filter(|wish| wish_files::is_ready(wish)).count(),
            ledger: Coin::ALL
                .map(|coin| model.ledger.lines(coin).len())
                .iter()
                .sum(),
        }
    }

    pub(super) fn export_window(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let ExportWindow { kind, focus } = self.export_window.as_ref()?;
        let kind = *kind;
        let text = self.text();
        let held = self.held(model);
        let number = |count: usize| text.number(count as f64);
        let group = |label, count| {
            h_flex()
                .gap_2()
                .items_baseline()
                .pb(px(4.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                .child(small_text(count))
        };
        let left_out = text.export.left_out(&self.settings.hidden_rarities);
        let mut row = |choice| self.export_row(choice, choice == kind, held.has(choice), cx);
        let formats = v_flex()
            .child(group(text.export.gear, String::new()).pb_0())
            .child(
                v_flex()
                    .pb(px(4.))
                    .child(small_text(held.parts.clone()))
                    .children(left_out.map(small_text)),
            )
            .child(row(Kind::Good))
            .child(group(text.menu.achievements, number(held.achievements)).mt(px(12.)))
            .child(row(Kind::Uiaf))
            .child(row(Kind::Stardb))
            .child(group(text.menu.wishes, number(held.wishes)).mt(px(12.)))
            .child(row(Kind::Uigf))
            .child(row(Kind::Csv))
            .child(group(text.export.currencies, number(held.ledger)).mt(px(12.)))
            .child(row(Kind::Ledger));

        let engine = self.engine.clone();
        let hidden = self.settings.hidden_rarities.clone();
        let content = move |_: &mut App| kind.content(&engine, &hidden).unwrap_or_default();
        let copy = self
            .copy_button("copy-export", text.tools.copy_address, content, cx)
            .framed()
            .disabled(!kind.can_copy());
        let save = self
            .save_button("save-export", text.export.save_as_file)
            .framed()
            .disabled(!kind.can_save())
            .on_click(cx.listener(move |this, _, _, cx| {
                let content = kind.content(&this.engine, &this.settings.hidden_rarities);
                this.save_file("save-export", &kind.file(), content, cx);
            }));
        let unknown = kind == Kind::Uiaf && !model.account.knows_rewards();
        let panel = self
            .dialog_panel(480., text.export.export_account, Self::close_export, cx)
            .child(formats)
            .children(unknown.then(|| small(text.achievements.rewards_unknown)))
            .child(h_flex().justify_end().gap_2().child(copy).child(save));
        Some(self.dialog(
            "export-window",
            focus,
            Self::close_export,
            Self::export_key,
            panel,
            cx,
        ))
    }

    fn export_row(
        &self,
        kind: Kind,
        chosen: bool,
        usable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let purpose = match kind {
            Kind::Good => text.export.for_good,
            Kind::Uiaf => text.export.for_uiaf,
            Kind::Stardb => text.export.for_stardb,
            Kind::Uigf => text.export.for_uigf,
            Kind::Csv => text.export.for_csv,
            Kind::Ledger => text.export.for_ledger,
        };
        let dot = h_flex()
            .size(px(14.))
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(if chosen {
                theme::accent()
            } else {
                theme::muted()
            })
            .when(chosen, |this| {
                this.child(div().size(px(6.)).rounded_full().bg(theme::accent()))
            });
        press_if(usable, ("format", kind as usize), kind.name())
            .w_full()
            .h(px(46.))
            .px(px(10.))
            .gap(px(12.))
            .rounded(px(CORNER))
            .when(chosen, |this| this.bg(theme::selected()))
            .when(usable && !chosen, |this| {
                this.hover(|style| style.bg(theme::hover()))
            })
            .when(!usable, |this| this.opacity(0.5))
            .when(usable, |this| {
                this.on_click(cx.listener(move |this, _, _, cx| this.choose_export(kind, cx)))
            })
            .child(dot)
            .child(
                v_flex()
                    .line_height(px(18.))
                    .child(div().font_weight(FontWeight::MEDIUM).child(kind.name()))
                    .child(small(purpose)),
            )
    }
}

/// The last one used, while it exists.
fn export_folder(last: Option<&str>) -> PathBuf {
    last.map(PathBuf::from)
        .filter(|folder| folder.is_dir())
        .or_else(|| dirs::download_dir().filter(|folder| folder.is_dir()))
        .or_else(std::env::home_dir)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::export_folder;

    #[test]
    fn exports_go_to_the_last_folder_while_it_exists() {
        let last = std::env::temp_dir();
        assert_eq!(export_folder(last.to_str()), last);
        let default = export_folder(None);
        assert_eq!(export_folder(Some("/no/such/folder")), default);
        if let Some(downloads) = dirs::download_dir().filter(|folder| folder.is_dir()) {
            assert_eq!(default, downloads);
        }
    }
}
