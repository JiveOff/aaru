//! Settings page: sections on the left, content on the right.

use crate::presence::{Card, Line, Picture, Piece, Presence, Visual};

use super::*;
use crate::overlay::buffs::Ring;
use crate::overlay::layout::{Element as Part, Scene};
use crate::overlay::nearby::{Chests, RANGES, Shape};
use crate::setup::{self, Place};
use crate::{startup, tray};

pub(super) const MENU_WIDTH: f32 = 200.;
/// Any wider, and the eye loses which switch goes with which words.
pub(super) const CONTENT_WIDTH: f32 = 640.;
/// The two columns of the WebSocket.
const TOOLS_WIDTH: f32 = 1040.;
pub(super) const PADDING: f32 = 32.;
/// Choices for `Settings::keep_fights`.
const KEEP_FIGHTS: [u32; 5] = [7, 30, 90, 365, 0];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    General,
    Fights,
    World,
    Sessions,
    Overlay,
    Discord,
    ThirdParty,
    Teyvat,
    Tools,
    Releases,
    Help,
    Credits,
}

impl Tab {
    /// In the order of the menu.
    pub(super) const MENU: [Self; 12] = [
        Self::General,
        Self::Fights,
        Self::World,
        Self::Sessions,
        Self::Overlay,
        Self::Discord,
        Self::ThirdParty,
        Self::Teyvat,
        Self::Tools,
        Self::Releases,
        Self::Help,
        Self::Credits,
    ];

    const fn icon(self) -> IconName {
        match self {
            Self::General => IconName::Settings,
            Self::Fights => IconName::Swords,
            Self::World => IconName::Map,
            Self::Sessions => IconName::Clock,
            Self::Overlay => IconName::Layers,
            Self::Discord => IconName::MapPin,
            Self::ThirdParty => IconName::Globe,
            Self::Teyvat => IconName::CloudUpload,
            Self::Tools => IconName::Link,
            Self::Releases => IconName::FileText,
            Self::Help => IconName::LifeBuoy,
            Self::Credits => IconName::Heart,
        }
    }

