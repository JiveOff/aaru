//! Screen shown while waiting for the game, then the player's welcome.

use std::time::Instant;

use crate::accounts::Saved;
use crate::assets::LOGO;

use super::characters::AFFINITIES;
use super::motion::smooth;
use super::*;

/// Without a profile after this delay, the application opens anyway.
const PROFILE_TIMEOUT: Duration = Duration::from_secs(20);
/// When replaying, everything is already there: just enough to see the animation.
const REPLAY_WAIT: Duration = Duration::from_millis(2600);
const GLYPH: f32 = 46.;
const GAP: f32 = 30.;
const LOGO_SIZE: f32 = 170.;
/// Moments of the welcome, in seconds.
const SPREAD: (f32, f32) = (0.45, 0.8);
const CARD_IN: (f32, f32) = (0.85, 0.4);
const CARD_OUT: (f32, f32) = (2.9, 0.4);
const CARD: (f32, f32) = (500., 238.);
/// Close enough to the target for the elements lit to stop moving.
const SETTLED: f32 = 0.005;
/// The same card, when choosing an account.
const CHOICE: (f32, f32) = (300., 143.);

pub(super) enum Stage {
    /// Waiting for the game, then for the profile.
    Loading,
    /// The profile has just arrived.
    Welcome(Instant),
    /// The application, and since when it has been shown.
    Open(Instant),
}

pub(super) struct Loader {
    started: Instant,
    frame: Instant,
    playing: Option<Instant>,
    /// Number of elements lit, from 0 to 7.
    lit: f32,
    /// The list of saved accounts is on display.
    choosing: bool,
}

impl Loader {
    pub(super) fn new() -> Self {
        Self {
            started: Instant::now(),
            frame: Instant::now(),
            playing: None,
            lit: 0.,
            choosing: false,
        }
    }
}

impl Stats {
    /// Progress, from 0 to 1, of an entrance that starts `delay` after opening.
    pub(super) fn enter(&self, delay: f32) -> f32 {
        match self.stage {
            Stage::Open(_) if !self.settings.animations => 1.,
            Stage::Open(at) => smooth(at.elapsed().as_secs_f32(), (delay, 0.55)),
            _ => 0.,
        }
    }

    pub(super) fn entering(&self) -> bool {
        matches!(self.stage, Stage::Open(_)) && self.enter(0.05) < 1.
    }

    /// The loading screen gives way after a delay, even if nothing changes.
    pub(super) fn leaving_soon(&self) -> bool {
        matches!(self.stage, Stage::Loading | Stage::Welcome(_))
            && matches!(self.engine.model().status, Status::Playing | Status::Replay)
    }

    /// Leaves the loading screen.
    fn open_app(&mut self) {
        self.stage = Stage::Open(Instant::now());
        self.change_blocks();
    }

    /// Moves on to the next step when it is time.
    pub(super) fn advance(&mut self, model: &Model, cx: &mut Context<Self>) {
        let now = Instant::now();
        match self.stage {
            Stage::Loading => {
                if model.status == Status::Playing {
                    self.loader.playing.get_or_insert(now);
                } else {
                    self.loader.playing = None;
                }
                let late = |since: Option<Instant>, limit| {
                    since.is_some_and(|since| now.duration_since(since) > limit)
                };
                let ready = match model.status {
                    Status::Playing => {
                        model.account.connected() || late(self.loader.playing, PROFILE_TIMEOUT)
                    }
                    Status::Replay => late(Some(self.loader.started), REPLAY_WAIT),
                    _ => false,
                };
                if ready {
                    self.preload(model, cx);
                    if self.settings.animations {
                        self.stage = Stage::Welcome(now);
                    } else {
                        self.open_app();
                    }
                }
            }
            Stage::Welcome(at) if at.elapsed().as_secs_f32() > CARD_OUT.0 + CARD_OUT.1 => {
                self.open_app();
            }
            _ => {}
        }
    }

    /// Decodes the large pictures of the first page during the welcome, so that
    /// they do not appear in the middle of its entrance.
    fn preload(&self, model: &Model, cx: &mut Context<Self>) {
        let team = shown_team(model).into_iter();
        let mut paths: Vec<String> = team.map(|id| image("splash", id)).collect();
        if let Some(profile) = &model.account.profile {
            paths.push(image("namecards", profile.card));
            paths.push(image("pictures", profile.picture));
        }
        for path in paths {
            let _ = cx.fetch_asset::<ImgResourceLoader>(&Resource::Embedded(path.into()));
        }
    }

