//! After an update: what changed since the version used before.

use aaru_core::updates::News;
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::text::TextView;

use super::*;
use crate::accounts;

/// The last version that did not write down which news were read.
const BEFORE_NEWS: &str = "0.1.1";
const WIDTH: f32 = 520.;
/// The rest scrolls.
const MAX_HEIGHT: f32 = 420.;
const APPEARS: Duration = Duration::from_millis(200);

/// The window on display.
pub(super) struct WhatsNew {
    news: Vec<News>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl Stats {
    /// Asks GitHub for them once after an update. Without an answer, the next launch
    /// asks again. `wait`: before anything shows.
    pub(super) fn look_for_news(
        &mut self,
        wait: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if accounts::first_launch() {
            // Saved with the first answers.
            self.settings.news_read = Some(updates::VERSION.to_owned());
            return;
        }
        if !self.settings.updates {
            return;
        }
        let read = self.settings.news_read.clone();
        let read = read.unwrap_or_else(|| BEFORE_NEWS.to_owned());
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let search = cx
                .background_executor()
                .spawn(async move { updates::news_since(&read) });
            let news = search.await.unwrap_or_default();
            if !news.is_empty() {
                let _ = this.update_in(cx, |this, window, cx| this.show_news(news, window, cx));
            }
        })
        .detach();
    }

    fn show_news(&mut self, news: Vec<News>, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        // For Escape.
        focus.focus(window, cx);
        self.whats_new = Some(WhatsNew {
            news,
            focus,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    /// Only once closed are they read.
    fn close_news(&mut self, cx: &mut Context<Self>) {
        self.whats_new = None;
        self.settings.news_read = Some(updates::VERSION.to_owned());
        self.save();
        cx.notify();
    }

    /// Over everything but the title bar. The library's own dialog covers that too, and
    /// Windows then takes its buttons for an empty part of the bar.
    pub(super) fn whats_new(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let WhatsNew {
            news,
            focus,
            scroll,
        } = self.whats_new.as_ref()?;
        let text = self.text();
        let cross = Button::new("news-cross")
            .ghost()
            .small()
            .icon(IconName::Close)
            .on_click(cx.listener(|this, _, _, cx| this.close_news(cx)));
        let notes = Button::new("release-notes")
            .ghost()
            .label(text.updates.release_notes)
            .on_click(|_, _, cx| cx.open_url(updates::ALL_PAGE));
        let close = Button::new("close-news")
            .primary()
            .label(text.close)
            .on_click(cx.listener(|this, _, _, cx| this.close_news(cx)));
        let list = div()
            .relative()
            .child(
                div()
                    .id("news")
                    .max_h(px(MAX_HEIGHT))
                    .pr_3()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .child(v_flex().gap_5().children(news.iter().map(version_news))),
            )
            .vertical_scrollbar(scroll);
        let panel = v_flex()
            .w(px(WIDTH))
            .p_4()
            .gap_4()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .shadow_lg()
            .occlude()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text.updates.whats_new),
                    )
                    .child(cross),
            )
            .child(list)
            .child(h_flex().justify_end().gap_2().child(notes).child(close));
        let layer = h_flex()
            .absolute()
            .top(TITLE_BAR_HEIGHT)
            .bottom_0()
            .left_0()
            .right_0()
            .justify_center()
            .bg(black().opacity(0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_news(cx)),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_news(cx);
                }
            }))
            .child(panel)
            .focus_trap("whats-new", focus);
        let layer = if self.animated {
            let appears = Animation::new(APPEARS).with_easing(ease_out_quint());
            layer
                .with_animation("news-appear", appears, |layer, done| layer.opacity(done))
                .into_any_element()
        } else {
            layer.into_any_element()
        };
        // Drawn last, wherever it is in the window.
        Some(deferred(layer))
    }
}

fn version_news(news: &News) -> impl IntoElement + use<> {
    let id = SharedString::from(format!("news-{}", news.version));
    // Text only: a click goes nowhere, and nothing is downloaded for it.
    let notes = TextView::markdown(id, news.text.clone())
        .link(|_, _| None)
        .image_source(|_| ImageSource::Resource(Resource::Embedded("".into())));
    v_flex()
        .gap_2()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::accent())
                .child(format!("Aaru {}", news.version)),
        )
        .child(div().text_color(theme::secondary()).child(notes))
}
