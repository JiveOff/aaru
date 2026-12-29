//! Settings page: sections on the left, content on the right.

use crate::presence::{Card, Line, Picture, Piece, Presence, Visual};

use gpui_kit::component::Disableable as _;

use super::*;
use crate::overlay::buffs::Ring;
use crate::overlay::nearby::{Chests, RANGES, Shape};
use crate::setup::{self, Place};
use crate::{startup, tray};

pub(super) const MENU_WIDTH: f32 = 200.;
const CONTENT_WIDTH: f32 = 640.;
pub(super) const PADDING: f32 = 32.;
/// Choices for `Settings::keep_fights`.
const KEEP_FIGHTS: [u32; 5] = [7, 30, 90, 365, 0];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    General,
    Fights,
    World,
    Overlay,
    Discord,
    ThirdParty,
    Tools,
    Help,
    Credits,
}

impl Tab {
    /// In the order of the menu.
    const MENU: [Self; 9] = [
        Self::General,
        Self::Fights,
        Self::World,
        Self::Overlay,
        Self::Discord,
        Self::ThirdParty,
        Self::Tools,
        Self::Help,
        Self::Credits,
    ];

    const fn icon(self) -> IconName {
        match self {
            Self::General => IconName::Settings,
            Self::Fights => IconName::Swords,
            Self::World => IconName::Map,
            Self::Overlay => IconName::Layers,
            Self::Discord => IconName::MapPin,
            Self::ThirdParty => IconName::Globe,
            Self::Tools => IconName::Link,
            Self::Help => IconName::LifeBuoy,
            Self::Credits => IconName::Heart,
        }
    }

    const fn label(self, text: &Text) -> &'static str {
        match self {
            Self::General => text.settings.general,
            Self::Fights => text.menu.fights,
            Self::World => text.menu.world,
            Self::Overlay => text.overlay.tab,
            Self::Discord => text.discord.presence,
            Self::ThirdParty => text.settings.third_party,
            Self::Tools => text.settings.tools,
            Self::Help => text.settings.help,
            Self::Credits => text.settings.credits,
        }
    }
}

/// A piece being dragged, also what is drawn under the mouse.
#[derive(Clone, Copy)]
struct DraggedPiece {
    piece: Piece,
    line: Line,
    label: &'static str,
}

impl Render for DraggedPiece {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        chip(self.label, true)
    }
}

impl Stats {
    pub(super) fn settings_page(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let content = match self.tab {
            Tab::General => self.general(cx).into_any_element(),
            Tab::Fights => self.fight_settings(cx).into_any_element(),
            Tab::World => self.world_settings(cx).into_any_element(),
            Tab::Overlay => self.overlay(model, cx).into_any_element(),
            Tab::Discord => self.discord(model, cx).into_any_element(),
            Tab::ThirdParty => self.third_party(cx).into_any_element(),
            Tab::Tools => self.tools(model, cx).into_any_element(),
            Tab::Help => self.help(window, cx).into_any_element(),
            Tab::Credits => self.credits().into_any_element(),
        };
        // The small screen and the two columns deserve the room.
        let width = match self.tab {
            Tab::Overlay | Tab::Tools => placement::WIDTH,
            _ => CONTENT_WIDTH,
        };
        h_flex()
            .size_full()
            .items_start()
            .child(
                v_flex()
                    .w(px(MENU_WIDTH))
                    .h_full()
                    .flex_shrink_0()
                    .border_r_1()
                    .border_color(theme::border())
                    .child(page_header(text.menu.settings.into()).pl_4())
                    .child(
                        v_flex()
                            .p_2()
                            .gap(px(2.))
                            .children(Tab::MENU.map(|tab| self.tab(tab, cx))),
                    ),
            )
            .child(
                div().flex_1().min_w_0().h_full().child(
                    v_flex()
                        .size_full()
                        .px(px(PADDING))
                        .py_6()
                        .child(
                            v_flex()
                                .w_full()
                                .max_w(px(width))
                                .gap_6()
                                .child(slide(self.blocks().step(0), content))
                                .children(self.error.as_ref().map(|error| {
                                    div()
                                        .text_color(theme::red())
                                        .child(format!("{} ({error})", text.settings.not_saved))
                                })),
                        )
                        .overflow_y_scrollbar(),
                ),
            )
            .into_any_element()
    }

