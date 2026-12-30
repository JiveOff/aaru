//! Sending the account to Teyvat.me, in the settings.

use aaru_core::export::leyline::Part;
use aaru_core::export::teyvat::{KEYS, Key, page};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;

use super::settings::{block, setting, with_choices};
use super::tools::address_box;
use super::*;
use crate::teyvat::{Sending, State, is_ready};

/// In the order shown, two by two.
const PARTS: [Part; 8] = [
    Part::Characters,
    Part::Weapons,
    Part::Artifacts,
    Part::Materials,
    Part::Achievements,
    Part::Exploration,
    Part::Profile,
    Part::Rank,
];

/// The field for the key. Belongs to the window, and never holds a key already kept.
pub struct KeyField {
    input: Entity<InputState>,
    /// What was typed last is not a key.
    wrong: bool,
    _listening: Subscription,
}

impl KeyField {
    pub fn new(window: &mut Window, cx: &mut Context<Stats>) -> Self {
        let input = cx.new(|cx| {
            let state = InputState::new(window, cx);
            state.masked(true).placeholder("gdt_…")
        });
        let listening = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.keep_teyvat_key(window, cx),
            InputEvent::Change => {
                if let Some(field) = &mut this.teyvat_key {
                    field.wrong = false;
                }
                cx.notify();
            }
            _ => {}
        });
        Self {
            input,
            wrong: false,
            _listening: listening,
        }
    }
}

