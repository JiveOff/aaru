//! Examples of what can be asked over HTTP, with the real answers.

use std::sync::Mutex;

use super::*;
use crate::tools::Request;

/// Height of the panels: every request fits.
const ALL: f32 = 572.;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Shown {
    #[default]
    Answer,
    Code(Language),
}

/// What the page asked, and the answer at that moment.
#[derive(Default)]
pub(super) struct Asked {
    request: Request,
    shown: Shown,
    last: Option<i64>,
    /// The first lines.
    answer: Option<String>,
}

impl Asked {
    /// Not while drawing: the model is locked then.
    pub(super) fn look(&mut self, model: &Mutex<Model>) {
        self.last = tools::last_whole(model);
        let answer = tools::ask(model, &self.request.path(self.last));
        self.answer = answer.map(|answer| first_lines(&indented(&answer)));
    }
}

fn indented(json: &str) -> String {
    let json = serde_json::from_str::<Value>(json);
    json.map_or_else(|_| String::new(), |json| format!("{json:#}"))
}

impl Language {
    fn request(self, request: Request, url: &str) -> String {
        let (field, script, python) = match request {
            Request::Fights => (
                Some("fights"),
                "for (const f of fights) {\n  console.log(f.enemies[0]?.name, f.dps);\n}",
                "for f in fights:\n  print(f[\"enemies\"][0][\"name\"], f[\"dps\"])",
            ),
            Request::Whole => (
                Some("events"),
                "const hits = events.filter((e) => e.type === \"hit\");\nconsole.log(hits.length);",
                "hits = [e for e in events if e[\"type\"] == \"hit\"]\nprint(len(hits))",
            ),
            Request::Fight => (None, "console.log(e.dps);", "print(e[\"dps\"])"),
            Request::State => (
                None,
                "console.log(e.place?.name, e.team);",
                "print(e[\"place\"], e[\"team\"])",
            ),
            Request::Characters => (
                Some("characters"),
                "for (const c of characters) {\n  console.log(c.character.name, c.weapon?.name);\n}",
                "for c in characters:\n  print(c[\"character\"][\"name\"], c[\"weapon\"])",
            ),
            Request::Items => (
                Some("items"),
                "for (const i of items) {\n  console.log(i.name, i.count);\n}",
                "for i in items:\n  print(i[\"name\"], i[\"count\"])",
            ),
            Request::Wishes => (
                Some("wishes"),
                "for (const w of wishes) {\n  console.log(w.name, w.stars, w.pity);\n}",
                "for w in wishes:\n  print(w[\"name\"], w[\"stars\"], w[\"pity\"])",
            ),
            Request::Achievements => (
                Some("achievements"),
                "const done = achievements.filter((a) => a.done);\nconsole.log(done.length);",
                "done = [a for a in achievements if a[\"done\"]]\nprint(len(done))",
            ),
            Request::Exploration => (
                Some("areas"),
                "for (const a of areas) {\n  console.log(a.area.name, a.explored);\n}",
                "for a in areas:\n  print(a[\"area\"][\"name\"], a[\"explored\"])",
            ),
            Request::About => (
                None,
                "console.log(e.app_version);",
                "print(e[\"app_version\"])",
            ),
        };
        match self {
            Self::JavaScript => {
                let name = field.map_or_else(|| "e".into(), |field| format!("{{ {field} }}"));
                format!(
                    "const answer = await fetch(\n  \"{url}\"\n);\n\
                     const {name} = await answer.json();\n\n{script}\n"
                )
            }
            Self::Python => {
                let name = field.unwrap_or("e");
                let part = field.map(|field| format!("[\"{field}\"]"));
                let part = part.unwrap_or_default();
                format!(
                    "import json\nfrom urllib.request import urlopen\n\n\
                     url = \"{url}\"\nwith urlopen(url) as answer:\n  \
                     {name} = json.load(answer){part}\n\n{python}\n"
                )
            }
        }
    }
}

impl Stats {
    pub(super) fn over_http(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .items_start()
            .gap_3()
            .child(self.requests(cx))
            .child(self.http_answer(cx))
    }

