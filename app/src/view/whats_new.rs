//! After an update: what changed since the version used before.

use aaru_core::updates::News;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::text::TextView;

use super::*;
use crate::accounts;

/// The last version that did not write down which news were read.
const BEFORE_NEWS: &str = "0.1.1";
const WIDTH: f32 = 520.;
/// The rest scrolls.
const MAX_HEIGHT: f32 = 420.;

impl Stats {
    /// Asks GitHub for them once after an update. Without an answer, the next launch
    /// asks again.
    pub(super) fn look_for_news(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Over everything else, until it is closed: only then are they read.
    fn show_news(&self, news: Vec<News>, window: &mut Window, cx: &mut Context<Self>) {
        let news: Rc<[News]> = news.into();
        let stats = cx.weak_entity();
        let scroll = ScrollHandle::new();
        window.open_dialog(cx, move |dialog, _, cx| {
            let Some(this) = stats.upgrade() else {
                return dialog;
            };
            let text = this.read(cx).text();
            // Closed with the button, or in another way: the cross, Escape, a click beside.
            let (by_button, otherwise) = (stats.clone(), stats.clone());
            let notes = Button::new("release-notes")
                .ghost()
                .label(text.release_notes)
                .on_click(|_, _, cx| cx.open_url(updates::ALL_PAGE));
            let close = Button::new("close-news")
                .primary()
                .label(text.close)
                .on_click(move |_, window, cx| {
                    let _ = by_button.update(cx, |this, _| this.news_read());
                    window.close_dialog(cx);
                });
            dialog
                .w(px(WIDTH))
                .centered()
                .bg(theme::raised())
                .title(div().text_size(px(16.)).child(text.whats_new))
                .child(
                    div()
                        .relative()
                        .pt_2()
                        .child(
                            div()
                                .id("news")
                                .max_h(px(MAX_HEIGHT))
                                .pr_3()
                                .overflow_y_scroll()
                                .track_scroll(&scroll)
                                .child(v_flex().gap_5().children(news.iter().map(version_news))),
                        )
                        .vertical_scrollbar(&scroll),
                )
                .footer(DialogFooter::new().child(notes).child(close))
                .on_close(move |_, _, cx| {
                    let _ = otherwise.update(cx, |this, _| this.news_read());
                })
        });
    }

    fn news_read(&mut self) {
        self.settings.news_read = Some(updates::VERSION.to_owned());
        self.save();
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
