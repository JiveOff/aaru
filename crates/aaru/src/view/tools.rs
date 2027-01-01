//! Settings of the WebSocket and of HTTP for other tools, and what goes through them.

mod http;

use std::collections::BTreeSet;

use aaru_core::local::server;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::checkbox::Checkbox;
use serde_json::Value;

use self::http::Asked;
use super::settings::{CONTENT_WIDTH, block, choices, setting};
use super::*;
use crate::tools::{self, Passed, Tools};

/// The first events are about the fight, the others about the rest of the game.
const FIGHT: [&str; 7] = [
    "fight",
    "fight_end",
    "hit",
    "action",
    "reaction",
    "application",
    "buff",
];
const PANEL: f32 = 352.;
const ADDRESS: f32 = 256.;
const LINES: usize = 80;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    WebSocket,
    Http,
}

/// What the user looks at, on this page only: tools choose their own events.
pub struct Watched {
    way: Way,
    asked: Asked,
    events: BTreeSet<&'static str>,
    paused: Option<Vec<Passed>>,
    opened: Option<u64>,
    language: Language,
    /// The user asked for a new key, and has not confirmed yet.
    pub(super) changing_key: bool,
}

impl Default for Watched {
    fn default() -> Self {
        Self {
            way: Way::WebSocket,
            asked: Asked::default(),
            events: ["hit", "action", "reaction"].into(),
            paused: None,
            opened: None,
            language: Language::JavaScript,
            changing_key: false,
        }
    }
}

impl Watched {
    fn events(&self) -> Vec<&'static str> {
        let all = server::EVENTS.into_iter();
        all.filter(|event| self.events.contains(event)).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    JavaScript,
    Python,
}

impl Language {
    const fn name(self) -> &'static str {
        match self {
            Self::JavaScript => "JavaScript",
            Self::Python => "Python",
        }
    }

    fn example(self, address: &str, events: &[&'static str]) -> String {
        let joint = if address.contains('?') { '&' } else { '?' };
        let url = format!("{address}{joint}events={}", events.join(","));
        let mut code = match self {
            Self::JavaScript => format!(
                "const aaru = new WebSocket(\n  \"{url}\"\n);\n\n\
                 aaru.onmessage = ({{ data }}) => {{\n  const e = JSON.parse(data);\n"
            ),
            Self::Python => format!(
                "# pip install websockets\nimport json\n\
                 from websockets.sync.client import connect\n\n\
                 url = \"{url}\"\nwith connect(url) as aaru:\n  \
                 for message in aaru:\n    e = json.loads(message)\n"
            ),
        };
        for event in events {
            code += &match self {
                Self::JavaScript => format!(
                    "  if (e.type === \"{event}\") {{\n    console.log({});\n  }}\n",
                    fields(event).0
                ),
                Self::Python => format!(
                    "    if e[\"type\"] == \"{event}\":\n      print({})\n",
                    fields(event).1
                ),
            };
        }
        if self == Self::JavaScript {
            code += "};\n";
        }
        code
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::JavaScript => &["const", "new", "if", "for", "of", "await"],
            Self::Python => &["import", "from", "with", "as", "for", "in", "if"],
        }
    }
}

