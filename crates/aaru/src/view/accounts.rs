//! The account at the top of the menu, and the list of the others under it.

use aaru_core::account::{Profile, Realm};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::popover::Popover;

use crate::accounts;
use crate::accounts::{Holding, Saved};

use super::*;

/// The menu's width without what surrounds the list: margins, padding and borders.
const LIST_WIDTH: f32 = SIDEBAR_WIDTH - 27.;
const LIST_HEIGHT: f32 = 320.;
const FRONT: &str = "account-front";

/// The accounts in the settings.
#[derive(Default)]
pub(super) struct AccountsView {
    deleting: Option<Deleting>,
    failed: bool,
}

struct Deleting {
    uid: Option<u64>,
    name: String,
    held: Holding,
    focus: FocusHandle,
}

impl Stats {
    /// Background, picture and nickname chosen in game. With several accounts, an arrow
    /// opens their list.
    pub(super) fn account_header(
        &self,
        model: &Model,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let several = others(model).next().is_some() && model.status != Status::Replay;
        let profile = model.account.profile.as_ref();
        // Without a profile, only wishes were imported: still a way back to the others.
        if profile.is_none() && !(several && model.can_choose()) {
            return None;
        }
        let card = self.account_front(profile, model.uid, height, several);
        if !several {
            return Some(card.into_any_element());
        }
        let stats = cx.entity();
        let list = Popover::new("accounts")
            .anchor(Anchor::TopLeft)
            .p(px(4.))
            .trigger_style(StyleRefinement::default().w_full())
            .trigger(card)
            .content(move |_, _, cx| {
                let menu = cx.entity();
                stats.update(cx, |this, cx| this.account_list(&menu, cx))
            });
        Some(div().flex_shrink_0().child(list).into_any_element())
    }

