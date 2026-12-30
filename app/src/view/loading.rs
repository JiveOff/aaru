//! Screen shown while waiting for the game, then the player's welcome.

use std::time::Instant;

use aaru_core::account::Realm;
use gpui_kit::component::Disableable as _;

use crate::accounts::Saved;
use crate::assets::LOGO;

use super::characters::AFFINITIES;
use super::logo::{Place, outline};
use super::motion::{glide, smooth};
use super::overview::{LOGO_LIGHT, LOGO_OUT, LOGO_SIZE, nothing_to_show};
use super::*;

/// Under the buttons of the last line. Any more, and the words, which are less high than the
/// buttons, look too far from the edge.
const LAST_LINE: f32 = 8.;
/// Without a profile after this delay, the application opens anyway.
const PROFILE_TIMEOUT: Duration = Duration::from_secs(20);
/// When replaying, everything is already there: just enough to see the animation.
const REPLAY_WAIT: Duration = Duration::from_millis(2600);
const GLYPH: f32 = 46.;
const GAP: f32 = 30.;
/// Moments of the welcome, in seconds: the elements lit give way to the player's
/// name, under the logo.
const SPREAD: (f32, f32) = (0.4, 0.6);
const NAME_IN: (f32, f32) = (0.65, 0.5);
const WELCOME: f32 = 1.9;
/// The logo then goes to its place in the overview, and turns into its outline.
/// It is nearly there, and faint, when the first blocks arrive.
const FLIGHT: f32 = 0.95;
const TURNING: (f32, f32) = (0., 0.45);
/// The menu comes from outside the window: it has some way to go.
const MENU: (f32, f32) = (0.45, 0.55);
const BLOCKS_IN: f32 = 0.55;
/// Light of the outline on the way: moment and light.
const OUTLINE: [(f32, f32); 4] = [(0., 0.), (0.22, 0.5), (0.42, 0.25), (0.75, LOGO_LIGHT)];
/// Where the logo waits, then welcomes.
const WAITING: Place = Place {
    x: 0.,
    y: -125.,
    size: 170.,
};
const WELCOMING: Place = Place {
    x: 0.,
    y: -102.,
    size: 210.,
};
/// The logo's arrival after the first questions.
const ARRIVAL: f32 = 0.8;
/// Close enough to the target for the elements lit to stop moving.
const SETTLED: f32 = 0.005;
/// The card of an account to choose.
const CHOICE: (f32, f32) = (300., 143.);

pub(super) enum Stage {
    /// First launch: the questions, see `Onboarding`.
    Onboarding,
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
    pub(super) choosing: bool,
    /// Where the logo left from when the application opened, if it was shown.
    left: Option<Place>,
    /// This screen was already shown for the login under way.
    waited: bool,
    /// The account on display when the application gave way to this screen.
    before: Option<Option<u64>>,
}

impl Loader {
    pub(super) fn new() -> Self {
        Self {
            started: Instant::now(),
            frame: Instant::now(),
            playing: None,
            lit: 0.,
            choosing: false,
            left: None,
            waited: false,
            before: None,
        }
    }
}

impl Stats {
    /// Progress, from 0 to 1, of an entrance that starts `delay` after opening.
    pub(super) fn enter(&self, delay: f32) -> f32 {
        // The logo goes first.
        let delay = match self.loader.left {
            Some(_) => delay + MENU.0,
            None => delay,
        };
        match self.stage {
            Stage::Open(_) if !self.animated => 1.,
            Stage::Open(at) => smooth(at.elapsed().as_secs_f32(), (delay, MENU.1)),
            _ => 0.,
        }
    }

    pub(super) fn entering(&self) -> bool {
        matches!(self.stage, Stage::Open(_)) && (self.enter(0.05) < 1. || self.flying())
    }

    /// Whether the logo is on its way to the overview.
    pub(super) fn flying(&self) -> bool {
        matches!(self.stage, Stage::Open(at) if at.elapsed().as_secs_f32() < FLIGHT)
            && self.loader.left.is_some()
    }

    /// These screens change after a delay, even if nothing else does.
    pub(super) fn ticking(&self) -> bool {
        match self.stage {
            Stage::Onboarding => true,
            Stage::Loading | Stage::Welcome(_) => {
                matches!(self.engine.model().status, Status::Playing | Status::Replay)
            }
            Stage::Open(_) => false,
        }
    }

    /// Leaves the loading screen. `from`: where the logo is, if it is shown.
    fn open_app(&mut self, from: Option<Place>) {
        self.loader.left = from.filter(|_| self.animated);
        self.stage = Stage::Open(Instant::now());
        self.bring_blocks(self.loader.left.map_or(0., |_| BLOCKS_IN));
    }