    fn tab(&self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active = self.tab == tab;
        let label = tab.label(self.text());
        menu_row(label, label, menu_icon(tab.icon()), active)
            .on_click(cx.listener(move |this, _, _, cx| this.turn_to(tab, cx)))
            .child(label)
    }

    fn turn_to(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.watched.changing_key = false;
            self.change_blocks();
        }
        cx.notify();
    }

    /// From anywhere, at one of the sections.
    pub(super) fn open_settings(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to(tab, cx);
        self.go(Page::Settings, window, cx);
    }

    fn play_again(&self, cx: &mut Context<Self>) -> Button {
        Button::new("introduction")
            .small()
            .label(self.text().settings.introduction_again)
            .on_click(cx.listener(|this, _, window, cx| this.play_onboarding(window, cx)))
    }

    fn trails(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = &self.text().settings;
        let switch = Switch::new("trails")
            .accessibility_label(text.trails)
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
        setting(text.trails, Some(text.trails_detail), switch)
    }

    fn general(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let mut languages = Vec::new();
        for lang in Lang::ALL {
            let active = self.settings.language == lang;
            languages.push(chip(lang.name(), active).on_click(
                cx.listener(move |this, _, window, cx| this.set_language(lang, window, cx)),
            ));
        }
        let animations = Switch::new("animations")
            .accessibility_label(text.settings.animations)
            .checked(self.settings.animations)
            .on_change(cx.listener(|this, on: &bool, _, cx| this.set_animations(*on, cx)));
        v_flex()
            .gap_6()
            .child(setting(
                text.settings.language,
                Some(text.settings.language_detail),
                choices("languages", languages),
            ))
            .child(setting(
                text.settings.animations,
                Some(text.settings.animations_detail),
                animations,
            ))
            .when(tray::AVAILABLE, |this| this.child(self.background(cx)))
            .children(self.install_setting(cx))
    }

    /// Where the player goes and what they explored. What the Map page shows is chosen there.
    fn world_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().exploration;
        v_flex().gap_6().child(self.trails(cx)).child(setting(
            text.beyond_setting,
            Some(text.beyond_detail),
            self.beyond_switch(cx),
        ))
    }

    /// All that Aaru asks to websites by itself.
    fn third_party(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let images = Switch::new("images")
            .accessibility_label(text.settings.images)
            .checked(self.settings.images)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.images = *on;
                this.engine.set_images(*on);
                this.save();
                cx.notify();
            }));
        let upcoming = Switch::new("upcoming")
            .accessibility_label(text.settings.unreleased)
            .checked(self.settings.upcoming)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.upcoming = *on;
                this.look_for_upcoming(cx);
                this.save();
                cx.notify();
            }));
        let look_for_updates = Switch::new("updates")
            .accessibility_label(text.settings.updates)
            .checked(self.settings.updates)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.updates = *on;
                this.look_for_updates(cx);
                this.save();
                cx.notify();
            }));
        let announcements = Switch::new("announcements")
            .accessibility_label(text.settings.announcements)
            .checked(self.settings.announcements)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.announcements = *on;
                this.look_for_announcements(cx);
                this.save();
                cx.notify();
            }));
        v_flex()
            .gap_6()
            .child(setting(
                text.settings.images,
                Some(text.settings.images_detail),
                images,
            ))
            .when(updates::AVAILABLE, |this| {
                this.child(setting(
                    text.settings.updates,
                    Some(text.settings.updates_detail),
                    look_for_updates,
                ))
            })
            .child(setting(
                text.settings.announcements,
                Some(text.settings.announcements_detail),
                announcements,
            ))
            .child(setting(
                text.settings.unreleased,
                Some(text.settings.unreleased_detail),
                upcoming,
            ))
    }

    /// When something does not work.
    fn help(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let report = Button::new("report")
            .outline()
            .label(text.settings.report_action)
            .on_click(|_, _, cx| open_report(cx));
        let diagnostics = self.copy_diagnostics(text.tools.copy_address, window, cx);
        v_flex()
            .gap_6()
            .child(setting(
                text.map.report,
                Some(text.settings.report_detail),
                report,
            ))
            .child(setting(
                text.settings.diagnostics,
                Some(text.settings.diagnostics_detail),
                diagnostics,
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
        let stay = Switch::new("tray")
            .accessibility_label(text.stay)
            .checked(self.settings.tray)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.tray = *on;
                this.save();
                cx.notify();
            }));
        let switch = Switch::new("startup")
            .accessibility_label(text.startup)
            .checked(self.startup == Some(true))
            .disabled(self.startup.is_none())
            .on_change(cx.listener(|this, on: &bool, _, cx| this.set_startup(*on, cx)));
        let detail = |usual, without| if present { usual } else { without };
        v_flex()
            .gap_6()
            .child(setting(
                text.stay,
                Some(detail(text.stay_detail, text.stay_without)),
                stay,
            ))
            .when(startup::available(), |this| {
                this.child(setting(
                    text.startup,
                    Some(detail(text.startup_detail, text.startup_without)),
                    switch,
                ))
            })
            .when(
                !startup::available() && setup::place() == Place::Chosen,
                |this| {
                    let off = Switch::new("startup")
                        .accessibility_label(text.startup)
                        .disabled(true);
                    let detail = Some(self.text().setup.startup_elsewhere);
                    this.child(setting(text.startup, detail, off))
                },
            )
    }

    /// Whose Aaru is, and where its source code can be read.
    pub(super) fn license(&self) -> impl IntoElement {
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

    /// To install Aaru, or to remove it.
    fn install_setting(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !setup::AVAILABLE {
            return None;
        }
        let text = self.text().setup;
        let row = if setup::place() == Place::Anywhere {
            let install = Button::new("install")
                .outline()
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
                .outline()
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
    pub(super) fn look_at_startup(&mut self, cx: &mut Context<Self>) {
        self.with_startup(startup::is_on, cx);
    }

    pub(super) fn set_startup(&mut self, on: bool, cx: &mut Context<Self>) {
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
    fn fight_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let shields = Switch::new("count-shields")
            .accessibility_label(text.settings.count_shields)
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
        let timer = Switch::new("wonderland-timer")
            .accessibility_label(text.settings.wonderland_timer)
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
                this.save();
                cx.notify();
            }))
        });
        v_flex()
            .gap_6()
            .child(setting(
                text.settings.count_shields,
                Some(text.settings.count_shields_detail),
                shields,
            ))
            .child(setting(
                text.settings.wonderland_timer,
                Some(text.settings.wonderland_timer_detail),
                timer,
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

    /// Over the game, the DPS, the buffs and the chests have one switch each. OBS has the DPS,
    /// and the two others if they are on. The choices of the DPS are the same for both: they
    /// go under OBS when it is the only one.
    fn overlay(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let streaming = self.settings.streaming.on;
        let over_game = overlay::AVAILABLE && self.settings.overlay;
        let others = streaming || overlay::AVAILABLE;
        let any = streaming || overlay::AVAILABLE && self.settings.over_game();
        let shown = self.overlay_switch(cx);
        #[cfg(target_os = "linux")]
        let detail = if self.settings.over_game() && overlay::linux::needs_restart() {
            text.overlay.restart
        } else {
            text.overlay.detail
        };
        #[cfg(not(target_os = "linux"))]
        let detail = text.overlay.detail;
        v_flex()
            .gap_6()
            .when(overlay::AVAILABLE, |this| {
                let fights = over_game.then(|| self.fight_elements(cx));
                this.child(with_choices(
                    setting(text.overlay.name, Some(detail), shown),
                    fights.unwrap_or_default(),
                ))
            })
            .when(others, |this| {
                this.child(self.active_buffs(cx))
                    .child(self.nearby_chests(cx))
            })
            .child(self.streaming(!over_game, cx))
            .when(any, |this| {
                this.child(div().h(px(1.)).bg(theme::border()))
                    .child(self.placement(model, cx))
            })
    }

    /// What goes along with the DPS.
    pub(super) fn fight_elements(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        let training = Switch::new("overlay-training")
            .accessibility_label(text.overlay.training)
            .checked(self.settings.overlay_training)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_training = *on;
                this.save();
                cx.notify();
            }));
        let log = Switch::new("overlay-log")
            .accessibility_label(text.overlay.log)
            .checked(self.settings.overlay_log)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_log = *on;
                this.save();
                cx.notify();
            }));
        let training = setting(
            text.overlay.training,
            Some(text.overlay.training_detail),
            training,
        );
        let log = setting(text.overlay.log, Some(text.overlay.log_detail), log);
        let mut rows = Vec::new();
        rows.extend(TRAINING.then(|| training.into_any_element()));
        rows.push(log.into_any_element());
        rows
    }

    fn active_buffs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let buffs = Switch::new("overlay-buffs")
            .accessibility_label(text.overlay.buffs)
            .checked(self.settings.shows_buffs())
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_buffs = Some(*on);
                this.save();
                cx.notify();
            }));
        let amounts = Switch::new("overlay-buff-amounts")
            .accessibility_label(text.overlay.buff_amounts)
            .checked(self.settings.overlay_buff_amounts)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_buff_amounts = *on;
                this.save();
                cx.notify();
            }));
        let rings = [Ring::Element, Ring::Time]
            .into_iter()
            .zip(text.overlay.buff_rings);
        let rings = rings.map(|(ring, name)| {
            let chosen = self.settings.overlay_buff_ring == ring;
            chip(name, chosen).on_click(cx.listener(move |this, _, _, cx| {
                this.settings.overlay_buff_ring = ring;
                this.save();
                cx.notify();
            }))
        });
        let rings = choices("buff-ring", rings.collect());
        let mut rows = Vec::new();
        if self.settings.shows_buffs() {
            rows = vec![
                setting(
                    text.overlay.buff_amounts,
                    Some(text.overlay.buff_amounts_detail),
                    amounts,
                )
                .into_any_element(),
                setting(
                    text.overlay.buff_ring,
                    Some(text.overlay.buff_ring_detail),
                    div().flex_shrink_0().child(rings),
                )
                .into_any_element(),
            ];
        }
        with_choices(
            setting(text.overlay.buffs, Some(text.overlay.buffs_detail), buffs),
            rows,
        )
    }

    /// Behind the radar and the guide of a route.
    fn map_choice(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let map = Switch::new("overlay-map")
            .accessibility_label(text.overlay.map)
            .checked(self.settings.overlay_map)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_map = *on;
                this.save();
                cx.notify();
            }));
        let choice = || setting(text.overlay.map, Some(text.overlay.map_detail), map);
        self.settings.images.then(choice)
    }

    fn nearby_chests(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().overlay;
        let chosen = self.settings.overlay_chests;
        let shapes = Shape::ALL.map(|shape| {
            chip(text.shape(shape), chosen.shape == shape).on_click(cx.listener(
                move |this, _, _, cx| this.edit_chests(|chests| chests.shape = shape, cx),
            ))
        });
        let ranges = RANGES.map(|range| {
            chip(format!("{range} m"), chosen.range == range).on_click(cx.listener(
                move |this, _, _, cx| this.edit_chests(|chests| chests.range = range, cx),
            ))
        });
        let in_fights = Switch::new("chests-in-fights")
            .accessibility_label(text.chests_in_fights)
            .checked(chosen.in_fights)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_chests(|chests| chests.in_fights = on, cx);
            }));
        let map = self.map_choice(cx);
        let switch = self.chests_switch(cx);
        let choice = |title, detail, control| {
            setting(title, Some(detail), div().flex_shrink_0().child(control))
        };
        let mut rows = Vec::new();
        if chosen.on {
            rows = vec![
                choice(
                    text.chests_shape,
                    text.chests_shape_detail,
                    choices("chests-shape", shapes.into()),
                )
                .into_any_element(),
                choice(
                    text.chests_range,
                    text.chests_range_detail,
                    choices("chests-range", ranges.into()),
                )
                .into_any_element(),
                setting(text.chests_in_fights, None, in_fights).into_any_element(),
            ];
            rows.extend(map.map(IntoElement::into_any_element));
        }
        with_choices(setting(text.chests, Some(text.chests_detail), switch), rows)
    }

    fn edit_chests(&mut self, edit: impl FnOnce(&mut Chests), cx: &mut Context<Self>) {
        edit(&mut self.settings.overlay_chests);
        self.save();
        cx.notify();
    }

    pub(super) fn set_discord(&mut self, on: bool) {
        self.settings.discord = on;
        {
            let mut model = self.engine.model();
            model.discord = on && model.status != Status::Replay;
            model.touch();
        }
        self.save();
    }

    fn discord(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let replay = model.status == Status::Replay;
        let detail = if replay {
            text.settings.show_zone_replay
        } else {
            text.settings.show_zone_detail
        };
        let shown = &self.settings.presence;
        let switch = Switch::new("discord")
            .accessibility_label(text.discord.show_on_discord)
            .checked(self.settings.discord)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.set_discord(*on);
                cx.notify();
            }));
        let time = Switch::new("time")
            .accessibility_label(text.discord.play_time)
            .checked(shown.time)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_presence(|p| p.time = on, cx);
            }));
        let favorite = [shown.large, shown.small].contains(&Picture::Favorite);
        v_flex()
            .gap_6()
            .child(setting(text.discord.show_on_discord, Some(detail), switch))
            .child(self.discord_card(model))
            .child(block(
                text.discord.first_line,
                self.pieces("first", Line::First, cx),
            ))
            .child(
                v_flex()
                    .gap_2()
                    .child(block(
                        text.discord.second_line,
                        self.pieces("second", Line::Second, cx),
                    ))
                    .child(small(text.discord.lines_detail)),
            )
            .child(block(
                text.discord.large_image,
                self.pictures("large", shown.large, |p| &mut p.large, cx),
            ))
            .child(block(
                text.discord.small_image,
                self.pictures("small", shown.small, |p| &mut p.small, cx),
            ))
            .when(favorite, |this| {
                this.child(block(text.discord.favorite, self.favorites(model, cx)))
            })
            .child(setting(text.discord.play_time, None, time))
    }

    fn edit_presence(&mut self, edit: impl FnOnce(&mut Presence), cx: &mut Context<Self>) {
        edit(&mut self.settings.presence);
        {
            let mut model = self.engine.model();
            model.presence = self.settings.presence.clone();
            model.touch();
        }
        self.save();
        cx.notify();
    }

    /// The pieces of the line in their order, then the others. Clicking adds or
    /// removes, dragging moves.
    fn pieces(&self, id: &'static str, line: Line, cx: &mut Context<Self>) -> impl IntoElement {
        let used = self.settings.presence.line(line);
        let others = Piece::ALL.into_iter().filter(|p| !used.contains(p));
        let mut chips = Vec::new();
        for piece in used.iter().copied().chain(others) {
            let label = self.text().piece(piece);
            let dragged = DraggedPiece { piece, line, label };
            chips.push(
                chip(label, used.contains(&piece))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_presence(|p| p.toggle(line, piece), cx);
                    }))
                    .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| *dragged))
                    .drag_over::<DraggedPiece>(|style, _, _, _| {
                        style.bg(theme::accent().opacity(0.35))
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedPiece, _, cx| {
                        this.drop_piece(*dragged, line, Some(piece), cx);
                    })),
            );
        }
        choices(id, chips)
            .drag_over::<DraggedPiece>(|style, _, _, _| style.border_color(theme::accent()))
            .on_drop(cx.listener(move |this, dragged: &DraggedPiece, _, cx| {
                this.drop_piece(*dragged, line, None, cx);
            }))
    }

    fn drop_piece(
        &mut self,
        dragged: DraggedPiece,
        line: Line,
        target: Option<Piece>,
        cx: &mut Context<Self>,
    ) {
        self.edit_presence(
            |p| p.move_piece(dragged.piece, dragged.line, line, target),
            cx,
        );
    }

    fn pictures(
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

    fn favorites(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.presence.favorite;
        let mut faces = Vec::new();
        for character in &model.roster.characters {
            let avatar = character.avatar;
            faces.push(
                press(("favorite", avatar), self.names.avatar(avatar))
                    .p(px(2.))
                    .rounded_full()
                    .border_2()
                    .border_color(if chosen == Some(avatar) {
                        theme::accent()
                    } else {
                        theme::border().opacity(0.)
                    })
                    .hover(|style| style.bg(theme::hover()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_presence(|p| p.favorite = Some(avatar), cx);
                    }))
                    .child(portrait(avatar, 36.)),
            );
        }
        h_flex().flex_wrap().gap(px(2.)).children(faces)
    }

    /// What others will see, with current data.
    fn discord_card(&self, model: &Model) -> impl IntoElement {
        let text = self.text();
        let card = Card::new(model, text);
        // Game closed: the names of the chosen pieces instead of their values.
        let empty = card.first.is_none();
        let names = |pieces: &[Piece]| {
            let names: Vec<_> = pieces.iter().map(|p| text.piece(*p)).collect();
            (empty && !names.is_empty()).then(|| names.join(" · "))
        };
        let shown = &self.settings.presence;
        let line = |value: Option<String>| {
            value.map(|value| {
                div()
                    .truncate()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .when(empty, |this| this.text_color(theme::muted()))
                    .child(value)
            })
        };
        let image = |visual: &Visual, size: f32| {
            picture(visual.folder, &visual.file)
                .size(px(size))
                .object_fit(ObjectFit::Cover)
        };
        let elapsed = model
            .since
            .map_or(0, |since| (Local::now().timestamp() - since).max(0));
        v_flex()
            .w(px(360.))
            .p_4()
            .gap_3()
            .rounded(px(10.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .when(!self.settings.discord, |this| this.opacity(0.5))
            .child(small(text.discord.preview))
            .child(activity(
                card.large.as_ref().map(|large| image(large, 68.)),
                card.small.as_ref().map(|small| image(small, 24.)),
                [
                    line(card.first.or_else(|| names(&shown.first))),
                    line(card.second.or_else(|| names(&shown.second))),
                ],
                shown.time.then_some(elapsed),
            ))
    }
}

/// An activity as Discord shows it: a large image with a small one on its corner,
/// two lines, and for how many seconds.
pub(super) fn activity(
    large: Option<Arriving>,
    small: Option<Arriving>,
    lines: [Option<Div>; 2],
    elapsed: Option<i64>,
) -> Div {
    let small = small.map(|small| {
        div()
            .absolute()
            .right_0()
            .bottom_0()
            .size(px(28.))
            .rounded_full()
            .overflow_hidden()
            .border_2()
            .border_color(theme::raised())
            .bg(theme::selected())
            .child(small.rounded_full())
    });
    h_flex()
        .gap_3()
        .items_center()
        .children(large.map(|large| {
            div()
                .relative()
                .size(px(72.))
                .flex_shrink_0()
                .child(
                    div()
                        .size(px(68.))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(theme::selected())
                        .child(large),
                )
                .children(small)
        }))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Aaru"))
                .children(lines.into_iter().flatten())
                .children(elapsed.map(|elapsed| {
                    div()
                        .text_size(px(12.))
                        .text_color(theme::green())
                        .child(format!("{}:{:02}", elapsed / 60, elapsed % 60))
                })),
        )
}

