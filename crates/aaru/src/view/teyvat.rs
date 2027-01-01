//! Sending the account to Teyvat.me and reading the points of its map, in the settings.

use aaru_core::export::leyline::Part;
use aaru_core::export::teyvat::{KEYS, Key, page};
use aaru_core::map::teyvat_map::{TOKENS, Token};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;

use super::map::ImportFrom;
use super::settings::{block, setting, with_choices};
use super::tools::address_box;
use super::*;
use crate::teyvat::points::PointsState;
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

/// What the player makes on the site, and pastes here.
#[derive(Clone, Copy, PartialEq)]
pub enum Secret {
    /// To send the account.
    Key,
    /// To read the points of the map.
    Token,
}

/// The field for one of them. Belongs to the window, and never holds one already kept.
pub struct SecretField {
    input: Entity<InputState>,
    /// What was typed last is not one, and why.
    wrong: Option<&'static str>,
    _listening: Subscription,
}

impl SecretField {
    pub fn new(secret: Secret, window: &mut Window, cx: &mut Context<Stats>) -> Self {
        let input = cx.new(|cx| {
            let state = InputState::new(window, cx);
            state.masked(true).placeholder(match secret {
                Secret::Key => "gdt_uk_…",
                Secret::Token => "gdt_pat_…",
            })
        });
        let listening =
            cx.subscribe_in(
                &input,
                window,
                move |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.keep_teyvat_secret(secret, window, cx),
                    InputEvent::Change => {
                        if let Some(field) = this.teyvat_field(secret) {
                            field.wrong = None;
                        }
                        cx.notify();
                    }
                    _ => {}
                },
            );
        Self {
            input,
            wrong: None,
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
            let chests = Toggle::new("teyvat-chests")
                .checked(self.settings.teyvat.chests)
                .on_change(cx.listener(|this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit_teyvat(|teyvat| teyvat.chests = on, cx);
                }));
            let kept = model.teyvat.has_key();
            rows = vec![
                block(text.key, self.teyvat_secret(Secret::Key, kept, cx)).into_any_element(),
                self.teyvat_parts(cx).into_any_element(),
                live.row(text.live, Some(text.live_detail))
                    .into_any_element(),
                chests
                    .row(text.chests, Some(text.chests_detail))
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
                this.open_import(ImportFrom::Teyvat, window, cx);
            }));
        let text = text.teyvat;
        let mut rows = vec![self.teyvat_follow(cx).into_any_element()];
        if self.settings.teyvat.follow {
            let kept = model.teyvat.points.has_token();
            let token = self.teyvat_secret(Secret::Token, kept, cx);
            rows.push(block(text.token, token).into_any_element());
            if kept {
                rows.push(self.points_state(model).into_any_element());
            }
        }
        Some(with_choices(
            setting(text.points, Some(text.points_detail), import),
            rows,
        ))
    }

    pub(super) fn teyvat_follow(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().teyvat;
        let follow = Toggle::new("teyvat-follow")
            .checked(self.settings.teyvat.follow)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_teyvat(|teyvat| teyvat.follow = on, cx);
            }));
        follow.row(text.follow, Some(text.follow_detail))
    }

    pub(super) fn points_state(&self, model: &Model) -> impl IntoElement + use<> {
        let text = self.text();
        let (color, words) = match model.teyvat.points.state {
            PointsState::Nothing => (theme::muted(), text.teyvat.points_waiting.into()),
            PointsState::Read(at) => {
                let at = at.format("%H:%M");
                (theme::green(), format!("{} {at}", text.teyvat.points_read))
            }
            PointsState::Failed(failure) => {
                let words = text.map.import.failure(failure).to_owned();
                (theme::red(), words)
            }
        };
        h_flex()
            .gap_2()
            .child(dot(color))
            .child(div().min_w_0().child(words))
    }

    fn teyvat_secret(
        &self,
        secret: Secret,
        kept: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text().teyvat;
        let (ids, name, detail, find, page) = match secret {
            Secret::Key => (
                ["teyvat-find", "teyvat-remove", "teyvat-save"],
                text.key,
                text.key_detail,
                text.find_key,
                KEYS,
            ),
            Secret::Token => (
                ["token-find", "token-remove", "token-save"],
                text.token,
                text.token_detail,
                text.find_token,
                TOKENS,
            ),
        };
        let find = Button::new(ids[0])
            .framed()
            .icon(Icon::new(IconName::ExternalLink))
            .label(find)
            .on_click(move |_, _, cx| cx.open_url(page));
        let field = match secret {
            Secret::Key => &self.teyvat_key,
            Secret::Token => &self.teyvat_token,
        };
        let row = h_flex().gap_2();
        let row = if kept {
            let remove = Button::new(ids[1])
                .framed()
                .icon(Icon::new(IconName::Trash))
                .label(text.remove_key)
                .on_click(cx.listener(move |this, _, _, cx| match secret {
                    Secret::Key => this.set_teyvat_key(None, cx),
                    Secret::Token => this.set_teyvat_token(None, false, cx),
                }));
            // Not the secret: only that there is one.
            row.child(address_box("•".repeat(16)).flex_1())
                .child(remove)
        } else {
            let save = Button::new(ids[2])
                .framed()
                .icon(Icon::new(IconName::Check))
                .label(text.save_key)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.keep_teyvat_secret(secret, window, cx);
                }));
            row.children(field.as_ref().map(|field| {
                let input = Input::new(&field.input)
                    .h(px(CONTROL))
                    .rounded(px(CORNER))
                    .aria_label(name);
                div().flex_1().min_w_0().child(input)
            }))
            .child(save)
        };
        let under = match field.as_ref().and_then(|field| field.wrong) {
            Some(wrong) => small(wrong).text_color(theme::red()),
            None => small(detail),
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
        let detail = match part {
            Part::Artifacts => {
                let hidden = &self.settings.hidden_rarities;
                self.text().export.left_out(hidden)
            }
            _ => detail.map(String::from),
        };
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
            .child(
                v_flex()
                    .min_w_0()
                    .child(name)
                    .children(detail.map(small_text)),
            )
    }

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
                let chests = (sender.chests > 0).then(|| {
                    let [one, more] = text.chests_sent;
                    let name = if sender.chests == 1 { one } else { more };
                    format!("{} {name}", sender.chests)
                });
                (
                    theme::green(),
                    format!("{} {}", text.sent, at.format("%H:%M")),
                    Some(
                        [account.map(|name| format!("{before}{name}{after}")), chests]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" · "),
                    )
                    .filter(|detail| !detail.is_empty()),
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

    fn teyvat_field(&mut self, secret: Secret) -> Option<&mut SecretField> {
        match secret {
            Secret::Key => self.teyvat_key.as_mut(),
            Secret::Token => self.teyvat_token.as_mut(),
        }
    }

    fn keep_teyvat_secret(&mut self, secret: Secret, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text().teyvat;
        let Some(field) = self.teyvat_field(secret) else {
            return;
        };
        let input = field.input.clone();
        let typed = input.read(cx).value();
        let (key, token) = (Key::new(&typed), Token::new(&typed));
        field.wrong = match (secret, &key, &token) {
            (Secret::Key, Some(_), _) | (Secret::Token, _, Some(_)) => None,
            (Secret::Key, None, Some(_)) => Some(text.a_token),
            (Secret::Key, None, None) => Some(text.not_a_key),
            (Secret::Token, Some(_), None) => Some(text.a_key),
            (Secret::Token, None, None) => Some(text.not_a_token),
        };
        if field.wrong.is_none() {
            input.update(cx, |input, cx| input.set_value("", window, cx));
            match secret {
                Secret::Key => self.set_teyvat_key(key, cx),
                Secret::Token => self.set_teyvat_token(token, false, cx),
            }
        }
        cx.notify();
    }

    pub(super) fn set_teyvat_token(
        &mut self,
        token: Option<Token>,
        read: bool,
        cx: &mut Context<Self>,
    ) {
        let kept = self.engine.set_teyvat_token(token, read);
        self.error = kept.err().map(|e| format!("{e:#}"));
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
