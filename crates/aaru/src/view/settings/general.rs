//! General settings, and the help.

use super::{block, choices, setting};
use crate::packager::packager;
use crate::presence::{Picture, Presence};
use crate::setup::Place;
use crate::view::*;
use crate::{alerts, setup, startup, tray};

/// Choices for `Settings::keep_fights`.
const KEEP_FIGHTS: [u32; 5] = [7, 30, 90, 365, 0];

impl Stats {
    fn play_again(&self, cx: &mut Context<Self>) -> Button {
        Button::new("introduction")
            .framed()
            .icon(Icon::new(IconName::Play))
            .label(self.text().settings.introduction_again)
            .on_click(cx.listener(|this, _, window, cx| this.play_onboarding(window, cx)))
    }

    fn trails(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = &self.text().settings;
        let switch = Toggle::new("trails")
            .checked(self.settings.trails)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.trails = *on;
                {
                    let mut model = this.engine.model();
                    model.trails = *on;
                    model.trail.cut();
                }
                this.save();
                cx.notify();
            }));
        switch.row(text.trails, Some(text.trails_detail))
    }

    pub(super) fn general(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let mut languages = Vec::new();
        for lang in Lang::ALL {
            let active = self.settings.language == lang;
            languages.push(chip(lang.name(), active).on_click(
                cx.listener(move |this, _, window, cx| this.set_language(lang, window, cx)),
            ));
        }
        let animations = Toggle::new("animations")
            .checked(self.settings.animations)
            .on_change(cx.listener(|this, on: &bool, _, cx| this.set_animations(*on, cx)));
        v_flex()
            .gap_6()
            .child(setting(
                text.settings.language,
                Some(text.settings.language_detail),
                choices("languages", languages),
            ))
            .child(animations.row(
                text.settings.animations,
                Some(text.settings.animations_detail),
            ))
            .when(tray::AVAILABLE, |this| this.child(self.background(cx)))
            .children(self.install_setting(cx))
    }

    /// Where the player goes and what they explored. What the Map page shows is chosen there.
    pub(super) fn world_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().exploration;
        v_flex().gap_6().child(self.trails(cx)).child(
            self.beyond_switch(cx)
                .row(text.beyond_setting, Some(text.beyond_detail)),
        )
    }

    pub(super) fn third_party(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let images = Toggle::new("images")
            .checked(self.settings.images)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.images = *on;
                this.engine.set_images(*on);
                this.save();
                cx.notify();
            }));
        let upcoming = Toggle::new("upcoming")
            .checked(self.settings.upcoming)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.upcoming = *on;
                this.look_for_upcoming(cx);
                this.save();
                cx.notify();
            }));
        let read_pages = Toggle::new("read-pages")
            .checked(self.settings.read_pages)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.read_pages = *on;
                this.engine.model().read_pages = *on;
                this.save();
                cx.notify();
            }));
        let stage_names = Toggle::new("stage-names")
            .checked(self.settings.stage_names)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.stage_names = *on;
                this.engine.model().set_stage_names(*on);
                this.save();
                cx.notify();
            }));
        let notebook = Toggle::new("notebook")
            .checked(self.settings.notebook)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.notebook = *on;
                this.map_view.close_players();
                this.save();
                cx.notify();
            }));
        let look_for_updates = Toggle::new("updates")
            .checked(self.settings.updates)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.updates = *on;
                this.look_for_updates(cx);
                this.save();
                cx.notify();
            }));
        let announcements = Toggle::new("announcements")
            .checked(self.settings.announcements)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.announcements = *on;
                this.look_for_announcements(cx);
                this.save();
                cx.notify();
            }));
        v_flex()
            .gap_6()
            .child(images.row(text.settings.images, Some(text.settings.images_detail)))
            .child(read_pages.row(
                text.settings.read_pages,
                Some(text.settings.read_pages_detail),
            ))
            .child(stage_names.row(
                text.settings.stage_names,
                Some(text.settings.stage_names_detail),
            ))
            .child(notebook.row(text.settings.notebook, Some(text.settings.notebook_detail)))
            .when(updates::AVAILABLE, |this| {
                let detail = if packager().is_some() {
                    text.settings.updates_packaged
                } else {
                    text.settings.updates_detail
                };
                this.child(look_for_updates.row(text.settings.updates, Some(detail)))
            })
            .child(announcements.row(
                text.settings.announcements,
                Some(text.settings.announcements_detail),
            ))
            .child(upcoming.row(
                text.settings.unreleased,
                Some(text.settings.unreleased_detail),
            ))
    }

    /// When something does not work.
    pub(super) fn help(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let report = Button::new("report")
            .framed()
            .icon(Icon::new(IconName::ExternalLink))
            .label(text.settings.report_action)
            .on_click(|_, _, cx| open_report(cx));
        let community = Button::new("community")
            .framed()
            .icon(Icon::new(IconName::ExternalLink))
            .label(text.settings.community_action)
            .on_click(|_, _, cx| cx.open_url(COMMUNITY));
        let diagnostics = self.copy_diagnostics(text.tools.copy_address, window, cx);
        v_flex()
            .gap_6()
            .child(setting(
                text.map.report,
                Some(text.settings.report_detail),
                report,
            ))
            .child(setting(
                text.settings.community,
                Some(text.settings.community_detail),
                community,
            ))
            .child(setting(
                text.settings.diagnostics,
                Some(text.settings.diagnostics_detail),
                diagnostics.framed(),
            ))
            .child(setting(
                text.settings.introduction,
                Some(text.settings.introduction_detail),
                self.play_again(cx),
            ))
    }

    /// Aaru without its window.
    fn background(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().tray;
        let present = tray::present();
        let stay = Toggle::new("tray")
            .checked(self.settings.tray)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.tray = *on;
                this.save();
                cx.notify();
            }));
        let switch = Toggle::new("startup")
            .checked(self.startup == Some(true))
            .disabled(self.startup.is_none())
            .on_change(cx.listener(|this, on: &bool, _, cx| this.set_startup(*on, cx)));
        let detail = |usual, without| if present { usual } else { without };
        v_flex()
            .gap_6()
            .child(stay.row(text.stay, Some(detail(text.stay_detail, text.stay_without))))
            .when(alerts::AVAILABLE, |this| {
                let switch = Toggle::new("alerts")
                    .checked(self.settings.alerts)
                    .on_change(cx.listener(|this, on: &bool, _, cx| {
                        this.settings.alerts = *on;
                        this.save();
                        if !*on {
                            alerts::forget();
                        }
                        cx.notify();
                    }));
                this.child(switch.row(text.alerts, Some(text.alerts_detail)))
            })
            .when(startup::available(), |this| {
                this.child(switch.row(
                    text.startup,
                    Some(detail(text.startup_detail, text.startup_without)),
                ))
            })
            .when(
                !startup::available() && setup::place() == Place::Chosen,
                |this| {
                    let off = Toggle::new("startup").disabled(true);
                    let detail = Some(self.text().setup.startup_elsewhere);
                    this.child(off.row(text.startup, detail))
                },
            )
    }

    pub(in crate::view) fn license(&self) -> impl IntoElement {
        let text = self.text().settings;
        let address = updates::REPOSITORY.trim_start_matches("https://");
        v_flex().gap_1().child(small(text.license)).child(
            h_flex()
                .gap_1()
                .flex_wrap()
                .child(small(text.source))
                .child(
                    press("source", address)
                        .text_sm()
                        .text_color(theme::accent())
                        .hover(|style| style.underline())
                        .on_click(|_, _, cx| cx.open_url(updates::REPOSITORY))
                        .child(address),
                ),
        )
    }

    fn install_setting(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !setup::AVAILABLE || packager().is_some() {
            return None;
        }
        let text = self.text().setup;
        let row = if setup::place() == Place::Anywhere {
            let install = Button::new("install")
                .framed()
                .icon(Icon::new(IconName::Download))
                .label(text.install)
                .on_click(cx.listener(|this, _, _, cx| {
                    if !restart::to_install(cx) {
                        this.error = Some(this.text().setup.game_open.into());
                        cx.notify();
                    }
                }));
            setting(text.setting, Some(text.setting_detail), install)
        } else {
            let remove = Button::new("uninstall")
                .framed()
                .icon(Icon::new(IconName::Trash))
                .label(text.remove_action)
                // Aaru stays open until the answer: the player may change their mind.
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Err(e) = setup::ask_to_uninstall() {
                        this.error = Some(format!("{} {e:#}", this.text().setup.failed));
                        cx.notify();
                    }
                }));
            setting(
                text.remove_setting,
                Some(text.remove_setting_detail),
                remove,
            )
        };
        Some(row.into_any_element())
    }

    /// Whether Aaru opens with the computer: the system knows, not our settings.
    pub(in crate::view) fn look_at_startup(&mut self, cx: &mut Context<Self>) {
        self.with_startup(startup::is_on, cx);
    }

    pub(in crate::view) fn set_startup(&mut self, on: bool, cx: &mut Context<Self>) {
        self.with_startup(move || startup::set(on).and_then(|()| startup::is_on()), cx);
    }

    /// Asks the system, which may take its time.
    fn with_startup(
        &mut self,
        ask: impl FnOnce() -> Result<bool> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let before = self.startup.take();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async { ask() }).await;
            let _ = this.update(cx, |this, cx| {
                this.startup = Some(answer.unwrap_or_else(|e| {
                    // At launch, nobody asked for anything yet.
                    match before {
                        Some(_) => this.error = Some(format!("{e:#}")),
                        None => eprintln!("opening with the computer: {e:#}"),
                    }
                    before.unwrap_or(false)
                }));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// What the figures count, and what is kept.
    pub(super) fn fight_settings(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let shields = Toggle::new("count-shields")
            .checked(self.settings.count_shields)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.count_shields = *on;
                {
                    let mut model = this.engine.model();
                    model.count = this.settings.count();
                    model.touch();
                }
                this.save();
                cx.notify();
            }));
        let timer = Toggle::new("wonderland-timer")
            .checked(self.settings.wonderland_timer)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.wonderland_timer = *on;
                {
                    let mut model = this.engine.model();
                    model.count = this.settings.count();
                    model.touch();
                }
                this.save();
                cx.notify();
            }));
        let keep = KEEP_FIGHTS.map(|days| {
            let active = self.settings.keep_fights == days;
            chip(text.days(days), active).on_click(cx.listener(move |this, _, _, cx| {
                this.settings.keep_fights = days;
                this.settings.keep_fights_chosen = true;
                this.save();
                cx.notify();
            }))
        });
        let listed = v_flex()
            .gap_4()
            .child(
                v_flex()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(text.fights.to_list),
                    )
                    .child(small(text.fights.to_list_detail)),
            )
            .child(self.listing(model, cx));
        v_flex()
            .gap_6()
            .child(listed)
            .child(shields.row(
                text.settings.count_shields,
                Some(text.settings.count_shields_detail),
            ))
            .child(timer.row(
                text.settings.wonderland_timer,
                Some(text.settings.wonderland_timer_detail),
            ))
            .child(
                v_flex()
                    .gap_2()
                    .child(block(
                        text.settings.keep_fights,
                        choices("keep-fights", keep.into()),
                    ))
                    .child(small(text.settings.keep_fights_detail)),
            )
    }

    pub(super) fn pictures(
        &self,
        id: &'static str,
        used: Picture,
        slot: fn(&mut Presence) -> &mut Picture,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut chips = Vec::new();
        for picture in Picture::ALL {
            let click = cx.listener(move |this, _, _, cx| {
                this.edit_presence(|presence| *slot(presence) = picture, cx);
            });
            chips.push(chip(self.text().picture(picture), used == picture).on_click(click));
        }
        choices(id, chips)
    }
}

/// The invite to the Discord server. Installed versions keep it: it must never be revoked.
const COMMUNITY: &str = "https://discord.gg/SxcxNnhSnj";

/// The forms to report a problem, in the browser. Nothing is sent: the user fills them in.
pub(in crate::view) fn open_report(cx: &App) {
    cx.open_url(&format!("{}/issues/new/choose", updates::REPOSITORY));
}