    fn account_front(
        &self,
        profile: Option<&Profile>,
        uid: Option<u64>,
        height: f32,
        several: bool,
    ) -> Press {
        let text = self.text();
        let shade = theme::sidebar();
        let name = self.account_name(profile, uid);
        let line = |content: String| {
            div()
                .truncate()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(theme::secondary())
                .child(content)
        };
        press_if(several, "profile", name.clone())
            .group(FRONT)
            .relative()
            .w_full()
            // For the focus: the picture covers the rest.
            .border_1()
            .border_color(transparent_black())
            .h(px(height))
            .flex_shrink_0()
            .overflow_hidden()
            .children(profile.map(|p| {
                picture("namecards", p.card)
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
            }))
            .child(div().absolute().size_full().bg(linear_gradient(
                0.,
                linear_color_stop(shade, 0.05),
                linear_color_stop(shade.opacity(0.), 1.),
            )))
            .child(
                h_flex()
                    .absolute()
                    .left(px(14.))
                    .right(px(14.))
                    .bottom(px(6.))
                    .gap(px(10.))
                    .children(profile.map(|p| avatar_picture(p.picture, 40.)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .line_height(px(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .children(
                                profile
                                    .map(|p| line(format!("{} {}", text.adventure_rank, p.rank))),
                            )
                            .children(
                                uid.and_then(Realm::of)
                                    .map(|realm| line(text.realm(realm).into())),
                            ),
                    )
                    .when(several, |this| {
                        // Only the arrow lights up: fading the card would fade its
                        // gradient too, and let the picture show through.
                        this.child(
                            div()
                                .flex_shrink_0()
                                .p(px(4.))
                                .mr(px(-4.))
                                .rounded(px(5.))
                                .text_color(theme::secondary())
                                .group_hover(FRONT, |style| {
                                    style
                                        .bg(theme::text().opacity(0.16))
                                        .text_color(theme::text())
                                })
                                .child(Icon::new(IconName::ChevronDown).size(px(16.))),
                        )
                    }),
            )
    }

    fn account_list<M: EventEmitter<DismissEvent>>(
        &self,
        menu: &Entity<M>,
        cx: &mut Context<Self>,
    ) -> Div {
        let model = self.engine.model();
        let free = model.can_choose();
        let shown = model.account.profile.as_ref();
        let first = self.account_row(shown, model.uid, true, true);
        let mut rows = vec![first.on_click({
            let menu = menu.clone();
            move |_, _, cx| menu.update(cx, |_, cx| cx.emit(DismissEvent))
        })];
        for saved in others(&model) {
            let uid = saved.uid;
            let row = self.account_row(saved.profile.as_ref(), uid, false, free);
            let menu = menu.clone();
            rows.push(row.when(free, |row| {
                row.on_click(cx.listener(move |this, _, window, cx| {
                    menu.update(cx, |_, cx| cx.emit(DismissEvent));
                    this.switch_account(uid, window, cx);
                }))
            }));
        }
        v_flex()
            .w(px(LIST_WIDTH))
            .child(
                v_flex()
                    .id("account-list")
                    .max_h(px(LIST_HEIGHT))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .when(!free, |this| {
                this.child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .child(small(self.text().status.other_accounts)),
                )
            })
    }

    fn account_row(
        &self,
        profile: Option<&Profile>,
        uid: Option<u64>,
        shown: bool,
        free: bool,
    ) -> Press {
        let text = self.text();
        let name = self.account_name(profile, uid);
        let rank = profile.map(|p| format!("{} {}", text.adventure_rank, p.rank));
        let realm = uid.and_then(Realm::of).map(|r| text.realm(r).to_owned());
        let id = ("account-row", uid.unwrap_or_default());
        press_if(free, id, name.clone())
            .w_full()
            .flex_shrink_0()
            .px(px(8.))
            .py(px(6.))
            .gap(px(10.))
            .rounded(px(5.))
            .border_1()
            .border_color(transparent_black())
            .when(free, |this| this.hover(|style| style.bg(theme::hover())))
            .when(!free, |this| this.opacity(0.5))
            .children(profile.map(|p| avatar_picture(p.picture, 32.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .child(name),
                    )
                    .children(rank.into_iter().chain(realm).map(|line| {
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .text_color(theme::muted())
                            .child(line)
                    })),
            )
            .when(shown, |this| {
                this.child(
                    Icon::new(IconName::Check)
                        .size(px(14.))
                        .flex_shrink_0()
                        .text_color(theme::accent()),
                )
            })
    }

    fn account_name(&self, profile: Option<&Profile>, uid: Option<u64>) -> String {
        match (profile, uid) {
            (Some(profile), _) => profile.nickname.clone(),
            (None, Some(uid)) => format!("UID {uid}"),
            (None, None) => self.text().status.older_data.into(),
        }
    }

    /// Stays on the same page, unless it is one of the previous account's fights.
    fn switch_account(&mut self, uid: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.show_account(uid);
        self.reset_search(window, cx);
        self.rows.scroll_to_item(0, ScrollStrategy::Top);
        if self.animated {
            self.motion.change_page();
        }
        cx.notify();
    }

    pub(super) fn show_account(&mut self, uid: Option<u64>) {
        self.engine.open_account(uid);
        self.forget_choices();
    }

    /// Another account is on display: what was open or chosen was the previous one's.
    pub(super) fn forget_choices(&mut self) {
        self.character_view.shown = None;
        (self.goal_view.adding, self.goal_view.editing) = (false, None);
        self.fight_view.opened = None;
        self.fights_view = FightsView::default();
        self.gift_window = None;
        if matches!(self.page, Page::Past(_) | Page::Live) {
            self.page = Page::Overview;
        }
    }
}

/// The section of the settings with the accounts, to delete one.
impl Stats {
    pub(super) fn accounts(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let known = |uid| model.saved.iter().any(|saved| saved.uid == uid);
        // Nothing is saved yet about an account that has just been seen for the first time.
        let new = model.uid.is_some() && !known(model.uid);
        let new = new.then(|| self.known_account(None, model.uid, model, cx));
        let saved = model.saved.iter();
        let saved =
            saved.map(|saved| self.known_account(saved.profile.as_ref(), saved.uid, model, cx));
        let rows: Vec<_> = new.into_iter().chain(saved).collect();
        let none = rows.is_empty();
        let failed = self.accounts_view.failed;
        v_flex()
            .gap_4()
            .child(small(if none {
                text.accounts.none
            } else {
                text.accounts.detail
            }))
            .children(failed.then(|| {
                div()
                    .text_color(theme::red())
                    .child(text.accounts.not_deleted)
            }))
            .child(v_flex().children(rows))
    }

    fn known_account(
        &self,
        profile: Option<&Profile>,
        uid: Option<u64>,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Div {
        let text = self.text();
        let shown = model.uid == uid;
        let profile = model.account.profile.as_ref().filter(|_| shown).or(profile);
        let name = self.account_name(profile, uid);
        let rank = profile.map(|p| format!("{} {}", text.adventure_rank, p.rank));
        let realm = uid.and_then(Realm::of).map(|r| text.realm(r).to_owned());
        let about: Vec<_> = rank.into_iter().chain(realm).collect();
        let playing = model.is_playing(uid);
        let delete = Button::new(("delete-account", uid.unwrap_or_default()))
            .framed()
            .icon(Icon::new(IconName::Trash))
            .label(text.accounts.delete)
            .disabled(!model.can_delete(uid))
            .on_click(cx.listener({
                let name = name.clone();
                move |this, _, window, cx| {
                    let focus = cx.focus_handle();
                    // For Escape.
                    focus.focus(window, cx);
                    this.accounts_view = AccountsView {
                        deleting: Some(Deleting {
                            uid,
                            name: name.clone(),
                            held: accounts::holding(uid),
                            focus,
                        }),
                        failed: false,
                    };
                    cx.notify();
                }
            }));
        h_flex()
            .gap(px(12.))
            .py(px(12.))
            .border_b_1()
            .border_color(theme::border())
            .child(
                div()
                    .size(px(40.))
                    .flex_shrink_0()
                    .children(profile.map(|p| avatar_picture(p.picture, 40.))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                            .when(shown, |this| {
                                this.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.))
                                        .text_color(theme::accent())
                                        .child(text.accounts.shown),
                                )
                            }),
                    )
                    .when(!about.is_empty(), |this| {
                        this.child(small_text(about.join(" · ")))
                    })
                    .when(playing, |this| this.child(small(text.accounts.playing))),
            )
            .child(delete)
    }

    pub(super) fn delete_window(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let deleting = self.accounts_view.deleting.as_ref()?;
        let text = self.text();
        let uid = deleting.uid;
        let keep = Button::new("keep-account")
            .framed()
            .label(text.tools.cancel)
            .on_click(cx.listener(|this, _, _, cx| this.close_deleting(cx)));
        let delete = Button::new("delete-account-now")
            .risky()
            .label(text.accounts.delete)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.delete_account(uid, window, cx);
            }));
        let title = text.delete_account(&deleting.name);
        let panel = self
            .dialog_panel(460., title, Self::close_deleting, cx)
            .child(text.deleted_with_account(deleting.held))
            .child(text.accounts.for_good)
            .child(small(text.accounts.not_the_game))
            .child(h_flex().justify_end().gap_2().child(keep).child(delete));
        Some(self.dialog(
            "delete-account-window",
            &deleting.focus,
            Self::close_deleting,
            |_, _, _| {},
            panel,
            cx,
        ))
    }

    fn close_deleting(&mut self, cx: &mut Context<Self>) {
        self.accounts_view.deleting = None;
        cx.notify();
    }

    fn delete_account(&mut self, uid: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let (deleted, changed) = {
            let mut model = self.engine.model();
            let before = model.uid;
            (model.delete_account(uid), before == uid)
        };
        self.accounts_view = AccountsView {
            deleting: None,
            failed: deleted.is_err(),
        };
        if changed {
            self.forget_choices();
            self.reset_search(window, cx);
        }
        cx.notify();
    }
}

fn others(model: &Model) -> impl Iterator<Item = &Saved> {
    model.saved.iter().filter(|saved| saved.uid != model.uid)
}