    /// Returning, or here for the first time.
    pub(super) fn welcome_text(&self) -> &'static str {
        match &self.onboarding {
            Some(onboarding) if !onboarding.update => self.text().status.first_welcome,
            _ => self.text().status.welcome,
        }
    }

    /// Where the logo is on this screen, `t` seconds into the welcome.
    fn logo_place(&self, welcome: Option<f32>) -> Place {
        let moved = welcome.map_or(0., |t| glide((t - SPREAD.0) / SPREAD.1));
        WAITING.towards(WELCOMING, moved)
    }

    /// Behind the application as it opens: the logo goes to its place.
    pub(super) fn flight(&self, model: &Model, window: &Window) -> Option<AnyElement> {
        let Stage::Open(at) = self.stage else {
            return None;
        };
        let from = self.loader.left.filter(|_| self.flying())?;
        let t = at.elapsed().as_secs_f32();
        let area = inner_size(window) - size(px(0.), TITLE_BAR_HEIGHT);
        let place = from.towards(in_overview(area), glide(t / FLIGHT));
        // Pages without it: it goes out on the way.
        let kept = self.page == Page::Overview && !nothing_to_show(model);
        let light = light_at(t) * if kept { 1. } else { 1. - t / FLIGHT };
        let turned = smooth(t, TURNING);
        let shade = 1. - smooth(t, (0.1, 0.5));
        let name = 1. - smooth(t, (0., 0.2));
        Some(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .bg(theme::sidebar().opacity(shade))
                .child(outline(place, light))
                .when(turned < 1., |this| this.child(colored(place, 1. - turned)))
                .when(name > 0. && from == WELCOMING, |this| {
                    this.child(self.name(model, 1.).opacity(name))
                })
                .into_any_element(),
        )
    }

    /// Moves on to the next step when it is time.
    pub(super) fn advance(&mut self, model: &Model, cx: &mut Context<Self>) {
        let now = Instant::now();
        let logging_in = model.status == Status::Playing && !model.account.connected();
        match self.stage {
            // Saved data was on display: it is about to be replaced, piece by piece. Only
            // once, since the player may choose to go back to it.
            Stage::Open(_) if logging_in && !self.loader.waited => {
                self.loader = Loader::new();
                self.loader.before = Some(model.uid);
                self.loader.playing = Some(now);
                self.stage = Stage::Loading;
            }
            Stage::Loading => {
                if model.status == Status::Playing {
                    if self.loader.playing.is_none() {
                        self.loader.choosing = false;
                    }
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
                // The logo has only just come out of the last door.
                let arriving = self.onboarding.as_ref().is_some_and(Onboarding::fading);
                if ready && !arriving {
                    let before = self.loader.before.take();
                    if before.is_some_and(|uid| uid != model.uid) {
                        self.forget_choices();
                    }
                    self.preload(model, cx);
                    if self.animated {
                        self.stage = Stage::Welcome(now);
                    } else {
                        self.open_app(None);
                    }
                }
            }
            Stage::Welcome(at) if at.elapsed().as_secs_f32() > WELCOME => {
                self.open_app(Some(WELCOMING));
            }
            _ => {}
        }
        self.loader.waited = logging_in;
    }

    /// Decodes the large pictures of the first page during the welcome, so that
    /// they do not appear in the middle of its entrance.
    fn preload(&self, model: &Model, cx: &mut Context<Self>) {
        for id in shown_team(model) {
            pictures::prepare("splash", id, cx);
        }
        if let Some(profile) = &model.account.profile {
            pictures::prepare("namecards", profile.card, cx);
            pictures::prepare("pictures", profile.picture, cx);
        }
    }

    /// Linux: the desktop asks for the password, then Aaru starts again with its right.
    fn allow_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let running = self.allowing == Allowing::Running;
        let label = if running {
            text.status.allowing
        } else {
            text.status.allow
        };
        div().my_2().child(
            Button::new("allow")
                .main()
                .label(label)
                .disabled(running)
                .on_click(cx.listener(|this, _, _, cx| this.allow(cx))),
        )
    }

    #[cfg(target_os = "linux")]
    fn allow(&mut self, cx: &mut Context<Self>) {
        self.allowing = Allowing::Running;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let ask = async { crate::desktop::allow_this_one(crate::restart::program()?) };
            let allowed = cx.background_executor().spawn(ask).await;
            let _ = this.update(cx, |this, cx| {
                match allowed {
                    // There is no session to lose: nothing was captured.
                    Ok(true) => crate::restart::now(cx),
                    Ok(false) => this.allowing = Allowing::No,
                    Err(e) => {
                        eprintln!("cannot ask for the right to capture: {e:#}");
                        this.allowing = Allowing::Failed;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(not(target_os = "linux"))]
    fn allow(&mut self, _: &mut Context<Self>) {}

    #[expect(clippy::too_many_lines, reason = "older than the limit")]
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
        let animated = self.animated;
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
        let threshold = self.threshold(window, cx);
        let moving = idle || welcome.is_some() || self.loader.lit != target || threshold.is_some();
        if animated && moving && !choosing {
            window.request_animation_frame();
        }
        let time = self.loader.started.elapsed().as_secs_f32();
        let spread = welcome.map_or(0., |t| smooth(t, SPREAD));
        // After the first questions, the logo comes from far away.
        let arrived = match threshold {
            Some(_) => smooth(time, (0., ARRIVAL)),
            None => 1.,
        };
        let shown = (1. - spread) * arrived;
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
            .opacity(shown)
            .children(glyphs);

        let text = self.text();
        let (title, detail) = match model.status {
            Status::Playing | Status::Replay => (text.status.loading_profile, ""),
            _ => {
                let (_, title, detail) = self.explain(&model.status);
                (title, detail)
            }
        };
        let failed = matches!(
            model.status,
            Status::Failed(_) | Status::LoginMissed | Status::KeyLost | Status::Incomplete
        );
        let error = match &model.status {
            Status::Failed(error) => Some(error.clone()),
            _ => None,
        };
        // Linux: the command that gives the right to read the network.
        let command = error.as_ref().and_then(|error| {
            let (_, command) = error.split_once("In a terminal: ")?;
            Some(command.to_owned())
        });
        let allowing = command.is_some() && self.allowing != Allowing::Failed;
        let (title, detail) = if allowing {
            (text.status.allow_title, text.status.allow_detail)
        } else {
            (title, detail)
        };
        let error = match &command {
            Some(_) if allowing => None,
            Some(command) => Some(format!("{}\n{command}", text.status.missing_right)),
            None => error,
        };
        let command = command.filter(|_| !allowing);
        let caption = v_flex()
            .absolute()
            .top(relative(0.5))
            .mt(px(74.))
            .items_center()
            .gap_1()
            .opacity(shown)
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(failed && !allowing, |this| this.text_color(theme::red()))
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
            }))
            .when(allowing, |this| this.child(self.allow_button(cx)))
            .children(command.map(|command| {
                let copy = move |_: &mut App| command.clone();
                self.copy_button("copy-command", text.status.copy_command, copy, cx)
                    .framed()
            }));
        let browse = welcome.is_none() && model.status != Status::Replay && !model.saved.is_empty();
        if browse && self.loader.choosing {
            return self.choice(model, title, cx);
        }
        let logo = self.logo_place(welcome);
        let logo = Place {
            size: logo.size * (0.25 + 0.75 * arrived),
            ..logo
        };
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
                    let welcome = match this.stage {
                        Stage::Welcome(at) => Some(at.elapsed().as_secs_f32()),
                        _ => None,
                    };
                    this.open_app(Some(this.logo_place(welcome)));
                    cx.notify();
                }))
            })
            .children(threshold)
            .child(colored(logo, arrived))
            .child(row)
            .child(caption)
            .children(welcome.map(|t| self.name(model, t)))
            .when(shown > 0., |this| {
                this.child(self.about_build(window, cx).opacity(shown))
            })
            .when(browse, |this| {
                this.child(
                    div().absolute().bottom(px(LAST_LINE)).child(
                        Button::new("browse")
                            .framed()
                            .label(text.status.browse_saved)
                            .on_click(cx.listener(|this, _, _, cx| this.browse(cx))),
                    ),
                )
            })
            .into_any_element()
    }

    /// Version and commit where the menu shows them, and the diagnostic information in the
    /// other corner: neither the menu nor the settings can be reached from here.
    fn about_build(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        h_flex()
            .absolute()
            .left_4()
            .right_4()
            .bottom(px(LAST_LINE))
            .justify_between()
            .text_size(px(12.))
            .text_color(theme::muted())
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_color(theme::secondary()).child("Aaru"))
                    .child(build())
                    .when(!OFFICIAL, |this| {
                        this.child("·").child(text.status.unofficial)
                    }),
            )
            .child(
                self.copy_diagnostics(text.status.copy_diagnostics, window, cx)
                    .quiet(),
            )
    }

    fn browse(&mut self, cx: &mut Context<Self>) {
        let several = self.engine.model().saved.len() > 1;
        if several {
            self.loader.choosing = true;
        } else {
            self.open_app(Some(WAITING));
        }
        cx.notify();
    }

    fn open_account(&mut self, uid: Option<u64>, cx: &mut Context<Self>) {
        self.show_account(uid);
        self.page = Page::Overview;
        self.loader.choosing = false;
        self.open_app(None);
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
                    .child(text.status.which_account),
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
                            .framed()
                            .label(text.back)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.loader.choosing = false;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn account_card(&self, saved: &Saved) -> Press {
        let text = self.text();
        let shade = theme::sidebar();
        let profile = saved.profile.as_ref();
        let uid = saved.uid.map(|uid| format!("UID {uid}"));
        let level = profile.map(|p| format!("{} {}", text.adventure_rank, p.rank));
        let realm = saved.uid.and_then(Realm::of).map(|r| text.realm(r));
        // No profile when only wishes were imported from a file.
        let name = profile.map(|p| p.nickname.clone()).or_else(|| uid.clone());
        let level = level.into_iter().chain(realm.map(str::to_owned));
        let level = level.collect::<Vec<_>>().join(" · ");
        let mut details = vec![level];
        details.retain(|line| !line.is_empty());
        if profile.is_some() {
            details.extend(uid);
        }
        if saved.uid.is_none() {
            details.push(text.status.older_data.into());
        }
        press(
            ("account", saved.uid.unwrap_or_default()),
            name.clone()
                .unwrap_or_else(|| text.status.older_data.into()),
        )
        .relative()
        .w(px(CHOICE.0))
        .h(px(CHOICE.1))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(px(12.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::raised())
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

    /// The welcome, under the logo.
    fn name(&self, model: &Model, t: f32) -> Div {
        let profile = model.account.profile.as_ref();
        let late = (NAME_IN.0 + 0.07, NAME_IN.1);
        v_flex()
            .absolute()
            .top(relative(0.5))
            .left_0()
            .right_0()
            .mt(px(26.))
            .items_center()
            .child(slide(
                smooth(t, NAME_IN),
                div()
                    .text_color(theme::muted())
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .child(self.welcome_text()),
            ))
            .children(profile.map(|p| {
                slide(
                    smooth(t, late),
                    div()
                        .text_size(px(36.))
                        .line_height(px(46.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(p.nickname.clone()),
                )
            }))
    }
}

/// Where the overview shows it, from the middle of the window under its title bar.
fn in_overview(area: Size<Pixels>) -> Place {
    let half = LOGO_SIZE / 2.;
    Place {
        x: area.width / px(2.) + LOGO_SIZE * LOGO_OUT.0 - half,
        y: area.height / px(2.) + LOGO_SIZE * LOGO_OUT.1 - half,
        size: LOGO_SIZE,
    }
}

/// Light of the outline, `t` seconds after leaving.
fn light_at(t: f32) -> f32 {
    let steps = OUTLINE.windows(2);
    let mut lights = steps.map(|step| (step[0], step[1]));
    let now = lights.find(|(_, (until, _))| t < *until);
    now.map_or(LOGO_LIGHT, |((since, from), (until, to))| {
        from + (to - from) * (t - since) / (until - since)
    })
}

/// The logo in colour, with a blue halo around its pyramid.
pub(super) fn colored(place: Place, light: f32) -> Div {
    halo(place, light).child(img(LOGO).size_full().opacity(light))
}

/// What the crystal lights up around it.
pub(super) fn halo(place: Place, light: f32) -> Div {
    let halo = theme::element(Affinity::Hydro).opacity(0.22 * light);
    place
        .apply(div())
        .flex()
        .items_center()
        .justify_center()
        .child(div().absolute().size(px(8.)).rounded_full().shadow(vec![
                    BoxShadow::new(px(0.), px(0.), halo)
                        .blur_radius(px(70.))
                        .spread_radius(px(45.)),
                ]))
}

/// An element: grey when off, coloured with a halo when lit.
fn glyph(element: Affinity, light: f32) -> impl IntoElement {
    let color = theme::element(element);
    let name = element.key().unwrap_or_default();
    let layer = || {
        let glyph = picture("glyphs", name).without_shape();
        glyph.absolute().size(px(GLYPH))
    };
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

#[cfg(test)]
mod tests {
    use super::{FLIGHT, LOGO_LIGHT, MENU, in_overview, light_at, px, size};

    #[test]
    fn the_logo_ends_as_the_overview_shows_it() {
        // As designed: 720 pixels, 216 of them outside on the right and 72 at
        // the bottom, in a window of 1280 by 800.
        let place = in_overview(size(px(1280.), px(766.)));
        assert_eq!((place.x, place.y), (640. - 144., 383. - 288.));
        assert_eq!(light_at(FLIGHT), LOGO_LIGHT);
        // Already faint when the menu arrives.
        assert!(light_at(MENU.0) < 0.25 && light_at(0.2) > 0.4);
        assert_eq!(light_at(0.), 0.);
    }
}
