//! What a page says when it has nothing to show.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Stats;
use super::menu::menu_icon;
use crate::engine::Status;
use crate::text::Text;
use crate::theme;

impl Stats {
    /// Empty page until the game has sent something.
    pub(super) fn nothing_yet(&self, icon: IconName, title: &'static str) -> AnyElement {
        self.nothing(icon, title, self.text().filled_by_game)
    }

    pub(super) fn nothing(
        &self,
        icon: IconName,
        title: &'static str,
        detail: &'static str,
    ) -> AnyElement {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(Icon::new(icon).size(px(24.)).text_color(theme::muted()))
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .child(div().text_color(theme::muted()).child(detail))
            .into_any_element()
    }

    pub(super) fn explain(&self, status: &Status) -> (IconName, &'static str, &'static str) {
        let text = self.text();
        match status {
            Status::Starting => (
                IconName::Radio,
                text.status.starting,
                text.status.starting_detail,
            ),
            Status::Waiting => (IconName::Radio, text.status.ready, text.status.ready_detail),
            Status::Opened => (
                IconName::Radio,
                text.status.opened,
                text.status.opened_detail,
            ),
            Status::Connecting => (
                IconName::Radio,
                text.status.connecting,
                text.status.connecting_detail,
            ),
            Status::LoginMissed => (
                IconName::Power,
                text.status.login_missed,
                text.status.login_missed_detail,
            ),
            Status::KeyLost => (
                IconName::KeyRound,
                text.status.key_lost,
                text.status.key_lost_detail,
            ),
            Status::Incomplete => (
                IconName::TriangleAlert,
                text.status.incomplete,
                text.status.incomplete_detail,
            ),
            Status::Failed(_) => (
                IconName::TriangleAlert,
                text.status.failed,
                text.status.failed_detail,
            ),
            Status::Playing | Status::Replay => {
                (IconName::Swords, text.no_fight, text.fight.no_hits_detail)
            }
        }
    }

    /// What to do when the session cannot be read.
    pub(super) fn restart_steps(&self, status: &Status) -> Option<AnyElement> {
        let text = &self.text().status;
        let steps = match status {
            Status::LoginMissed | Status::KeyLost => text.restart_steps,
            Status::Incomplete => text.login_steps,
            _ => return None,
        };
        let steps = steps.iter().enumerate().map(|(i, step)| {
            h_flex()
                .gap_2()
                .child(
                    div()
                        .size(px(20.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(theme::selected())
                        .text_size(px(11.))
                        .child((i + 1).to_string()),
                )
                .child(*step)
        });
        Some(v_flex().mt_3().gap_2().children(steps).into_any_element())
    }

    pub(super) fn empty(&self, status: &Status) -> AnyElement {
        let text = self.text();
        let (icon, title, detail) = self.explain(status);
        v_flex()
            .size_full()
            .child(self.header(menu_icon(IconName::Activity), text.menu.live.into(), None))
            .child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(Icon::new(icon).size(px(24.)).text_color(theme::muted()))
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .child(
                        div()
                            .max_w(px(420.))
                            .text_center()
                            .text_color(theme::muted())
                            .child(detail),
                    )
                    .children(self.restart_steps(status))
                    .when_some(
                        match status {
                            Status::Failed(e) => Some(e.clone()),
                            _ => None,
                        },
                        |this, error| {
                            this.child(
                                div()
                                    .max_w(px(420.))
                                    .text_center()
                                    .text_size(px(12.))
                                    .text_color(theme::muted())
                                    .child(error),
                            )
                        },
                    ),
            )
            .into_any_element()
    }
}

pub(super) fn status(status: &Status, text: &'static Text) -> (Hsla, &'static str) {
    match status {
        Status::Starting => (theme::muted(), text.status.starting),
        Status::Waiting => (theme::yellow(), text.status.waiting),
        Status::Opened => (theme::yellow(), text.status.opened),
        Status::Connecting => (theme::yellow(), text.status.connecting),
        Status::Playing => (theme::green(), text.status.playing),
        Status::LoginMissed | Status::KeyLost => (theme::red(), text.status.restart_game),
        Status::Incomplete => (theme::red(), text.status.login_again),
        Status::Replay => (theme::muted(), text.status.replay),
        Status::Failed(_) => (theme::red(), text.status.failed),
    }
}