    pub(super) fn loading(
        &mut self,
        model: &Model,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let welcome = match self.stage {
            Stage::Welcome(at) => Some(at.elapsed().as_secs_f32()),
            _ => None,
        };
        let step = self.loader.frame.elapsed().as_secs_f32().min(0.1);
        self.loader.frame = Instant::now();
        let target = match (&welcome, &model.status) {
            (Some(_), _) => 7.,
            (_, Status::Connecting) => 3.,
            (_, Status::Playing | Status::Replay) => 6.,
            _ => 0.,
        };
        let speed = if welcome.is_some() { 9. } else { 1.6 };
        let animated = self.settings.animations;
        self.loader.lit += (target - self.loader.lit) * (1. - (-step * speed).exp());
        if !animated || (target - self.loader.lit).abs() < SETTLED {
            self.loader.lit = target;
        }

        let idle = matches!(
            model.status,
            Status::Starting | Status::Waiting | Status::Opened
        ) && welcome.is_none();
        // Still otherwise, on an error for example: nothing to draw again.
        let choosing = self.loader.choosing && welcome.is_none();
        let moving = idle || welcome.is_some() || self.loader.lit != target;
        if animated && moving && !choosing {
            window.request_animation_frame();
        }
        let time = self.loader.started.elapsed().as_secs_f32();
        let spread = welcome.map_or(0., |t| smooth(t, SPREAD));
        let glyphs = AFFINITIES.iter().enumerate().map(|(i, element)| {
            let filled = (self.loader.lit - i as f32).clamp(0., 1.);
            // A wave of light runs through the elements while waiting.
            let crest = (time % 3.6) / 3.6 * 12. - 2.5;
            let wave = if idle && animated {
                (-(crest - i as f32).powi(2) / 1.4).exp()
            } else {
                0.
            };
            glyph(*element, filled.max(wave))
        });
        let row = h_flex()
            .absolute()
            .gap(px(GAP + spread * 90.))
            .opacity(1. - spread)
            .children(glyphs);

        let text = self.text();
        let (title, detail) = match model.status {
            Status::Playing | Status::Replay => (text.loading_profile, ""),
            _ => {
                let (_, title, detail) = self.explain(&model.status);
                (title, detail)
            }
        };
        let failed = matches!(
            model.status,
            Status::Failed(_) | Status::LoginMissed | Status::KeyLost
        );
        let error = match &model.status {
            Status::Failed(error) => Some(error.clone()),
            _ => None,
        };
        let caption = v_flex()
            .absolute()
            .top(relative(0.5))
            .mt(px(74.))
            .items_center()
            .gap_1()
            .opacity(1. - spread)
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(failed, |this| this.text_color(theme::red()))
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(460.))
                    .text_center()
                    .text_color(theme::muted())
                    .child(detail),
            )
            .children(self.restart_steps(&model.status))
            .children(error.map(|error| {
                div()
                    .max_w(px(460.))
                    .text_center()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(error)
            }));
        let browse = welcome.is_none() && model.status != Status::Replay && !model.saved.is_empty();
        if browse && self.loader.choosing {
            return self.choice(model, title, cx);
        }
        div()
            .id("loading")
            .relative()
            .size_full()
            .bg(theme::sidebar())
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .when(welcome.is_some(), |this| {
                this.on_click(cx.listener(|this, _, _, cx| {
                    this.open_app();
                    cx.notify();
                }))
            })
            .child(logo().opacity(1. - spread))
            .child(row)
            .child(caption)
            .children(welcome.map(|t| self.welcome_card(model, t)))
            .when(browse, |this| {
                this.child(
                    div().absolute().bottom(px(28.)).child(
                        Button::new("browse")
                            .ghost()
                            .small()
                            .label(text.browse_saved)
                            .on_click(cx.listener(|this, _, _, cx| this.browse(cx))),
                    ),
                )
            })
            .into_any_element()
    }

    fn browse(&mut self, cx: &mut Context<Self>) {
        let several = self.engine.model().saved.len() > 1;
        if several {
            self.loader.choosing = true;
        } else {
            self.open_app();
        }
        cx.notify();
    }

    /// Back to the loading screen, which goes on as usual if the game connects.
    pub(super) fn choose_account(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Loading;
        self.loader = Loader::new();
        self.loader.choosing = true;
        cx.notify();
    }

    fn open_account(&mut self, uid: Option<u64>, cx: &mut Context<Self>) {
        self.engine.open_account(uid);
        self.character = None;
        self.page = Page::Overview;
        self.loader.choosing = false;
        self.open_app();
        cx.notify();
    }

    /// The accounts with saved data. `status` tells what the game is doing.
    fn choice(&self, model: &Model, status: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let mut cards = Vec::new();
        for saved in &model.saved {
            let uid = saved.uid;
            let open = cx.listener(move |this, _, _, cx| this.open_account(uid, cx));
            cards.push(self.account_card(saved).on_click(open));
        }
        v_flex()
            .size_full()
            .bg(theme::sidebar())
            .items_center()
            .child(
                div()
                    .pt(px(56.))
                    .pb(px(28.))
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text.which_account),
            )
            .child(
                div().flex_1().min_h_0().w_full().child(
                    h_flex()
                        .size_full()
                        .px_6()
                        .flex_wrap()
                        .items_start()
                        .content_start()
                        .justify_center()
                        .gap(px(20.))
                        .children(cards)
                        .overflow_y_scrollbar(),
                ),
            )
            .child(
                v_flex()
                    .flex_shrink_0()
                    .items_center()
                    .py(px(20.))
                    .gap_2()
                    .child(small_text(status.into()))
                    .child(
                        Button::new("back")
                            .ghost()
                            .small()
                            .label(text.back)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.loader.choosing = false;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn account_card(&self, saved: &Saved) -> Stateful<Div> {
        let text = self.text();
        let shade = theme::sidebar();
        let profile = saved.profile.as_ref();
        let uid = saved.uid.map(|uid| format!("UID {uid}"));
        let level = profile.map(|p| format!("{} {}", text.adventure_rank, p.rank));
        // No profile when only wishes were imported from a file.
        let name = profile.map(|p| p.nickname.clone()).or_else(|| uid.clone());
        let mut details: Vec<String> = level.into_iter().collect();
        if profile.is_some() {
            details.extend(uid);
        }
        if saved.uid.is_none() {
            details.push(text.older_data.into());
        }
        div()
            .id(("account", saved.uid.unwrap_or_default()))
            .relative()
            .w(px(CHOICE.0))
            .h(px(CHOICE.1))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(12.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .cursor_pointer()
            .hover(|style| style.border_color(theme::accent()))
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
                    .bottom(px(12.))
                    .gap(px(12.))
                    .children(profile.map(|p| avatar_picture(p.picture, 52.)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .children(name),
                            )
                            .children(details.into_iter().map(|line| {
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .text_color(theme::secondary())
                                    .child(line)
                            })),
                    ),
            )
    }

    fn welcome_card(&self, model: &Model, t: f32) -> AnyElement {
        let text = self.text();
        let (shown, gone) = (smooth(t, CARD_IN), smooth(t, CARD_OUT));
        let profile = model.account.profile.as_ref();
        let late = smooth(t, (CARD_IN.0 + 0.2, 0.3));
        v_flex()
            .absolute()
            .items_center()
            .opacity(shown * (1. - gone))
            .mt(px((1. - shown) * 26. - gone * 14.))
            .children(profile.map(|p| {
                v_flex()
                    .items_center()
                    .child(
                        picture("namecards", p.card)
                            .w(px(CARD.0))
                            .h(px(CARD.1))
                            .rounded(px(14.))
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .mt(px(-48.))
                            .p(px(5.))
                            .rounded_full()
                            .bg(theme::sidebar())
                            .child(avatar_picture(p.picture, 92.)),
                    )
            }))
            .child(
                v_flex()
                    .items_center()
                    .mt(px(14. + (1. - late) * 12.))
                    .opacity(late)
                    .child(
                        div()
                            .text_color(theme::muted())
                            .text_size(px(14.))
                            .child(text.welcome),
                    )
                    .children(profile.map(|p| {
                        div()
                            .text_size(px(34.))
                            .line_height(px(44.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(p.nickname.clone())
                    })),
            )
            .into_any_element()
    }
}

/// Above the elements, with a blue halo around its pyramid.
fn logo() -> Div {
    let halo = theme::element(Affinity::Hydro).opacity(0.22);
    div()
        .absolute()
        .top(relative(0.5))
        .mt(px(-LOGO_SIZE - 40.))
        .size(px(LOGO_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .child(div().absolute().size(px(8.)).rounded_full().shadow(vec![
                    BoxShadow::new(px(0.), px(0.), halo)
                        .blur_radius(px(70.))
                        .spread_radius(px(45.)),
                ]))
        .child(img(LOGO).size_full())
}

/// An element: grey when off, coloured with a halo when lit.
fn glyph(element: Affinity, light: f32) -> impl IntoElement {
    let color = theme::element(element);
    let name = element.key().unwrap_or_default();
    let layer = || picture("glyphs", name).absolute().size(px(GLYPH));
    div()
        .relative()
        .size(px(GLYPH))
        .flex_shrink_0()
        // It does not move: this slowly, it would go in steps of whole pixels.
        .child(
            div()
                .absolute()
                .top(px(GLYPH / 2. - 4.))
                .left(px(GLYPH / 2. - 4.))
                .size(px(8.))
                .rounded_full()
                .shadow(vec![
                    BoxShadow::new(px(0.), px(0.), color.opacity(0.42 * light))
                        .blur_radius(px(34.))
                        .spread_radius(px(16.)),
                ]),
        )
        .child(layer().grayscale(true).opacity(0.2 * (1. - light)))
        .child(layer().opacity(light))
}