    const fn label(self, text: &Text) -> &'static str {
        match self {
            Self::General => text.settings.general,
            Self::Fights => text.menu.fights,
            Self::World => text.menu.world,
            Self::Sessions => text.sessions.title,
            Self::Overlay => text.overlay.tab,
            Self::Discord => text.discord.presence,
            Self::ThirdParty => text.settings.third_party,
            Self::Teyvat => "Teyvat.me",
            Self::Tools => text.settings.tools,
            Self::Releases => text.updates.release_notes,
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
            Tab::Fights => self.fight_settings(model, cx).into_any_element(),
            Tab::World => self.world_settings(cx).into_any_element(),
            Tab::Sessions => self.sessions(model, cx).into_any_element(),
            Tab::Overlay => self.overlay(model, window, cx).into_any_element(),
            Tab::Discord => self.discord(model, cx).into_any_element(),
            Tab::ThirdParty => self.third_party(cx).into_any_element(),
            Tab::Teyvat => self.teyvat(model, cx).into_any_element(),
            Tab::Tools => self.tools(model, cx).into_any_element(),
            Tab::Releases => self.releases_page(cx).into_any_element(),
            Tab::Help => self.help(window, cx).into_any_element(),
            Tab::Credits => self.credits().into_any_element(),
        };
        // The small screen and the two columns deserve the room.
        let width = match self.tab {
            Tab::Overlay => placement::WIDTH,
            Tab::Tools => TOOLS_WIDTH,
            _ => CONTENT_WIDTH,
        };
        let content = v_flex()
            .w_full()
            .max_w(px(width))
            .flex_shrink_0()
            .gap_6()
            .child(slide(self.blocks().step(0), content))
            .children(self.error.as_ref().map(|error| {
                div()
                    .text_color(theme::red())
                    .child(format!("{} ({error})", text.settings.not_saved))
            }));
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
                            .id("tabs")
                            .p_2()
                            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                                if !over {
                                    this.point_at_tab(None, cx);
                                }
                            }))
                            .child(
                                v_flex()
                                    .relative()
                                    .gap(px(MENU_GAP))
                                    .child(self.tab_marks())
                                    .children(Tab::MENU.map(|tab| self.tab(tab, cx))),
                            ),
                    ),
            )
            .child(div().relative().flex_1().min_w_0().h_full().map(|this| {
                let page = v_flex().size_full().px(px(PADDING)).py_6().child(content);
                if self.tab != Tab::Overlay {
                    return this.child(page.overflow_y_scrollbar());
                }
                // A click on the small screen moves the page.
                self.travel(window);
                let scroll = &self.placement.scroll;
                let page = page.id("overlay").overflow_y_scroll().track_scroll(scroll);
                this.child(page).vertical_scrollbar(scroll)
            }))
            .into_any_element()
    }

    fn tab(&self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active = self.tab == tab;
        let label = tab.label(self.text());
        menu_line(label, label, menu_icon(tab.icon()), active)
            .hover(|style| style.text_color(theme::text()))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.point_at_tab(Some(tab), cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.turn_to(tab, cx)))
            .child(label)
    }

    fn point_at_tab(&mut self, tab: Option<Tab>, cx: &mut Context<Self>) {
        let spot = tab.map(Spot::Tab);
        if self.motion.tabs.pointed != spot {
            self.motion.tabs.pointed = spot;
            cx.notify();
        }
    }

    fn turn_to(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.watched.changing_key = false;
            self.change_blocks();
        }
        if tab == Tab::Releases {
            self.look_for_releases(cx);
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

    fn general(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
    fn world_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().exploration;
        v_flex().gap_6().child(self.trails(cx)).child(
            self.beyond_switch(cx)
                .row(text.beyond_setting, Some(text.beyond_detail)),
        )
    }

    /// All that Aaru asks to websites by itself.
    fn third_party(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
            .child(notebook.row(text.settings.notebook, Some(text.settings.notebook_detail)))
            .when(updates::AVAILABLE, |this| {
                this.child(
                    look_for_updates.row(text.settings.updates, Some(text.settings.updates_detail)),
                )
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
    fn help(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let report = Button::new("report")
            .framed()
            .icon(Icon::new(IconName::ExternalLink))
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
    fn fight_settings(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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

    /// Whether the DPS is on display somewhere: it always is on the page for OBS.
    pub(super) fn shows_fights(&self) -> bool {
        self.settings.streaming.on || overlay::AVAILABLE && self.settings.overlay
    }

    /// OBS, then the elements of the overlay, sorted by scene. A scene is only a way to sort them:
    /// each one has its switch, for the game and for OBS, where the DPS is always on.
    fn overlay(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let elements = self.settings.streaming.on || overlay::AVAILABLE;
        v_flex()
            .gap_6()
            .child(self.streaming(cx))
            .when(elements, |this| {
                let rows = match self.placement.scene {
                    Scene::Exploration => vec![self.nearby_chests(cx).into_any_element()],
                    Scene::Fight => self.fight_scene(cx),
                    Scene::Wishes => self.wish_scene(cx),
                };
                this.child(div().h(px(1.)).bg(theme::border()))
                    .child(self.scene_choice(cx))
                    .child(self.placement(model, window, cx))
                    .children(rows)
            })
    }

    /// The choices of the DPS are the same over the game and in OBS: they stay without its switch
    /// when only OBS has it.
    fn fight_scene(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        #[cfg(target_os = "linux")]
        let detail = if self.settings.over_game() && overlay::linux::needs_restart() {
            text.overlay.restart
        } else {
            text.overlay.detail
        };
        #[cfg(not(target_os = "linux"))]
        let detail = text.overlay.detail;
        let mut choices = Vec::new();
        if self.shows_fights() {
            choices = self.fight_elements(cx);
        }
        let mut rows = Vec::new();
        if overlay::AVAILABLE {
            let switch = self.overlay_switch(cx).row(text.overlay.name, Some(detail));
            let switch = self.lit_row(Part::Damage, switch, cx);
            let under = if self.settings.overlay {
                std::mem::take(&mut choices)
            } else {
                Vec::new()
            };
            rows.push(with_choices(switch, under).into_any_element());
        }
        rows.extend(choices);
        rows.push(self.last_actions(cx));
        rows.push(self.active_buffs(cx).into_any_element());
        rows.push(self.chests_in_fights(cx));
        rows
    }

    /// What goes along with the DPS.
    fn fight_elements(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        let training = Toggle::new("overlay-training")
            .checked(self.settings.overlay_training)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_training = *on;
                this.save();
                cx.notify();
            }));
        let training = training.row(text.overlay.training, Some(text.overlay.training_detail));
        let mut rows = Vec::new();
        if TRAINING {
            rows.push(self.lit_row(Part::Action, training, cx));
        }
        rows
    }

    fn last_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let log = Toggle::new("overlay-log")
            .checked(self.settings.shows_actions(self.shows_fights()))
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_actions = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let log = log.row(text.overlay.log, Some(text.overlay.log_detail));
        self.lit_row(Part::Log, log, cx)
    }

    fn active_buffs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let buffs = Toggle::new("overlay-buffs")
            .checked(self.settings.shows_buffs())
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_buffs = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let amounts = Toggle::new("overlay-buff-amounts")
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
                amounts
                    .row(
                        text.overlay.buff_amounts,
                        Some(text.overlay.buff_amounts_detail),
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
        let buffs = buffs.row(text.overlay.buffs, Some(text.overlay.buffs_detail));
        with_choices(self.lit_row(Part::Buffs, buffs, cx), rows)
    }

    fn wish_scene(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text().overlay;
        let pity = Toggle::new("overlay-pity")
            .checked(self.settings.shows_pity())
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_pity = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let radiance = Toggle::new("overlay-radiance")
            .checked(self.settings.shows_radiance())
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_radiance = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let radiance = radiance.row(self.text().wishes.radiance, Some(text.radiance_detail));
        let pity = pity.row(text.pity, Some(text.pity_detail));
        let open = Button::new("open-wishes")
            .framed()
            .label(text.open_wishes)
            .on_click(cx.listener(|this, _, window, cx| this.go(Page::Wishes, window, cx)));
        let history = setting(text.wish_history, Some(text.wish_history_detail), open);
        vec![
            self.lit_row(Part::Pity, pity, cx),
            radiance.into_any_element(),
            history.into_any_element(),
        ]
    }

    /// Behind the radar and the guide of a route.
    fn map_choice(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let map = Toggle::new("overlay-map")
            .checked(self.settings.overlay_map)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_map = *on;
                this.save();
                cx.notify();
            }));
        let choice = || map.row(text.overlay.map, Some(text.overlay.map_detail));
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
            ];
            rows.extend(map.map(IntoElement::into_any_element));
        }
        let switch = switch.row(text.chests, Some(text.chests_detail));
        with_choices(self.lit_row(Part::Radar, switch, cx), rows)
    }

    /// Another place, but the same choices as out of the fights, where they have to be on.
    fn chests_in_fights(&self, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text().overlay;
        let chosen = self.settings.overlay_chests;
        let switch = Toggle::new("chests-in-fights")
            .checked(chosen.on && chosen.in_fights)
            .disabled(!chosen.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_chests(|chests| chests.in_fights = on, cx);
            }));
        let detail = if chosen.on {
            text.chests_in_fights_detail
        } else {
            text.chests_off
        };
        let switch = switch.row(text.chests_in_fights, Some(detail));
        self.lit_row(Part::FightRadar, switch, cx)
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
        let switch = Toggle::new("discord")
            .checked(self.settings.discord)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.set_discord(*on);
                cx.notify();
            }));
        let time = Toggle::new("time")
            .checked(shown.time)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_presence(|p| p.time = on, cx);
            }));
        let favorite = [shown.large, shown.small].contains(&Picture::Favorite);
        v_flex()
            .gap_6()
            .child(switch.row(text.discord.show_on_discord, Some(detail)))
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
            .child(time.row(text.discord.play_time, None))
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
        // As high as a button once the padding and the border are added.
        .p(px(1.))
        .gap(px(2.))
        .rounded(px(CORNER))
        .border_1()
        .border_color(theme::edge())
        .children(
            chips
                .into_iter()
                .map(|chip| chip.h(px(CONTROL - 4.)).rounded(px(CORNER - 1.))),
        )
}
