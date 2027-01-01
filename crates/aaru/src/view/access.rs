//! A tool asks for access: the window where the player answers, and in the settings, the tools
//! that have it.

use std::collections::BTreeSet;

use aaru_core::local::access::{Access, App as Tool, Source, Waiting};

use gpui_kit::component::{ActiveTheme as _, Disableable as _};

use super::settings::block;
use super::*;
use crate::alerts::Alert;

/// Enough to see the window before a click meant for what was there.
const TOO_SOON: Duration = Duration::from_secs(1);
/// What `alerts` calls these requests.
pub const ALERT: &str = "access";

#[derive(Default)]
pub(super) struct Requests {
    shown: Option<Shown>,
    /// Closed without an answer: they wait in the settings.
    aside: BTreeSet<u64>,
}

struct Shown {
    request: Waiting,
    since: Instant,
    focus: FocusHandle,
}

fn host(site: &str) -> &str {
    site.split_once("://").map_or(site, |(_, host)| host)
}

impl Stats {
    fn access(&self) -> Arc<Access> {
        self.engine.model().tools.access.clone()
    }

    /// Shows the oldest request, once at a time.
    pub(super) fn follow_requests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.access().waiting();
        let requests = &mut self.requests;
        requests
            .aside
            .retain(|number| waiting.iter().any(|w| w.number == *number));
        let shown = requests.shown.as_ref().map(|shown| &shown.request);
        if shown.is_some_and(|shown| waiting.contains(shown)) {
            return;
        }
        let mut waiting = waiting.into_iter();
        let next = waiting.find(|w| !requests.aside.contains(&w.number));
        requests.shown = next.map(|request| {
            let focus = cx.focus_handle();
            // For Escape.
            focus.focus(window, cx);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TOO_SOON).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
            Shown {
                request,
                since: Instant::now(),
                focus,
            }
        });
    }

    fn put_request_aside(&mut self, cx: &mut Context<Self>) {
        if let Some(shown) = self.requests.shown.take() {
            self.requests.aside.insert(shown.request.number);
        }
        cx.notify();
    }

    fn answer_request(&mut self, answer: impl FnOnce(&Access, u64), cx: &mut Context<Self>) {
        if let Some(shown) = self.requests.shown.take() {
            answer(&self.access(), shown.request.number);
        }
        cx.notify();
    }

    fn allow_request(&mut self, cx: &mut Context<Self>) {
        let mut error = None;
        self.answer_request(|access, number| error = access.accept(number).err(), cx);
        if let Some(e) = error {
            self.error = Some(format!("{e:#}"));
        }
    }

    pub(super) fn request_window(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let Shown {
            request,
            since,
            focus,
        } = self.requests.shown.as_ref()?;
        let text = self.text();
        let site = match &request.source {
            Source::Site(site) => Some(site.as_str()),
            Source::Program(_) => None,
        };
        let title = text.asks_access(&request.name, site.map(host));
        let who = v_flex()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(request.name.clone()),
            )
            .when(!request.description.is_empty(), |this| {
                this.child(request.description.clone())
            })
            .child(small(text.access.unverified));

        let panel = self
            .dialog_panel(480., title, Self::put_request_aside, cx)
            .child(who)
            .child(self.request_facts(request, cx))
            .child(
                v_flex()
                    .child(small(text.access.can_leave))
                    .child(small(text.access.can_take_back)),
            )
            .child(self.request_buttons(site.is_some(), since, cx));
        Some(self.dialog(
            "access-window",
            focus,
            Self::put_request_aside,
            |_, _, _| {},
            panel,
            cx,
        ))
    }

    fn request_facts(&self, request: &Waiting, cx: &App) -> Div {
        let text = self.text();
        let mono = cx.theme().mono_font_family.clone();
        let line = |title, detail: Div| {
            h_flex()
                .items_start()
                .justify_between()
                .gap_4()
                .p_3()
                .child(v_flex().min_w_0().child(div().child(title)).child(detail))
        };
        let next = |line: Div| line.border_t_1().border_color(theme::border());
        let code = div()
            .flex_shrink_0()
            .font_family(mono.clone())
            .text_size(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::accent())
            .child(request.code.clone());
        let (kind, from) = match &request.source {
            Source::Site(site) => (
                small(text.access.site).text_color(theme::orange()),
                site.clone(),
            ),
            Source::Program(file) => (small(text.access.program), file.clone()),
        };
        let from = div()
            .min_w_0()
            .font_family(mono)
            .text_size(px(12.))
            .child(from);
        let reads = small(text.access.reads_detail);
        v_flex()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::background())
            .child(line(text.access.code, small(text.access.code_detail)).child(code))
            .child(next(line(text.access.origin, kind).child(from)))
            .child(next(line(text.access.reads, reads)))
    }

    fn request_buttons(&self, is_site: bool, since: &Instant, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        // Neither is yellow: Aaru does not advise.
        let soon = since.elapsed() < TOO_SOON;
        let refuse = Button::new("refuse-access")
            .framed()
            .label(text.access.refuse)
            .on_click(cx.listener(|this, _, _, cx| {
                this.answer_request(Access::refuse, cx);
            }));
        let allow = Button::new("allow-access")
            .framed()
            .label(text.access.allow)
            .disabled(soon)
            .on_click(cx.listener(|this, _, _, cx| this.allow_request(cx)));
        let block = is_site.then(|| {
            Button::new("block-site")
                .framed()
                .label(text.access.block_site)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.answer_request(Access::block, cx);
                }))
        });
        h_flex()
            .justify_between()
            .child(div().children(block))
            .child(h_flex().gap_2().child(refuse).child(allow))
    }

    /// What to notify, while Aaru waits for the game: never over a game.
    pub fn access_alert(&self) -> Option<Alert> {
        let request = self.access().waiting().into_iter().next()?;
        let who = match &request.source {
            Source::Site(site) => host(site).to_owned(),
            Source::Program(_) => request.name,
        };
        Some(Alert {
            uid: 0,
            kind: ALERT,
            deadline: request.number as i64,
            title: self.text().access.notification.into(),
            detail: self.text().answer_in_aaru(&who),
        })
    }

    /// In the settings: the requests that wait, the tools and the sites.
    pub(super) fn allowed_tools(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let access = &model.tools.access;
        let (waiting, tools, blocked) = (access.waiting(), access.apps(), access.blocked());
        let allowed = if tools.is_empty() {
            small(text.access.none_allowed)
        } else {
            self.tool_rows(tools, model, cx)
        };
        let waiting = (!waiting.is_empty()).then(|| self.waiting_rows(waiting, cx));
        let blocked = (!blocked.is_empty()).then(|| self.blocked_rows(blocked, cx));
        v_flex()
            .gap_6()
            .children(waiting.map(|rows| block(text.access.waiting, rows)))
            .child(block(text.access.allowed, allowed))
            .children(blocked.map(|rows| block(text.access.blocked, rows)))
    }

    fn waiting_rows(&self, waiting: Vec<Waiting>, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let rows = waiting.into_iter().enumerate().map(|(at, request)| {
            let number = request.number;
            let see = Button::new(("see-request", number))
                .framed()
                .icon(Icon::new(IconName::Eye))
                .label(text.access.see)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.requests.aside.remove(&number);
                    cx.notify();
                }));
            let detail = format!("{} · {}", self.source_name(&request.source), request.code);
            row(at).child(about(request.name, detail)).child(see)
        });
        frame().children(rows.collect::<Vec<_>>())
    }

    fn tool_rows(&self, tools: Vec<Tool>, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let day = |seconds: i64| day_of(seconds * 1000).map(|day| text.date(day));
        let rows = tools.into_iter().enumerate().map(|(at, tool)| {
            let Tool {
                name,
                source,
                since,
                seen,
                hash,
                ..
            } = tool;
            let since = day(since).map(|day| text.access_since(&day));
            let detail: Vec<String> = [self.source_name(&source)]
                .into_iter()
                .chain(since)
                .collect();
            let here = model.tools.is_connected(&hash);
            let state = if here {
                h_flex()
                    .gap_2()
                    .child(dot(theme::green()))
                    .child(small(text.access.connected))
            } else {
                let seen = day(seen).map(|day| text.last_seen(&day));
                h_flex().child(small_text(seen.unwrap_or_default()))
            };
            let take_back = Button::new(("take-back", at))
                .framed()
                .icon(Icon::new(IconName::X))
                .label(text.access.take_back)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.engine.model().tools.revoke(&hash);
                    cx.notify();
                }));
            row(at).child(about(name, detail.join(" · "))).child(
                h_flex()
                    .flex_shrink_0()
                    .gap_4()
                    .child(state)
                    .child(take_back),
            )
        });
        frame().children(rows.collect::<Vec<_>>())
    }

    fn blocked_rows(&self, blocked: Vec<String>, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let rows = blocked.into_iter().enumerate().map(|(at, site)| {
            let name = div().min_w_0().truncate().child(site.clone());
            let unblock = Button::new(("unblock", at))
                .framed()
                .icon(Icon::new(IconName::Undo))
                .label(text.access.unblock)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.access().unblock(&site);
                    cx.notify();
                }));
            row(at).child(name).child(unblock)
        });
        frame().children(rows.collect::<Vec<_>>())
    }

    fn source_name(&self, source: &Source) -> String {
        match source {
            Source::Site(name) | Source::Program(name) if !name.is_empty() => name.clone(),
            _ => self.text().access.program.to_owned(),
        }
    }
}

fn frame() -> Div {
    v_flex()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
}

fn row(at: usize) -> Div {
    h_flex()
        .justify_between()
        .gap_4()
        .px_4()
        .py_3()
        .when(at > 0, |this| {
            this.border_t_1().border_color(theme::border())
        })
}

fn about(name: String, detail: String) -> Div {
    v_flex()
        .min_w_0()
        .child(div().truncate().child(name))
        .child(small_text(detail).truncate())
}