fn fields(event: &str) -> (&'static str, &'static str) {
    match event {
        "state" => ("e.status, e.place?.name", r#"e["status"], e["place"]"#),
        "fight" => ("e.dps", r#"e["dps"]"#),
        "fight_end" => ("e.log.events.length", r#"len(e["log"]["events"])"#),
        "hit" => ("e.damage, e.element", r#"e["damage"], e["element"]"#),
        "action" => ("e.by.name, e.action", r#"e["by"]["name"], e["action"]"#),
        "reaction" => ("e.reaction, e.to?.name", r#"e["reaction"], e["to"]"#),
        "application" => ("e.element, e.to?.name", r#"e["element"], e["to"]"#),
        "buff" => ("e.name, e.to?.name", r#"e["name"], e["to"]"#),
        "exploration" => (
            "e.area.name, e.explored",
            r#"e["area"]["name"], e["explored"]"#,
        ),
        "wish" => ("e.name, e.stars", r#"e["name"], e["stars"]"#),
        "item" => ("e.name, e.gained", r#"e["name"], e["gained"]"#),
        "character" => (
            "e.character.name, e.level",
            r#"e["character"]["name"], e["level"]"#,
        ),
        "gear" => (
            "e.character.name, e.weapon?.name",
            r#"e["character"]["name"], e["weapon"]"#,
        ),
        _ => ("e.name", r#"e["name"]"#),
    }
}

/// On this page, only the panels take the whole width.
fn narrow(row: impl IntoElement) -> Div {
    v_flex().max_w(px(CONTENT_WIDTH)).child(row)
}

fn color(event: &str) -> Hsla {
    match event {
        "hit" => theme::orange(),
        "action" => theme::violet(),
        "reaction" => theme::yellow(),
        "application" => theme::element(Affinity::Hydro),
        "buff" => theme::element(Affinity::Anemo),
        "wish" | "achievement" | "item" | "character" | "gear" | "exploration" => theme::green(),
        _ => theme::secondary(),
    }
}

fn highlights(code: &str, language: Language) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut found = Vec::new();
    let mut start = 0;
    for line in code.split_inclusive('\n') {
        let mut at = start;
        if line.starts_with('#') {
            found.push((start..start + line.len(), theme::muted().into()));
        } else {
            for (i, part) in line.split('"').enumerate() {
                if i % 2 == 1 {
                    // With its quotes.
                    found.push((at - 1..at + part.len() + 1, theme::green().into()));
                } else {
                    let mut word = at;
                    for piece in part.split_inclusive(|c: char| !c.is_alphanumeric()) {
                        let name = piece.trim_end_matches(|c: char| !c.is_alphanumeric());
                        if language.keywords().contains(&name) {
                            found.push((word..word + name.len(), theme::accent().into()));
                        }
                        word += piece.len();
                    }
                }
                at += part.len() + 1;
            }
        }
        start += line.len();
    }
    found
}

pub(super) fn address_box(address: String) -> Div {
    h_flex()
        .h(px(CONTROL))
        .px_3()
        .rounded(px(CORNER))
        .bg(theme::raised())
        .border_1()
        .border_color(theme::edge())
        .child(address)
}

impl Stats {
    pub(super) fn tools(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let tools = &self.settings.tools;
        let on = Toggle::new("tools")
            .checked(tools.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_tools(|tools| tools.on = on, cx);
            }));
        let packets = Toggle::new("packets")
            .checked(tools.packets)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_tools(|tools| tools.packets = on, cx);
            }));
        v_flex()
            .gap_6()
            .child(narrow(on.row(
                text.tools.open_to_tools,
                Some(text.tools.open_to_tools_detail),
            )))
            .children(model.tools.error.as_ref().map(|error| {
                div()
                    .text_color(theme::red())
                    .child(format!("{} ({error})", text.tools.failed))
            }))
            .when(tools.on, |this| {
                this.child(narrow(self.allowed_tools(model, cx)))
                    .child(block(text.tools.address, self.tools_address(cx)))
                    .child(self.ways(cx))
                    .map(|this| match self.watched.way {
                        Way::WebSocket => {
                            this.child(block(text.tools.events, self.events(cx))).child(
                                h_flex()
                                    .items_start()
                                    .gap_3()
                                    .child(self.live_events(model, cx))
                                    .child(self.example(cx)),
                            )
                        }
                        Way::Http => this.child(self.over_http(cx)),
                    })
                    .child(narrow(block(text.tools.danger_zone, self.danger_zone(cx))))
                    .when(server::DEBUG, |this| {
                        let packets =
                            packets.row(text.tools.packets, Some(text.tools.packets_detail));
                        this.child(narrow(packets))
                    })
            })
    }

    /// The key stays hidden: the window may be on a stream.
    fn hidden(&self, address: &str) -> String {
        let key = &self.settings.tools.key;
        if key.is_empty() {
            return address.to_owned();
        }
        address.replace(key, "••••••••")
    }

    fn tools_address(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let tools = &self.settings.tools;
        let mut line =
            |id, name, address: String, pages: &[(IconName, &'static str, &'static str)]| {
                let shown = self.hidden(&address);
                let copy =
                    self.copy_button(id, text.tools.copy_address, move |_| address.clone(), cx);
                // The buttons wrap beside the name, not under it.
                let buttons = h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .gap_2()
                    .child(address_box(shown).w(px(ADDRESS)))
                    .child(copy.framed())
                    .children(pages.iter().map(|(icon, label, page)| {
                        let page = *page;
                        Button::new(page)
                            .framed()
                            .icon(Icon::new(*icon))
                            .label(*label)
                            .on_click(move |_, _, cx| cx.open_url(&document(page)))
                    }));
                let name = small(name).w(px(72.)).flex_shrink_0();
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(name.line_height(px(CONTROL)))
                    .child(buttons)
            };
        let socket_pages = [
            (IconName::BookOpen, text.tools.documentation, "websocket.md"),
            (
                IconName::AppWindow,
                text.tools.example_page,
                "websocket-example.html",
            ),
            (IconName::FileCode, text.tools.schema, "aaru.proto"),
        ];
        let http_pages = [
            (IconName::BookOpen, text.tools.documentation, "http.md"),
            (IconName::FileCode, "OpenAPI", "openapi.json"),
        ];
        v_flex()
            .gap_2()
            .child(line("address", "WebSocket", tools.address(), &socket_pages))
            .child(line(
                "http-address",
                "HTTP",
                tools.http_address("/"),
                &http_pages,
            ))
            .child(small(text.tools.address_detail))
    }

    fn ways(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let ways = [
            (Way::WebSocket, text.tools.follow),
            (Way::Http, text.tools.ask),
        ];
        let chips = ways.map(|(way, name)| {
            chip(name, way == self.watched.way).on_click(cx.listener(move |this, _, _, cx| {
                this.watched.way = way;
                if way == Way::Http {
                    this.watched.asked.look(this.engine.shared());
                }
                cx.notify();
            }))
        });
        h_flex().child(choices("tools-ways", chips.into()))
    }

    fn events(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let (fight, game): (Vec<_>, Vec<_>) = server::EVENTS
            .into_iter()
            .partition(|event| FIGHT.contains(event));
        let group = |title, events: Vec<&'static str>| {
            panel()
                .flex_1()
                .px_4()
                .py_3()
                .gap_3()
                .child(small(title))
                .children(events.into_iter().map(|event| self.event(event, cx)))
        };
        v_flex()
            .gap_2()
            .child(small(text.tools.events_detail))
            .child(
                h_flex()
                    .items_stretch()
                    .gap_3()
                    .child(group(text.tools.events_fight, fight))
                    .child(group(text.tools.events_game, game)),
            )
    }

    fn event(&self, event: &'static str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (name, detail) = self.text().event(event);
        let checked = self.watched.events.contains(event);
        press(event, name)
            .role(Role::CheckBox)
            .selected(checked)
            .items_start()
            .gap_2()
            .on_click(cx.listener(move |this, _, _, cx| {
                let watched = &mut this.watched;
                if !watched.events.remove(event) {
                    watched.events.insert(event);
                }
                watched.paused = None;
                cx.notify();
            }))
            // The whole row is the button.
            .child(
                div()
                    .pt(px(2.))
                    .child(Checkbox::new(event).checked(checked).tab_stop(false)),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(name)
                            .child(small(event).font_family(cx.theme().mono_font_family.clone())),
                    )
                    .child(small(detail)),
            )
    }

    fn live_events(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let watched = &self.watched;
        let events = watched.events();
        let live = || model.tools.passed(&events);
        let shown: Vec<&Passed> = match &watched.paused {
            Some(paused) => paused.iter().collect(),
            None => live(),
        };
        let clients = model.tools.clients();
        let pause = if watched.paused.is_some() {
            Button::new("resume")
                .icon(Icon::new(IconName::Play))
                .label(text.tools.resume)
        } else {
            Button::new("pause")
                .icon(Icon::new(IconName::Pause))
                .label(text.tools.pause)
        };
        let pause = pause.framed().on_click(cx.listener(|this, _, _, cx| {
            let events = this.watched.events();
            this.watched.paused = match this.watched.paused.take() {
                Some(_) => None,
                None => {
                    let model = this.engine.model();
                    let passed = model.tools.passed(&events);
                    Some(passed.into_iter().cloned().collect())
                }
            };
            cx.notify();
        }));
        let dot = if clients > 0 {
            theme::green()
        } else {
            theme::muted()
        };
        let head = head(text.tools.live_events).child(
            h_flex()
                .gap_2()
                .child(div().size(px(7.)).rounded_full().bg(dot))
                .child(small_text(text.connected_tools(clients)))
                .child(pause),
        );
        let rows: Vec<AnyElement> = shown.iter().map(|p| self.passed(p, cx)).collect();
        let body = if rows.is_empty() {
            let empty = if watched.events.is_empty() {
                text.tools.no_event_chosen
            } else {
                text.tools.no_event_yet
            };
            div().px_4().py_3().child(small(empty)).into_any_element()
        } else {
            v_flex()
                .size_full()
                .py_1()
                .children(rows)
                .overflow_y_scrollbar()
                .into_any_element()
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(head)
            .child(panel().w_full().h(px(PANEL)).overflow_hidden().child(body))
    }

    fn passed(&self, passed: &Passed, cx: &mut Context<Self>) -> AnyElement {
        let mono = cx.theme().mono_font_family.clone();
        let number = passed.number;
        let opened = self.watched.opened == Some(number);
        let cancelled = passed.message["cancelled"] == true;
        let row = press(("passed", number), passed.kind)
            .px_4()
            .py(px(4.))
            .gap_2()
            .text_size(px(12.))
            .when(opened, |this| this.bg(theme::hover()))
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, _, cx| {
                let opened = &mut this.watched.opened;
                *opened = (*opened != Some(number)).then_some(number);
                cx.notify();
            }))
            .child(
                div()
                    .w(px(56.))
                    .flex_shrink_0()
                    .text_color(theme::muted())
                    .child(passed.at.format("%H:%M:%S").to_string()),
            )
            .child(
                div()
                    .w(px(84.))
                    .flex_shrink_0()
                    .font_family(mono.clone())
                    .text_color(color(passed.kind))
                    .child(passed.kind),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(cancelled, |this| {
                        this.line_through().text_color(theme::muted())
                    })
                    .child(self.told(&passed.message)),
            );
        let content = opened.then(|| {
            let json = serde_json::to_string_pretty(&passed.message).unwrap_or_default();
            let shared = self.engine.shared().clone();
            let message = passed.message.clone();
            let copy = self.copy_button(
                "passed-message",
                self.text().tools.copy_event,
                move |_| tools::whole(&shared, &message),
                cx,
            );
            v_flex()
                .px_4()
                .pb_2()
                .gap_1()
                .bg(theme::hover())
                .child(h_flex().child(copy.framed()))
                .child(
                    div()
                        .font_family(mono)
                        .text_size(px(11.5))
                        .text_color(theme::secondary())
                        .child(first_lines(&json)),
                )
        });
        v_flex()
            .flex_shrink_0()
            .child(row)
            .children(content)
            .into_any_element()
    }

    fn told(&self, message: &Value) -> String {
        let text = self.text();
        let name = |of: &str| {
            let name = message.pointer(of).and_then(Value::as_str);
            name.unwrap_or("?").to_owned()
        };
        let number = |of: &str| message[of].as_f64().unwrap_or_default();
        let to = |line: String| match message["to"]["name"].as_str() {
            Some(enemy) => format!("{line} → {enemy}"),
            None => line,
        };
        match message["type"].as_str().unwrap_or_default() {
            "state" => match message["place"]["name"].as_str() {
                Some(_) => name("/place/name"),
                None => name("/status"),
            },
            "fight" => format!(
                "{} DPS · {}",
                text.number(number("dps")),
                text.number(number("damage"))
            ),
            "hit" => {
                let amount = text.number(number("damage") + number("absorbed"));
                let crit = if message["crit"] == true { " crit" } else { "" };
                to(format!("{amount}{crit} · {}", name("/from/name")))
            }
            "action" => {
                let step = message["step"].as_u64();
                let step = step.map(|step| format!(" {step}")).unwrap_or_default();
                let held = if message["held"] == true { " held" } else { "" };
                format!("{} · {}{step}{held}", name("/by/name"), name("/action"))
            }
            "reaction" => to(format!("{} · {}", name("/reaction"), name("/from/name"))),
            "application" => to(format!("{} · {}", name("/element"), name("/from/name"))),
            "buff" => {
                let over = if message["until"].is_null() {
                    String::new()
                } else {
                    format!(" · {}", text.tools.buff_over)
                };
                to(format!("{} · {}", name("/name"), name("/from/name"))) + &over
            }
            "exploration" => {
                let explored = text.percent(number("explored"));
                format!("{} · {explored}", name("/area/name"))
            }
            "wish" => format!("{} · {}★", name("/name"), number("stars")),
            "item" => format!("{} · +{}", name("/name"), text.number(number("gained"))),
            "character" => format!(
                "{} · {} {}",
                name("/character/name"),
                text.level,
                number("level")
            ),
            "gear" => format!("{} · {}", name("/character/name"), name("/weapon/name")),
            "achievement" => name("/name"),
            _ => String::new(),
        }
    }

    fn example(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let language = self.watched.language;
        let events = self.watched.events();
        // Ready to run once copied.
        let real = language.example(&self.settings.tools.address(), &events);
        let shown = language.example(&self.hidden(&self.settings.tools.address()), &events);
        let chips = [Language::JavaScript, Language::Python].map(|choice| {
            chip(choice.name(), choice == language).on_click(cx.listener(move |this, _, _, cx| {
                this.watched.language = choice;
                cx.notify();
            }))
        });
        let styles = highlights(&shown, language);
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                head(text.tools.example).child(
                    h_flex()
                        .gap_2()
                        .text_size(px(12.))
                        .child(choices("example-language", chips.into()))
                        .child(
                            self.copy_button(
                                "example",
                                text.tools.copy_address,
                                move |_| real.clone(),
                                cx,
                            )
                            .framed(),
                        ),
                ),
            )
            .child(code_panel(shown, styles, PANEL, cx))
    }

    fn danger_zone(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let new_key = if self.watched.changing_key {
            let confirm = Button::new("confirm-key")
                .risky()
                .label(text.tools.confirm_key)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.watched.changing_key = false;
                    this.edit_tools(|tools| tools.key.clear(), cx);
                }));
            let cancel = Button::new("keep-key")
                .framed()
                .label(text.tools.cancel)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.watched.changing_key = false;
                    cx.notify();
                }));
            // Not under the mouse, for a double click to change nothing.
            h_flex()
                .flex_shrink_0()
                .gap_2()
                .child(confirm)
                .child(cancel)
        } else {
            let ask = Button::new("new-key")
                .framed()
                .icon(Icon::new(IconName::RefreshCw))
                .label(text.tools.new_key)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.watched.changing_key = true;
                    cx.notify();
                }));
            h_flex().flex_shrink_0().child(ask)
        };
        let keyless = Toggle::new("keyless")
            .checked(self.settings.tools.keyless)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_tools(|tools| tools.keyless = on, cx);
            }));
        v_flex()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::red().opacity(0.35))
            .child(div().px_4().py_3().child(setting(
                text.tools.change_key,
                Some(text.tools.change_key_detail),
                new_key,
            )))
            .child(
                div()
                    .px_4()
                    .py_3()
                    .border_t_1()
                    .border_color(theme::border())
                    // Never by a click beside the switch.
                    .child(setting(
                        text.tools.keyless,
                        Some(text.tools.keyless_detail),
                        keyless.alone(text.tools.keyless),
                    )),
            )
    }

    /// The server starts again only if it must: that disconnects the tools.
    pub(super) fn let_tools_ask(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.settings.tools.on == on {
            self.settings.tools.by_default = false;
            self.save();
        } else {
            self.edit_tools(|tools| tools.on = on, cx);
        }
    }

    fn edit_tools(&mut self, edit: impl FnOnce(&mut Tools), cx: &mut Context<Self>) {
        edit(&mut self.settings.tools);
        self.settings.tools.by_default = false;
        let key = self.settings.tools.make_key();
        self.engine.set_tools(&self.settings.tools);
        self.save();
        if let Err(e) = key {
            self.error = Some(format!("{e:#}"));
        }
        cx.notify();
    }
}