impl Stats {
    pub(super) fn teyvat(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().teyvat;
        let on = Toggle::new("teyvat")
            .checked(self.settings.teyvat.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_teyvat(|teyvat| teyvat.on = on, cx);
            }));
        let mut rows = Vec::new();
        if self.settings.teyvat.on {
            let live = Toggle::new("teyvat-live")
                .checked(self.settings.teyvat.live)
                .on_change(cx.listener(|this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit_teyvat(|teyvat| teyvat.live = on, cx);
                }));
            rows = vec![
                block(text.key, self.teyvat_key(model, cx)).into_any_element(),
                self.teyvat_parts(cx).into_any_element(),
                live.row(text.live, Some(text.live_detail))
                    .into_any_element(),
            ];
            if model.teyvat.has_key() {
                rows.push(self.teyvat_state(model, cx).into_any_element());
            }
        }
        v_flex()
            .gap_6()
            .child(with_choices(on.row(text.name, Some(text.detail)), rows))
            .children(self.teyvat_points(model, cx))
    }

    /// The points take another way, whether the account is sent or not.
    fn teyvat_points(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        // Without an account, there is nobody to import for.
        model.uid?;
        let text = self.text();
        let import = Button::new("teyvat-points")
            .framed()
            .icon(Icon::new(IconName::Download))
            .label(text.map.import.open)
            .on_click(cx.listener(|this, _, window, cx| {
                this.go(Page::Map, window, cx);
                this.open_import(window, cx);
            }));
        Some(setting(
            text.teyvat.points,
            Some(text.teyvat.points_detail),
            import,
        ))
    }

    fn teyvat_key(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().teyvat;
        let find = Button::new("teyvat-find")
            .framed()
            .icon(Icon::new(IconName::ExternalLink))
            .label(text.find_key)
            .on_click(|_, _, cx| cx.open_url(KEYS));
        let row = h_flex().gap_2();
        let row = if model.teyvat.has_key() {
            let remove = Button::new("teyvat-remove")
                .framed()
                .icon(Icon::new(IconName::Trash))
                .label(text.remove_key)
                .on_click(cx.listener(|this, _, _, cx| this.set_teyvat_key(None, cx)));
            // Not the key: only that there is one.
            row.child(address_box("•".repeat(16)).flex_1())
                .child(remove)
        } else {
            let save = Button::new("teyvat-save")
                .framed()
                .icon(Icon::new(IconName::Check))
                .label(text.save_key)
                .on_click(cx.listener(|this, _, window, cx| this.keep_teyvat_key(window, cx)));
            let field = self.teyvat_key.as_ref();
            row.children(field.map(|field| {
                let input = Input::new(&field.input)
                    .h(px(CONTROL))
                    .rounded(px(CORNER))
                    .aria_label(text.key);
                div().flex_1().min_w_0().child(input)
            }))
            .child(save)
        };
        let wrong = self.teyvat_key.as_ref().is_some_and(|field| field.wrong);
        let under = if wrong {
            small(text.not_a_key).text_color(theme::red())
        } else {
            small(text.key_detail)
        };
        v_flex().gap_2().child(row.child(find)).child(under)
    }

    fn teyvat_parts(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().teyvat;
        let row = |parts: &[Part]| {
            let parts = parts.iter().map(|part| {
                let part = self.teyvat_part(*part, cx);
                div().flex_1().min_w_0().child(part)
            });
            h_flex().items_start().gap_4().children(parts)
        };
        let rows: Vec<_> = PARTS.chunks(2).map(row).collect();
        v_flex()
            .gap_3()
            .child(
                v_flex()
                    .child(div().font_weight(FontWeight::MEDIUM).child(text.parts))
                    .child(small(text.parts_detail)),
            )
            .children(rows)
    }

    fn teyvat_part(&self, part: Part, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (name, detail) = self.text().teyvat.part(part);
        let checked = self.settings.teyvat.parts.contains(&part);
        press(name, name)
            .role(Role::CheckBox)
            .selected(checked)
            .items_start()
            .gap_2()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_teyvat(
                    |teyvat| {
                        if checked {
                            teyvat.parts.retain(|kept| *kept != part);
                        } else {
                            teyvat.parts.push(part);
                        }
                    },
                    cx,
                );
            }))
            // The whole row is the button.
            .child(
                div()
                    .pt(px(2.))
                    .child(Checkbox::new(name).checked(checked).tab_stop(false)),
            )
            .child(v_flex().min_w_0().child(name).children(detail.map(small)))
    }

    /// How the last attempt went, and what can be done.
    fn teyvat_state(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().teyvat;
        let sender = &model.teyvat;
        let ready = is_ready(model);
        let waits = if ready {
            text.soon
        } else {
            text.when_connected
        };
        let (color, title, detail) = match &sender.state {
            State::Nothing => (theme::muted(), text.nothing.into(), Some(waits.into())),
            State::Accepted => (theme::green(), text.accepted.into(), Some(waits.into())),
            State::Sending => (theme::orange(), text.sending.into(), None),
            State::Sent(at) => {
                let account = sender.destination.as_ref().and_then(|to| to.name.as_ref());
                let [before, after] = text.account;
                (
                    theme::green(),
                    format!("{} {}", text.sent, at.format("%H:%M")),
                    account.map(|name| format!("{before}{name}{after}")),
                )
            }
            State::KeyRefused => (
                theme::red(),
                text.key_refused.into(),
                Some(text.key_refused_detail.into()),
            ),
            State::Later(why) => (theme::orange(), text.later.into(), Some(why.clone())),
            State::Tomorrow => (
                theme::orange(),
                text.tomorrow.into(),
                Some(text.tomorrow_detail.into()),
            ),
            State::OtherAccount => (
                theme::red(),
                text.other_account.into(),
                Some(text.other_account_detail.into()),
            ),
            State::Failed(why) => (theme::red(), text.failed.into(), Some(why.clone())),
        };
        let title: String = title;
        let see = sender.destination.as_ref().map(|to| {
            let address = page(to);
            Button::new("teyvat-see")
                .framed()
                .icon(Icon::new(IconName::ExternalLink))
                .label(text.see)
                .on_click(move |_, _, cx| cx.open_url(&address))
        });
        let send = Button::new("teyvat-send")
            .framed()
            .icon(Icon::new(IconName::Upload))
            .label(text.send_now)
            .disabled(!ready || matches!(sender.state, State::Sending))
            .on_click(cx.listener(|this, _, _, cx| {
                this.engine.send_to_teyvat();
                cx.notify();
            }));
        h_flex()
            .justify_between()
            .gap_4()
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(dot(color))
                            .child(div().font_weight(FontWeight::MEDIUM).child(title)),
                    )
                    .children(detail.map(small_text)),
            )
            .child(h_flex().flex_shrink_0().gap_2().children(see).child(send))
    }

    fn keep_teyvat_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = &mut self.teyvat_key else {
            return;
        };
        let key = Key::new(&field.input.read(cx).value());
        field.wrong = key.is_none();
        if key.is_some() {
            let input = field.input.clone();
            input.update(cx, |input, cx| input.set_value("", window, cx));
            self.set_teyvat_key(key, cx);
        }
        cx.notify();
    }

    fn set_teyvat_key(&mut self, key: Option<Key>, cx: &mut Context<Self>) {
        let kept = self.engine.set_teyvat_key(key);
        self.error = kept.err().map(|e| format!("{e:#}"));
        cx.notify();
    }

    fn edit_teyvat(&mut self, edit: impl FnOnce(&mut Sending), cx: &mut Context<Self>) {
        edit(&mut self.settings.teyvat);
        self.engine.set_teyvat(&self.settings.teyvat);
        self.save();
        cx.notify();
    }
}
