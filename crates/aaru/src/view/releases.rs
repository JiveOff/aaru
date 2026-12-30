//! The versions of Aaru and what each one changed, in the settings.

use std::collections::HashSet;

use aaru_core::online::updates::News;

use super::whats_new::notes;
use super::*;

#[derive(Default)]
enum Answer {
    /// Not asked yet.
    #[default]
    None,
    Asking,
    Failed,
    Found(Vec<News>),
}

#[derive(Default)]
pub(super) struct Releases {
    answer: Answer,
    /// The versions whose notes are open.
    open: HashSet<String>,
}

impl Stats {
    /// When the page opens. One question to GitHub for as long as Aaru runs, and another
    /// once a newer version is out. None if Aaru may not look for updates by itself.
    pub(super) fn look_for_releases(&mut self, cx: &mut Context<Self>) {
        let known = match &self.releases.answer {
            Answer::Found(news) => self.update.as_ref().is_none_or(|update| {
                let latest = news.first();
                latest.is_some_and(|latest| updates::reached(&latest.version, update))
            }),
            Answer::Asking => true,
            Answer::None | Answer::Failed => false,
        };
        if self.settings.updates && !known {
            self.ask_for_releases(cx);
        }
    }

    fn ask_for_releases(&mut self, cx: &mut Context<Self>) {
        self.releases.answer = Answer::Asking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let search = cx
                .background_executor()
                .spawn(async { updates::all_news() });
            let answer = search.await;
            let _ = this.update(cx, |this, cx| {
                this.releases.answer = match answer {
                    Ok(news) => {
                        let latest = news.first().map(|latest| latest.version.clone());
                        this.releases.open.extend(latest);
                        Answer::Found(news)
                    }
                    Err(e) => {
                        eprintln!("release notes: {e:#}");
                        Answer::Failed
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn releases_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().updates;
        let github = Button::new("all-releases")
            .framed()
            .icon(Icon::new(IconName::ExternalLink))
            .label(text.on_github)
            .on_click(|_, _, cx| cx.open_url(updates::ALL_PAGE));
        let content = match &self.releases.answer {
            Answer::Found(news) => {
                let versions = news.iter().map(|news| self.release(news, cx));
                v_flex().children(versions).into_any_element()
            }
            Answer::Asking => small(text.asking).into_any_element(),
            Answer::None => self
                .no_releases(text.notes_off, text.ask_notes, cx)
                .into_any_element(),
            Answer::Failed => self
                .no_releases(text.no_notes, self.text().characters.try_again, cx)
                .into_any_element(),
        };
        v_flex()
            .gap_6()
            .child(settings::setting(
                text.release_notes,
                Some(text.notes_detail),
                github,
            ))
            .child(content)
    }

    fn no_releases(
        &self,
        why: &'static str,
        action: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ask = Button::new("ask-releases")
            .framed()
            .icon(Icon::new(IconName::RefreshCw))
            .label(action)
            .on_click(cx.listener(|this, _, _, cx| this.ask_for_releases(cx)));
        v_flex().items_start().gap_3().child(small(why)).child(ask)
    }

    /// A version, which a click opens or closes.
    fn release(&self, news: &News, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let open = self.releases.open.contains(&news.version);
        let state = if news.version == updates::VERSION {
            Some(text.updates.installed)
        } else {
            let newer = !updates::reached(updates::VERSION, &news.version);
            newer.then_some(text.updates.available)
        };
        let day = news.published.map(|at| {
            let day = at.with_timezone(&Local).date_naive();
            small_text(text.date(day))
        });
        let name = format!("Aaru {}", news.version);
        let version = news.version.clone();
        let icon = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let line = press(
            SharedString::from(format!("release-{version}")),
            name.clone(),
        )
        .aria_expanded(open)
        .h(px(44.))
        // The words stay on the left edge of the page, the background goes past it.
        .mx(px(-10.))
        .px(px(10.))
        .gap_3()
        .rounded(px(6.))
        .hover(|style| style.bg(theme::hover()))
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.releases.open.remove(&version) {
                this.releases.open.insert(version.clone());
            }
            cx.notify();
        }))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::accent())
                .child(name),
        )
        .children(day)
        .children(state.map(small))
        .child(div().flex_1())
        .child(menu_icon(icon));
        v_flex()
            .border_t_1()
            .border_color(theme::border())
            .py_1()
            .child(line)
            .when(open, |this| {
                this.child(div().pt_1().pb_5().child(notes(news)))
            })
    }
}
