//! After an update: what changed since the version used before.

use aaru_core::online::updates::News;
use gpui_kit::component::text::TextView;

use super::dialog::dialog_scroll;
use super::*;
use crate::accounts;

/// The last version that did not write down which news were read.
const BEFORE_NEWS: &str = "0.1.1";
const WIDTH: f32 = 540.;
const MAX_HEIGHT: f32 = 420.;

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

    pub(super) fn whats_new(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let WhatsNew {
            news,
            focus,
            scroll,
        } = self.whats_new.as_ref()?;
        let text = self.text();
        let notes = Button::new("release-notes")
            .framed()
            .label(text.updates.release_notes)
            .on_click(|_, _, cx| cx.open_url(updates::ALL_PAGE));
        let close = Button::new("close-news")
            .framed()
            .label(text.close)
            .on_click(cx.listener(|this, _, _, cx| this.close_news(cx)));
        let versions = v_flex().gap_5().children(news.iter().map(version_news));
        let list = dialog_scroll("news", MAX_HEIGHT, scroll, versions);
        let panel = self
            .dialog_panel(WIDTH, text.updates.whats_new, Self::close_news, cx)
            .child(list)
            .child(h_flex().justify_end().gap_2().child(notes).child(close));
        Some(self.dialog(
            "whats-new",
            focus,
            Self::close_news,
            |_, _, _| {},
            panel,
            cx,
        ))
    }
}

fn version_news(news: &News) -> impl IntoElement + use<> {
    v_flex()
        .gap_2()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::accent())
                .child(format!("Aaru {}", news.version)),
        )
        .child(notes(news))
}

/// Links open in the browser, https only. Pictures are not downloaded.
pub(super) fn notes(news: &News) -> impl IntoElement + use<> {
    let id = SharedString::from(format!("news-{}", news.version));
    let notes = TextView::markdown(id, news.text.clone())
        .link(|link, _| opens(&link.url).then(|| link.clone()))
        .image_source(|_| ImageSource::Resource(Resource::Embedded("".into())));
    div().text_color(theme::secondary()).child(notes)
}

/// Any other address could start a program: it stays plain text.
fn opens(url: &str) -> bool {
    url.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::opens;

    #[test]
    fn only_https_links_open() {
        assert!(opens("https://github.com/JiveOff/aaru"));
        for url in [
            "http://github.com",
            "file:///C:/Windows/System32/calc.exe",
            "C:\\Windows\\System32\\calc.exe",
            "ms-settings:about",
            "javascript:alert(1)",
            "docs/releases.md",
            "https:evil",
            "",
        ] {
            assert!(!opens(url), "{url}");
        }
    }
}
