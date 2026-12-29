//! On a character's page: what their talents and constellations do, as told by
//! gi.yatta.moe. Asked when the page is opened, and forgotten when Aaru closes.

use std::collections::HashMap;

use aaru_core::images;
use aaru_core::roster::Character;
use aaru_core::wiki::{self, Sheet, Span, Talent};

use super::characters::{MARGIN, heading, tint};
use super::*;

const LIST: f32 = 316.;
const ROW: f32 = 40.;

/// The answers, by address.
pub(super) type Sheets = HashMap<String, State>;

#[derive(Clone)]
pub(super) enum State {
    Asked,
    Found(Rc<Sheet>),
    Failed,
}

impl Stats {
    pub(super) fn skills(
        &self,
        model: &Model,
        c: &Character,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // The same switch as the images, which come from the same site.
        if !self.settings.images {
            return None;
        }
        let text = self.text();
        let lang = self.settings.language;
        let element = gear::depot(c.depot).and_then(|d| d.element());
        let address = wiki::address(c.avatar, element, lang)?;
        let lumine = model.roster.character(wiki::LUMINE).is_some();
        let content = match self.sheet_at(&address, lumine, cx) {
            State::Found(sheet) => self
                .talents(&sheet, c, (images::TALENTS, tint(c)), cx)
                .into_any_element(),
            State::Asked => small(text.characters.asking_talents).into_any_element(),
            State::Failed => h_flex()
                .gap_3()
                .child(small(text.characters.no_talents))
                .child(
                    Button::new("ask-again")
                        .small()
                        .label(text.characters.try_again)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.character_view.sheets.borrow_mut().remove(&address);
                            cx.notify();
                        })),
                )
                .into_any_element(),
        };
        Some(
            v_flex()
                .flex_shrink_0()
                .pb_8()
                .child(heading(
                    text.characters.talents_and_constellations,
                    String::new(),
                ))
                .child(div().px(px(MARGIN)).child(content))
                .into_any_element(),
        )
    }

    /// What is at this address, asked for the first time it is needed.
    fn sheet_at(&self, address: &str, lumine: bool, cx: &mut Context<Self>) -> State {
        if let Some(state) = self.character_view.sheets.borrow().get(address) {
            return state.clone();
        }
        let (lang, address) = (self.settings.language, address.to_owned());
        let mut sheets = self.character_view.sheets.borrow_mut();
        sheets.insert(address.clone(), State::Asked);
        let asked = address.clone();
        let answer = cx.background_spawn(async move { wiki::ask(&asked, lang, lumine) });
        cx.spawn(async move |this, cx| {
            let state = match answer.await {
                Ok(sheet) => State::Found(Rc::new(sheet)),
                Err(_) => State::Failed,
            };
            let _ = this.update(cx, |this, cx| {
                this.character_view
                    .sheets
                    .borrow_mut()
                    .insert(address, state);
                cx.notify();
            });
        })
        .detach();
        State::Asked
    }

    /// The list on the left, the one chosen on the right. `look`: folder of the images,
    /// and colour.
    #[expect(clippy::too_many_lines, reason = "older than the limit")]
    pub(super) fn talents(
        &self,
        sheet: &Sheet,
        c: &Character,
        (folder, color): (&str, Hsla),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let passives = sheet
            .passives
            .iter()
            .map(|t| (t, text.stats.passive.to_owned()));
        let constellations = sheet.constellations.iter().enumerate();
        let all: Vec<(&Talent, String)> = sheet
            .skills
            .iter()
            .map(|t| {
                let kind = match t.slot {
                    Some(0) => text.stats.attack,
                    Some(1) => text.stats.skill,
                    Some(_) => text.stats.burst,
                    None => text.stats.other,
                };
                (t, kind.to_owned())
            })
            .chain(passives)
            .chain(constellations.map(|(i, t)| (t, format!("C{}", i + 1))))
            .collect();
        let first_constellation = all.len() - sheet.constellations.len();
        let chosen = self.character_view.talent.min(all.len().saturating_sub(1));
        let mut rows = Vec::new();
        for (i, (talent, kind)) in all.iter().enumerate() {
            let locked = i >= first_constellation + c.constellations;
            rows.push(
                h_flex()
                    .id(("talent-row", i))
                    .h(px(ROW))
                    .px_2()
                    .gap(px(10.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::hover()))
                    .when(i == chosen, |this| this.bg(theme::selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.character_view.talent = i;
                        cx.notify();
                    }))
                    .child(
                        picture(folder, &talent.icon)
                            .size(px(26.))
                            .flex_shrink_0()
                            .when(locked, |this| this.opacity(0.35)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(locked, |this| this.text_color(theme::muted()))
                            .child(talent.name.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(kind.clone()),
                    ),
            );
        }
        let details = all.get(chosen).map(|(talent, kind)| {
            let level = talent.slot.map(|slot| c.talents[slot]);
            let kind = match level {
                Some(level) => format!("{kind} · {} {level}", text.full_level),
                None => kind.clone(),
            };
            let figures = talent.figures(level.unwrap_or(1));
            v_flex()
                .flex_1()
                .min_w_0()
                .p(px(18.))
                .gap(px(14.))
                .rounded(px(10.))
                .border_1()
                .border_color(theme::border())
                .bg(theme::raised())
                .child(
                    v_flex()
                        .child(
                            div()
                                .text_size(px(17.))
                                .line_height(px(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(talent.name.clone()),
                        )
                        .child(div().text_size(px(12.)).text_color(color).child(kind)),
                )
                .child(
                    div()
                        .line_height(px(21.))
                        .text_color(theme::secondary())
                        .child(styled(&talent.text)),
                )
                .when(!figures.is_empty(), |this| {
                    this.child(
                        v_flex()
                            .text_size(px(12.))
                            .children(figures.iter().map(figure)),
                    )
                })
        });
        h_flex()
            .items_start()
            .gap(px(18.))
            .child(v_flex().w(px(LIST)).flex_shrink_0().children(rows))
            .children(details)
    }
}

fn figure((name, value): &(String, String)) -> impl IntoElement + use<> {
    h_flex()
        .py(px(5.))
        .gap_4()
        .justify_between()
        .border_t_1()
        .border_color(theme::border())
        .child(
            div()
                .min_w_0()
                .text_color(theme::muted())
                .child(name.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .max_w(relative(0.6))
                .font_weight(FontWeight::MEDIUM)
                .child(value.clone()),
        )
}

/// The game's own colours: they are made for a dark background too.
fn styled(spans: &[Span]) -> StyledText {
    let mut whole = String::new();
    let mut styles = Vec::new();
    for span in spans {
        let start = whole.len();
        whole.push_str(&span.text);
        let style = HighlightStyle {
            color: span.color.map(|color| rgb(color).into()),
            font_style: span.italic.then_some(FontStyle::Italic),
            ..HighlightStyle::default()
        };
        if style != HighlightStyle::default() {
            styles.push((start..whole.len(), style));
        }
    }
    StyledText::new(whole).with_highlights(styles)
}