    fn requests(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let asked = &self.watched.asked;
        let mono = cx.theme().mono_font_family.clone();
        let path = asked.request.path(asked.last);
        let address = self.settings.tools.http_address(&path);
        let shown = self.hidden(&address);
        let mut address = Some(address);
        let rows = Request::ALL.map(|request| {
            let chosen = request == asked.request;
            let detail = text.request(request);
            let row = press(("request", request as usize), detail)
                .selected(chosen)
                .flex_col()
                .items_start()
                .px_4()
                .py_2()
                .hover(|style| style.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.watched.asked.request = request;
                    this.watched.asked.look(this.engine.shared());
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap_2()
                        .font_family(mono.clone())
                        .text_size(px(12.))
                        .child(div().text_color(theme::green()).child("GET"))
                        .child(request.path(asked.last)),
                )
                .child(small(detail));
            // Ready to be opened in a browser.
            let whole = address.take_if(|_| chosen).map(|address| {
                let copy = self.copy_button(
                    "request-address",
                    text.tools.copy_address,
                    move |_| address.clone(),
                    cx,
                );
                h_flex()
                    .px_4()
                    .pb_3()
                    .gap_2()
                    .child(
                        address_box(String::new())
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .child(div().min_w_0().truncate().child(shown.clone())),
                    )
                    .child(copy.framed())
            });
            v_flex()
                .when(chosen, |this| this.bg(theme::selected()))
                .child(row)
                .children(whole)
        });
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(head(text.tools.requests))
            .child(
                panel()
                    .w_full()
                    .h(px(ALL))
                    .overflow_hidden()
                    .py_1()
                    .children(rows),
            )
    }

    fn http_answer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let asked = &self.watched.asked;
        let path = asked.request.path(asked.last);
        let address = self.settings.tools.http_address(&path);
        let ways = [
            (Shown::Answer, text.tools.answer),
            (
                Shown::Code(Language::JavaScript),
                Language::JavaScript.name(),
            ),
            (Shown::Code(Language::Python), Language::Python.name()),
        ];
        let chips = ways.map(|(shown, name)| {
            chip(name, shown == asked.shown).on_click(cx.listener(move |this, _, _, cx| {
                this.watched.asked.shown = shown;
                cx.notify();
            }))
        });
        let shared = self.engine.shared().clone();
        let (body, language, copy) = match asked.shown {
            Shown::Answer => {
                let answer = asked.answer.clone();
                let copy = answer.is_some().then(|| {
                    self.copy_button(
                        "answer",
                        text.tools.copy_address,
                        move |_| indented(&tools::ask(&shared, &path).unwrap_or_default()),
                        cx,
                    )
                });
                let body = answer.unwrap_or_else(|| text.tools.no_answer.into());
                (body, Language::JavaScript, copy)
            }
            Shown::Code(language) => {
                let real = language.request(asked.request, &address);
                let shown = language.request(asked.request, &self.hidden(&address));
                let copy =
                    self.copy_button("answer", text.tools.copy_address, move |_| real.clone(), cx);
                (shown, language, Some(copy))
            }
        };
        let again = (asked.shown == Shown::Answer).then(|| {
            Button::new("ask-again")
                .framed()
                .icon(Icon::new(IconName::RefreshCw))
                .label(text.tools.ask_again)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.watched.asked.look(this.engine.shared());
                    cx.notify();
                }))
        });
        let styles = highlights(&body, language);
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                // The choice stays in place whatever the buttons are.
                h_flex()
                    .h(px(28.))
                    .justify_between()
                    .text_size(px(12.))
                    .child(choices("answer-ways", chips.into()))
                    .child(
                        h_flex()
                            .gap_2()
                            .children(again)
                            .children(copy.map(|copy| copy.framed())),
                    ),
            )
            .child(code_panel(body, styles, ALL, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, Request};

    #[test]
    fn examples_ask_for_the_address() {
        for request in Request::ALL {
            let url = format!("http://127.0.0.1:1{}", request.path(Some(12)));
            for language in [Language::JavaScript, Language::Python] {
                assert!(
                    language
                        .request(request, &url)
                        .contains(&format!("\"{url}\""))
                );
            }
        }
    }
}
