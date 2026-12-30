//! Settings page: sections on the left, content on the right.

mod discord;
mod general;
mod overlay;

pub(super) use self::discord::activity;
pub(super) use self::general::open_report;
use super::*;

pub(super) const MENU_WIDTH: f32 = 200.;

/// Any wider, and the eye loses which switch goes with which words.
pub(super) const CONTENT_WIDTH: f32 = 640.;

/// The two columns of the WebSocket.
const TOOLS_WIDTH: f32 = 1040.;

pub(super) const PADDING: f32 = 32.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    General,
    Accounts,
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
    pub(super) const MENU: [Self; 13] = [
        Self::General,
        Self::Accounts,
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
            Self::Accounts => IconName::Users,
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
            Self::Accounts => text.accounts.title,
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
            Tab::Accounts => self.accounts(model, cx).into_any_element(),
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

    pub(super) fn open_settings(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to(tab, cx);
        self.go(Page::Settings, window, cx);
    }
}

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