/// The forms to report a problem, in the browser. Nothing is sent: the user fills them in.
pub(super) fn open_report(cx: &App) {
    cx.open_url(&format!("{}/issues/new/choose", updates::REPOSITORY));
}

/// A setting and its control, on one row.
pub(super) fn setting(
    title: &'static str,
    detail: Option<&'static str>,
    control: impl IntoElement,
) -> impl IntoElement {
    h_flex()
        .justify_between()
        .gap_4()
        .child(
            v_flex()
                .min_w_0()
                .child(div().font_weight(FontWeight::MEDIUM).child(title))
                .children(detail.map(small)),
        )
        .child(control)
}

/// A setting, and under it those that only matter once it is on, along a line. Without any,
/// the setting alone.
pub(super) fn with_choices(setting: impl IntoElement, rows: Vec<AnyElement>) -> impl IntoElement {
    let under = (!rows.is_empty()).then(|| {
        v_flex()
            .gap_4()
            .ml_2()
            .pl_4()
            .border_l_2()
            .border_color(theme::border())
            .children(rows)
    });
    v_flex().gap_4().child(setting).children(under)
}

/// A setting whose choices take the full width.
pub(super) fn block(title: &'static str, content: impl IntoElement) -> impl IntoElement {
    v_flex()
        .gap_2()
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(content)
}

/// `id` avoids mixing up two choices with the same name.
pub(super) fn choices(id: &'static str, chips: Vec<Press>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_wrap()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(7.))
        .border_1()
        .border_color(theme::border())
        .children(chips)
}