/// Address of a file of `docs/`.
fn document(name: &str) -> String {
    format!("{}{name}", updates::DOCS)
}

fn first_lines(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().take(LINES).collect();
    if text.lines().nth(LINES).is_some() {
        lines.push("…");
    }
    lines.join("\n")
}

/// Above a panel.
fn head(title: &'static str) -> Div {
    h_flex()
        .h(px(28.))
        .justify_between()
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
}

fn code_panel(
    code: String,
    styles: Vec<(Range<usize>, HighlightStyle)>,
    height: f32,
    cx: &App,
) -> impl IntoElement + use<> {
    panel().w_full().h(px(height)).overflow_hidden().child(
        div()
            .size_full()
            .px_4()
            .py_3()
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(px(11.5))
            .text_color(theme::secondary())
            .child(StyledText::new(code).with_highlights(styles))
            .overflow_y_scrollbar(),
    )
}

fn panel() -> Div {
    v_flex()
        .min_w_0()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::raised().opacity(0.5))
}

#[cfg(test)]
mod tests {
    // Not `*`: gpui has its own `test`.
    use aaru_core::local::server;

    use super::{Language, document, highlights};

    /// The application has no repository of its own in its manifest.
    #[test]
    fn documents_are_on_github() {
        let page = document("aaru.proto");
        assert_eq!(
            page,
            "https://github.com/JiveOff/aaru/blob/main/docs/aaru.proto"
        );
    }

    #[test]
    fn examples_ask_for_the_events_on_display() {
        let with_key = "ws://127.0.0.1:1/?key=k";
        let code = Language::JavaScript.example(with_key, &["hit", "wish"]);
        assert!(code.contains("?key=k&events=hit,wish\""));
        assert!(code.contains("console.log(e.damage, e.element)"));
        let code = Language::Python.example("ws://127.0.0.1:1/", &server::EVENTS);
        assert!(code.contains("127.0.0.1:1/?events=state,"));
        for (range, _) in highlights(&code, Language::Python) {
            assert!(code.get(range).is_some());
        }
        let found = highlights("const a = \"é\";\n", Language::JavaScript);
        let found: Vec<_> = found.into_iter().map(|(range, _)| range).collect();
        assert_eq!(found, [0..5, 10..14]);
    }
}
