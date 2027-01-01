//! The version at the bottom of the menu, its updates, and the diagnostic information.

use aaru_core::capture::report;
use aaru_core::online::github::Schedule;
use aaru_core::online::updates;
use aaru_core::wishes::wish_log;
use gpui_kit::component::button::Button;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::parts::dot;
use super::press::press_if;
use super::settings::Tab;
use super::{OFFICIAL, Stats, build};
use crate::assets::LOGO_ICON;
use crate::packager::{Packager, packager};
use crate::{overlay, restart, theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Installing {
    No,
    Running,
    /// Installed, but this is still the previous version running.
    Done,
    Failed,
    /// Not signed as it should be: nothing to open, nor to install by hand.
    Refused,
}

impl Stats {
    /// Follows the setting: looks now then every few minutes, or forgets about it.
    pub(super) fn look_for_updates(&mut self, cx: &mut Context<Self>) {
        // An update being installed stays on display.
        if !matches!(self.installing, Installing::Running | Installing::Done) {
            self.update = None;
            self.installing = Installing::No;
        }
        self.update_search = self.settings.updates.then(|| {
            cx.spawn(async move |this, cx| {
                let mut schedule = Schedule::updates();
                loop {
                    let search = cx.background_executor().spawn(async { updates::newer() });
                    let answer = search.await;
                    let wait = schedule.next(answer.is_ok());
                    let found = answer.ok().flatten();
                    let shown = this.update(cx, |this, cx| {
                        // No answer does not undo an earlier one.
                        if found.is_some() && this.installing == Installing::No {
                            this.update = found;
                            cx.notify();
                        }
                    });
                    if shown.is_err() {
                        break;
                    }
                    cx.background_executor().timer(wait).await;
                }
            })
        });
    }

    fn click_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if packager().is_some() {
            return self.open_settings(Tab::Releases, window, cx);
        }
        match self.installing {
            Installing::No => self.install_update(cx),
            Installing::Running | Installing::Refused => {}
            Installing::Done => restart::try_now(cx),
            Installing::Failed => cx.open_url(updates::PAGE),
        }
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.update.clone() else {
            return;
        };
        self.installing = Installing::Running;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let install = cx.background_executor().spawn(async move {
                let program = updates::download(&version)?;
                updates::install(restart::program()?, &program)
            });
            let installed = install.await;
            let _ = this.update(cx, |this, cx| {
                this.installing = match installed {
                    Ok(()) => Installing::Done,
                    Err(e) => {
                        eprintln!("cannot update: {e:#}");
                        report::note("Update failed", format!("{e:#}"));
                        if e.is::<updates::Refused>() {
                            Installing::Refused
                        } else {
                            Installing::Failed
                        }
                    }
                };
                if this.installing == Installing::Done {
                    restart::try_now(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Name, version and commit. A click opens the release notes or, with a newer version
    /// and its orange dot, installs it. Not if something else installed Aaru: it only tells.
    pub(super) fn build_info(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let (label, tip) = match (self.installing, &self.update) {
            (Installing::No, None) => (None, None),
            (Installing::No, Some(version)) => {
                let ready = match packager() {
                    None => text.updates.ready,
                    Some(Packager::System) => text.updates.packaged,
                    Some(Packager::Flatpak) => text.updates.flatpak,
                };
                (None, Some(format!("{ready} {version}")))
            }
            (Installing::Running, _) => (
                Some(text.updates.updating),
                Some(text.updates.updating_detail.into()),
            ),
            (Installing::Done, _) => (
                Some(text.updates.done),
                Some(text.updates.done_detail.into()),
            ),
            (Installing::Failed, _) => (
                Some(text.updates.failed),
                Some(text.updates.failed_detail.into()),
            ),
            (Installing::Refused, _) => (
                Some(text.updates.refused),
                Some(text.updates.refused_detail.into()),
            ),
        };
        let build = label.map_or_else(build, str::to_owned);
        let clickable = !matches!(self.installing, Installing::Running | Installing::Refused);
        press_if(clickable, "about", format!("Aaru {build}"))
            .h(px(if OFFICIAL { 36. } else { 50. }))
            .flex_shrink_0()
            .px_4()
            .gap_2()
            .border_t_1()
            .border_color(theme::border())
            .text_size(px(12.))
            .text_color(theme::muted())
            .child(Icon::empty().path(LOGO_ICON).size(px(14.)))
            .child(
                v_flex()
                    .flex_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().text_color(theme::secondary()).child("Aaru"))
                            .child(build),
                    )
                    .when(!OFFICIAL, |this| this.child(text.status.unofficial)),
            )
            .when(tip.is_none(), |this| {
                let notes = text.updates.release_notes;
                this.hover(|style| style.bg(theme::hover()))
                    .tooltip(move |window, cx| Tooltip::new(notes).build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_settings(Tab::Releases, window, cx);
                    }))
            })
            .when_some(tip, |this, tip| {
                this.child(dot(theme::orange()))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .when(clickable, |this| {
                        this.hover(|style| style.bg(theme::hover())).on_click(
                            cx.listener(|this, _, window, cx| this.click_update(window, cx)),
                        )
                    })
            })
    }

    /// To complete with its look. Copies what helps to understand a problem, see `report`.
    pub(super) fn copy_diagnostics(
        &self,
        label: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Button {
        let graphics = window.gpu_specs().map(|gpu| {
            let software = if gpu.is_software_emulated {
                ", software"
            } else {
                ""
            };
            let GpuSpecs {
                device_name,
                driver_name,
                driver_info,
                ..
            } = gpu;
            format!("{device_name}, {driver_name} {driver_info}{software}")
        });
        let on = |on| if on { "on" } else { "off" };
        let settings = &self.settings;
        let mut chosen = format!(
            "{}, Discord {}, tools {}, images {}",
            settings.language.name(),
            on(settings.discord),
            on(settings.tools.on),
            on(settings.images)
        );
        if overlay::AVAILABLE {
            chosen += &format!(", overlay {}", on(settings.overlay));
            chosen += &format!(", buffs {}", on(settings.shows_buffs()));
            chosen += &format!(", pity {}", on(settings.shows_pity()));
            chosen += &format!(", radiance {}", on(settings.shows_radiance()));
        }
        chosen += &format!(", OBS {}", on(settings.streaming.on));
        let content = move |_: &mut App| {
            if let Some(graphics) = &graphics {
                report::note("Graphics", graphics);
            }
            report::note("Settings", &chosen);
            let found = wish_log::finds_game();
            report::note(
                "Game folder found, for the wishes",
                if found { "yes" } else { "no" },
            );
            report::text()
        };
        self.copy_button("copy-diagnostics", label, content, cx)
    }
}
