//! What Antoine announces on GitHub, and a game more recent than Aaru: a line above the
//! page, and a small sign beside the window's buttons, which stays once it is closed.

use aaru_core::announcements::{self, Announcement};
use aaru_core::client::Newer;
use aaru_core::protocol;
use gpui_kit::component::tooltip::Tooltip;

use super::*;

/// GitHub answers 60 times an hour to one address, which players may share.
const ASK_EVERY: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub(super) struct News {
    latest: Option<Announcement>,
    /// Asks for it; dropping it stops the search.
    search: Option<Task<()>>,
    /// About the game, closed until Aaru is opened again.
    closed: Option<Newer>,
}

/// What there is to say. An announcement knows more than Aaru about the same subject.
#[derive(Clone)]
enum Notice {
    News(Announcement),
    Game(Newer),
}

impl Stats {
    /// Follows the setting: asks now then every hour, or forgets about it.
    pub(super) fn look_for_announcements(&mut self, cx: &mut Context<Self>) {
        self.news.latest = None;
        self.news.search = self.settings.announcements.then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    let answer = cx.background_spawn(async { announcements::ask() }).await;
                    let shown = this.update(cx, |this, cx| {
                        // Without an answer, what is known stays.
                        if let Ok(latest) = answer
                            && this.news.latest != latest
                        {
                            this.news.latest = latest;
                            cx.notify();
                        }
                    });
                    if shown.is_err() {
                        break;
                    }
                    cx.background_executor().timer(ASK_EVERY).await;
                }
            })
        });
    }

    fn notice(&self, model: &Model) -> Option<Notice> {
        let news = self.news.latest.clone().map(Notice::News);
        news.or_else(|| model.newer.map(Notice::Game))
    }

    /// Whether the line is above the page.
    pub(super) fn has_notice_line(&self, model: &Model) -> bool {
        self.notice(model).is_some_and(|n| !self.is_closed(&n))
    }

    fn is_closed(&self, notice: &Notice) -> bool {
        match notice {
            Notice::News(news) => self.settings.closed_announcement == Some(news.number),
            Notice::Game(newer) => self.news.closed == Some(*newer),
        }
    }

    fn close_notice(&mut self, notice: &Notice, closed: bool, cx: &mut Context<Self>) {
        match notice {
            Notice::News(news) => {
                self.settings.closed_announcement = closed.then_some(news.number);
                self.save();
            }
            Notice::Game(newer) => self.news.closed = closed.then_some(*newer),
        }
        cx.notify();
    }

    /// Beside the window's buttons, as long as there is something to say. A click closes
    /// the line or opens it again.
    pub(super) fn notice_sign(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let notice = self.notice(model)?;
        let closed = self.is_closed(&notice);
        let text = self.text();
        let tip = if closed {
            text.updates.show_notice
        } else {
            text.updates.hide_notice
        };
        let sign = h_flex()
            .id("notice-sign")
            // Otherwise Windows takes the click to move the window.
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .h_full()
            .w(px(34.))
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(theme::hover()))
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.close_notice(&notice, !closed, cx)))
            .child(
                Icon::new(IconName::TriangleAlert)
                    .size(px(14.))
                    .text_color(theme::orange()),
            );
        Some(sign)
    }

    /// The line above the page.
    pub(super) fn notice_line(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let notice = self.notice(model).filter(|n| !self.is_closed(n))?;
        let text = self.text();
        let (icon, words, page) = match &notice {
            Notice::News(news) => {
                let words = news.text(self.settings.language).to_owned();
                (IconName::Megaphone, words, Some(news.page()))
            }
            Notice::Game(newer) => {
                let words = text.newer_game(*newer, protocol::current().game);
                (IconName::TriangleAlert, words, None)
            }
        };
        let line = h_flex()
            .flex_shrink_0()
            .w_full()
            .min_h(px(36.))
            .pl_4()
            .pr_2()
            .py(px(6.))
            .gap(px(10.))
            .bg(theme::orange().opacity(0.08))
            .border_b_1()
            .border_color(theme::orange().opacity(0.22))
            .text_size(px(12.5))
            .child(
                Icon::new(icon)
                    .size(px(14.))
                    .flex_shrink_0()
                    .text_color(theme::orange()),
            )
            .child(div().min_w_0().child(words))
            .children(page.map(|page| {
                div()
                    .id("read-more")
                    .flex_shrink_0()
                    .cursor_pointer()
                    .text_color(theme::orange())
                    .hover(|style| style.underline())
                    .on_click(move |_, _, cx| cx.open_url(&page))
                    .child(text.updates.read_more)
            }))
            .child(div().flex_1())
            .child(
                Button::new("close-notice")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::X))
                    .tooltip(text.updates.hide_notice)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.close_notice(&notice, true, cx)),
                    ),
            );
        Some(line)
    }
}
