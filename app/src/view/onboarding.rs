//! First launch, when nothing was ever saved: an entrance, then a few questions. After an
//! update, only the questions that it brought.
//! Each step goes through a door in the shape of the logo.

use crate::accounts;
use crate::assets::{GAME, LOGO_ICON, TRAY, TRAY_FIGHT};
use crate::overlay::layout::{Element as Part, Layout, Scene};
use crate::overlay::nearby::Shape;
use crate::overlay::{self, DEMO, FULL_SIZE, Preview};
use crate::{startup, tray};

use super::loading::colored;
use super::logo::{Place, doors};
use super::motion::{glide, smooth};
use super::placement::game_screen;
use super::settings::activity;
use super::*;

/// Moments of a step, in seconds.
const LEAVING: f32 = 0.2;
const ZOOM: f32 = 0.95;
const CONTENT_IN: f32 = 0.3;
const BLOCK: f32 = 0.5;
/// Between two blocks.
const STAGGER: f32 = 0.045;
/// Everything has arrived.
const SETTLED: f32 = 1.1;
/// How much larger each door is than the next one.
const DOOR: f32 = 2.3;
/// Doors drawn at once, the smallest ones not reached yet included.
const DOORS: usize = 6;
/// Light of the doors, from the one with the size of the logo to those whose
/// edges are outside the window.
const LIGHTS: [f32; 6] = [0., 1., 0.75, 0.45, 0.3, 0.];
const LOGO_SIZE: f32 = 230.;
/// The doors open around this point, from the middle of the window. In the logo,
/// it is a little under the centre.
const HEART: f32 = -17.;
const UNDER_CENTER: f32 = 12. / 256.;

const MARGIN: f32 = 96.;
const QUESTION: f32 = 416.;
const GAP: f32 = 80.;
/// Width of what shows on the right.
const EXAMPLE: (f32, f32) = (400., 592.);
/// Where the picture of the game is on a screen of `FULL_SIZE`: left, top, width and height.
/// It only has what the examples show.
const GAME_PLACE: [f32; 4] = [0., 140., 1360., 940.];
/// How much of the screen the DPS and the buffs show: their numbers have to be readable.
const FIGHT_AROUND: f32 = 420.;
/// Rounding of these examples.
const CORNER: f32 = 8.;
/// The two ways to show the chests, and how much of the screen each one shows.
const CARDS_GAP: f32 = 16.;
const RADAR_AROUND: f32 = 350.;
const CIRCLE_AROUND: f32 = 800.;
/// The corner of a desktop: its bar, the clock, and what the mouse shows over Aaru's icon.
const BAR: f32 = 64.;
const CLOCK: f32 = 44.;
const TIP: f32 = 260.;
/// The clock, two other icons and half of Aaru's are on the right of the bubble's middle.
const TIP_RIGHT: f32 = 22. + CLOCK + 3. * 16. + 2. * 22. + 25. - TIP / 2.;

/// Areas of Natlan and characters of the made-up activity, in turn.
const PLAYED: [(u64, u64); 3] = [(44, 10000106), (45, 10000103), (43, 10000107)];
const PLAYED_FOR: i64 = 3;

/// The colours of the logo's sandstone, rather than those of the pages.
pub(super) fn sand() -> Hsla {
    rgb(0xf2e2ba).into()
}
pub(super) fn pale_sand() -> Hsla {
    rgb(0xb9b3a4).into()
}
pub(super) fn dim_sand() -> Hsla {
    rgb(0x928d81).into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Entrance,
    Discord,
    Overlay,
    Chests,
    Startup,
    /// The waiting screen has taken over.
    Done,
}

impl Step {
    /// Those that this system can do, in order.
    fn questions() -> impl Iterator<Item = Self> {
        let questions = [
            (Self::Discord, true),
            (Self::Overlay, overlay::AVAILABLE),
            (Self::Chests, overlay::AVAILABLE),
            (Self::Startup, startup::available()),
        ];
        let asked = questions.into_iter().filter(|(_, available)| *available);
        asked.map(|(step, _)| step)
    }

    /// In the settings, once asked: it must not change. Empty for what is not a question.
    fn key(self) -> &'static str {
        match self {
            Self::Discord => "discord",
            Self::Overlay => "overlay",
            Self::Chests => "chests",
            Self::Startup => "startup",
            Self::Entrance | Self::Done => "",
        }
    }

    /// Whether the player already turned it on in the settings.
    fn is_on(self, settings: &Settings) -> bool {
        match self {
            Self::Discord => settings.discord,
            Self::Overlay => settings.overlay || settings.shows_buffs(),
            Self::Chests => settings.overlay_chests.on,
            // Without an answer from the system, nothing to offer. In a thread: Windows wants
            // its own way to be asked, other than the window's.
            Self::Startup => {
                let on = std::thread::spawn(startup::is_on).join();
                on.is_ok_and(|on| on.unwrap_or(true))
            }
            Self::Entrance | Self::Done => true,
        }
    }
}

pub(super) struct Onboarding {
    /// Those to ask, in order.
    questions: Vec<Step>,
    /// Whether they are here because of an update: no entrance, the player knows Aaru.
    pub(super) update: bool,
    started: Instant,
    step: Step,
    /// When it began.
    since: Instant,
    before: Option<Step>,
    /// How many doors were behind when it began.
    from: f32,
    /// Whether Aaru has to open with the computer. The system keeps it, not the settings.
    startup: Option<bool>,
    /// Whether the DPS and the buffs are ticked.
    over_fights: [bool; 2],
    /// Without animations, everything is in place at once.
    still: bool,
}

impl Onboarding {
    /// Only for someone who has never used Aaru.
    pub(super) fn new(model: &Model) -> Option<Self> {
        let first = model.status != Status::Replay && accounts::first_launch();
        first.then(|| Self::start(false))
    }

    fn start(still: bool) -> Self {
        Self::asking(Step::questions().collect(), still)
    }

    /// Only the questions of `new`, which has at least one.
    fn after_update(new: Vec<Step>, still: bool) -> Self {
        let step = new.first().copied().unwrap_or(Step::Done);
        Self {
            update: true,
            step,
            // Through one door.
            from: f32::from(step as u8) - 1.,
            ..Self::asking(new, still)
        }
    }

    fn asking(questions: Vec<Step>, still: bool) -> Self {
        // The questions come with images: they have the time to arrive.
        for (avatar, ..) in DEMO {
            has_image(&format!("avatars/{avatar}"));
        }
        let now = Instant::now();
        Self {
            questions,
            update: false,
            started: now,
            step: Step::Entrance,
            since: now,
            before: None,
            from: 0.,
            startup: None,
            over_fights: [true; 2],
            still,
        }
    }

    fn next(&self) -> Step {
        let mut after = self.questions.iter().copied();
        after
            .find(|step| *step as u8 > self.step as u8)
            .unwrap_or(Step::Done)
    }

    /// `None` when there is nothing before.
    fn back(&self) -> Option<Step> {
        let before = self.questions.iter().copied();
        let before = before.take_while(|step| (*step as u8) < self.step as u8);
        let entrance = (!self.update).then_some(Step::Entrance);
        before.last().or(entrance)
    }

    /// Such as "1 / 3". Nothing for a question on its own.
    fn place(&self, step: Step) -> Option<String> {
        let all = self.questions.len();
        let at = self.questions.iter().position(|s| *s == step)?;
        (all > 1).then(|| format!("{} / {all}", at + 1))
    }

    fn time(&self) -> f32 {
        let time = self.since.elapsed().as_secs_f32();
        if self.still { SETTLED + time } else { time }
    }

    fn go(&mut self, step: Step) {
        self.from = self.behind();
        self.before = Some(self.step);
        self.step = step;
        self.since = Instant::now();
    }

    /// Doors gone through so far, the current one in part.
    fn behind(&self) -> f32 {
        let to = f32::from(self.step as u8);
        self.from + (to - self.from) * glide(self.time() / ZOOM)
    }

    fn doors(&self) -> impl IntoElement + use<> {
        let (behind, turned) = (self.behind(), smooth(self.time(), (0., 0.6)));
        let time = self.started.elapsed().as_secs_f32();
        let shown = (0..DOORS).filter_map(|i| {
            let now = light(i, self.step);
            let before = self.before.map_or(now, |step| light(i, step));
            let light = before + (now - before) * turned;
            // A slow pulse goes from the inside to the outside. Light only: this
            // slowly, a movement would go in steps.
            let pulse = match self.step {
                Step::Entrance if !self.still => 0.55 + 0.45 * beat(time / 4.2 - i as f32 * 0.11),
                _ => 1.,
            };
            let size = LOGO_SIZE * DOOR.powf(i as f32 - 2. + behind);
            (light > 0.).then(|| (around(size), light * pulse))
        });
        doors(shown.collect())
    }

    /// What stays of it over the waiting screen, for a moment.
    pub(super) fn fading(&self) -> bool {
        self.step == Step::Done && self.time() < ZOOM
    }
}

/// A logo or a door of this size around the point where they open.
fn around(size: f32) -> Place {
    Place {
        x: 0.,
        y: HEART - UNDER_CENTER * size,
        size,
    }
}

/// Light of this door during a step. On the questions, the first door would go
/// through the text.
fn light(door: usize, step: Step) -> f32 {
    let size = (door + step as usize).saturating_sub(2);
    let light = LIGHTS.get(size).copied().unwrap_or_default();
    match step {
        Step::Entrance => light,
        Step::Discord | Step::Overlay | Step::Chests | Step::Startup if size > 1 => light / 2.,
        _ => 0.,
    }
}

/// Up quickly, down slowly, then a rest. `turns`: 1 for a whole one.
fn beat(turns: f32) -> f32 {
    match turns.rem_euclid(1.) {
        t if t < 0.22 => t / 0.22,
        t if t < 0.7 => 1. - (t - 0.22) / 0.48,
        _ => 0.,
    }
}

impl Stats {
    pub(super) fn onboarding(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let onboarding = self.onboarding.as_ref()?;
        let (step, time) = (onboarding.step, onboarding.time());
        // The chests' example is still. Discord's only changes each second, see `ticking`.
        if !onboarding.still && (!matches!(step, Step::Discord | Step::Chests) || time < SETTLED) {
            window.request_animation_frame();
        }
        let logo = match (step, onboarding.before) {
            (Step::Entrance, None) => 1.,
            (Step::Entrance, _) => smooth(time, (0.2, 0.5)),
            (_, Some(Step::Entrance)) => 1. - smooth(time, (0., 0.35)),
            _ => 0.,
        };
        let size = LOGO_SIZE * DOOR.powf(onboarding.behind());
        let content = match onboarding.before {
            Some(before) if time < LEAVING => self.screen(before, SETTLED, window, cx),
            _ => self.screen(step, time, window, cx),
        };
        let leaving = onboarding.before.is_some() && time < LEAVING;
        let screen = div()
            .id("onboarding")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::sidebar())
            .child(onboarding.doors())
            .when(logo > 0., |this| this.child(colored(around(size), logo)))
            .child(
                div()
                    .absolute()
                    .size_full()
                    .when(leaving, |this| this.opacity(1. - time / LEAVING))
                    .child(content),
            )
            .when(step == Step::Entrance, |this| {
                this.cursor_pointer()
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(self.text().onboarding.enter)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(onboarding) = &this.onboarding {
                            this.step_to(onboarding.next(), window, cx);
                        }
                    }))
            });
        Some(screen.into_any_element())
    }

    /// Again, from the settings. Accounts and settings stay as they are until the
    /// last answer, which saves them all.
    pub(super) fn play_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Page::Overview, window, cx);
        self.onboarding = Some(Onboarding::start(!self.animated));
        self.stage = Stage::Onboarding;
        cx.notify();
    }

    /// After an update, asks what it brought and that the player does not already use.
    /// Returns whether there is something to ask.
    pub(super) fn ask_new_questions(&mut self, cx: &mut Context<Self>) -> bool {
        if self.engine.model().status == Status::Replay || self.onboarding.is_some() {
            return false;
        }
        let asked = &self.settings.asked;
        let new: Vec<Step> = Step::questions()
            .filter(|step| !asked.contains(step.key()))
            .collect();
        let (used, new): (Vec<_>, Vec<_>) =
            new.into_iter().partition(|step| step.is_on(&self.settings));
        if !used.is_empty() {
            // Turned off later, they must not come back as something new.
            let used = used.into_iter().map(|step| step.key().to_owned());
            self.settings.asked.extend(used);
            self.save();
        }
        if new.is_empty() {
            return false;
        }
        let still = cx.reduce_motion();
        self.onboarding = Some(Onboarding::after_update(new, still));
        self.stage = Stage::Onboarding;
        true
    }

    /// The last question and the doors, which give way to the waiting screen.
    pub(super) fn threshold(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let onboarding = self.onboarding.as_ref().filter(|o| o.fading())?;
        let time = onboarding.time();
        let question = onboarding.before.filter(|_| time < LEAVING).map(|before| {
            div()
                .absolute()
                .size_full()
                .opacity(1. - time / LEAVING)
                .child(self.screen(before, SETTLED, window, cx))
        });
        let layer = div().absolute().inset_0().child(onboarding.doors());
        Some(layer.children(question))
    }

    /// Clicks are for the step on display, not for the one that leaves.
    fn step_to(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(onboarding) = &mut self.onboarding else {
            return;
        };
        if onboarding.before.is_some() && onboarding.time() < CONTENT_IN {
            return;
        }
        onboarding.go(step);
        if step == Step::Done {
            self.end_onboarding(window, cx);
        }
        cx.notify();
    }

    fn answer(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(onboarding) = &mut self.onboarding else {
            return;
        };
        let next = onboarding.next();
        match onboarding.step {
            Step::Discord => self.settings.discord = yes,
            Step::Overlay => {
                let [damage, buffs] = onboarding.over_fights.map(|ticked| yes && ticked);
                self.settings.overlay = damage;
                self.settings.overlay_buffs = Some(buffs);
            }
            Step::Chests => {
                self.settings.overlay_chests.on = yes;
            }
            Step::Startup => onboarding.startup = Some(yes),
            Step::Entrance | Step::Done => return,
        }
        self.step_to(next, window, cx);
    }

    /// Nothing is saved or shown to others before this.
    fn end_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(onboarding) = &self.onboarding else {
            return;
        };
        let (startup, update) = (onboarding.startup, onboarding.update);
        let asked = onboarding.questions.iter();
        let asked = asked.map(|step| step.key().to_owned());
        self.settings.asked.extend(asked);
        self.stage = Stage::Loading;
        self.loader = Loader::new();
        self.set_discord(self.settings.discord);
        self.open_overlay(cx);
        if let Some(on) = startup
            && self.startup != Some(on)
        {
            self.set_startup(on, cx);
        }
        if update {
            // They were waiting for the end of the questions, and of the doors.
            self.look_for_news(Duration::from_secs_f32(ZOOM), window, cx);
        }
    }

    fn screen(&self, step: Step, time: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let example = (inner_size(window).width / px(1.) - MARGIN * 2. - QUESTION - GAP)
            .clamp(EXAMPLE.0, EXAMPLE.1);
        match step {
            Step::Entrance => self.entrance(time, window, cx).into_any_element(),
            Step::Discord => {
                let texts = [
                    text.onboarding.ask_discord,
                    text.onboarding.ask_discord_detail,
                ];
                let yes = text.onboarding.discord_yes;
                let example = self.discord_example(time, example);
                self.question(step, texts, yes, time, example, cx)
            }
            Step::Overlay => {
                let texts = [
                    text.onboarding.ask_overlay,
                    text.onboarding.ask_overlay_detail,
                ];
                let chosen = self
                    .onboarding
                    .as_ref()
                    .map_or([true; 2], |o| o.over_fights);
                let yes = text.onboarding.overlay_yes(chosen);
                let example = self.overlay_example(time, example, cx);
                self.question(step, texts, yes, time, example, cx)
            }
            Step::Chests => {
                let texts = [
                    text.onboarding.ask_chests,
                    text.onboarding.ask_chests_detail,
                ];
                let yes = text
                    .onboarding
                    .chests_yes(self.settings.overlay_chests.shape);
                let example = self.chests_example(example, cx);
                self.question(step, texts, yes, time, example, cx)
            }
            Step::Startup => {
                let detail = if tray::present() {
                    text.onboarding.ask_startup_detail
                } else {
                    text.tray.startup_without
                };
                let texts = [text.onboarding.ask_startup, detail];
                let yes = text.onboarding.startup_yes;
                let example = self.startup_example(time, example);
                self.question(step, texts, yes, time, example, cx)
            }
            // Never on display: the doors give way to the waiting screen.
            Step::Done => div().into_any_element(),
        }
    }

    fn entrance(&self, time: f32, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let block = |i: usize| smooth(time, (0.14 + i as f32 * STAGGER, BLOCK));
        let height = inner_size(window).height / px(1.) - TITLE_BAR_HEIGHT / px(1.);
        let still = !self.animated;
        let breath = if still {
            1.
        } else {
            0.75 + 0.25 * (time * std::f32::consts::TAU / 2.8).cos()
        };
        let languages = [(Lang::French, "Français"), (Lang::English, "English")];
        let languages = languages.map(|(lang, name)| {
            let chosen = self.settings.language == lang;
            press(name, name)
                .selected(chosen)
                .px(px(12.))
                .py(px(10.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if chosen { sand() } else { dim_sand() })
                .hover(|style| style.text_color(sand()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The rest of the screen is the door.
                    cx.stop_propagation();
                    this.set_language(lang, window, cx);
                }))
                .child(name)
        });
        div()
            .size_full()
            .child(
                v_flex()
                    .absolute()
                    .top(relative(0.5))
                    .mt(px((height * 0.27).min(212.) + HEART))
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(slide(
                        block(0),
                        div()
                            .text_size(px(22.))
                            .line_height(px(30.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text.onboarding.hello),
                    ))
                    .child(slide(
                        block(1),
                        div()
                            .text_size(px(14.))
                            .line_height(px(22.))
                            .text_color(sand().opacity(breath))
                            .child(text.onboarding.enter),
                    )),
            )
            .child(
                v_flex()
                    .absolute()
                    .bottom(px(20.))
                    .w_full()
                    .items_center()
                    .opacity(block(2))
                    .child(h_flex().children(languages))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(pale_sand())
                            .child(text.onboarding.hello_detail),
                    ),
            )
    }

    /// `yes`: the positive answer.
    fn question(
        &self,
        step: Step,
        [title, detail]: [&'static str; 2],
        yes: &'static str,
        time: f32,
        example: Div,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let block = |i: usize| smooth(time, (CONTENT_IN + i as f32 * STAGGER, BLOCK));
        let onboarding = self.onboarding.as_ref();
        let update = onboarding.is_some_and(|o| o.update);
        let place = onboarding.and_then(|o| o.place(step));
        let answers = [("yes", yes, true), ("no", text.onboarding.not_now, false)];
        let answers = answers.map(|(id, label, yes)| {
            answer(id, label).on_click(cx.listener(move |this, _, window, cx| {
                this.answer(yes, window, cx);
            }))
        });
        let question = v_flex()
            .w(px(QUESTION))
            .flex_shrink_0()
            .children(update.then(|| {
                let new = div()
                    .mb(px(10.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::accent())
                    .child(text.onboarding.new);
                slide(block(0), new)
            }))
            .child(slide(
                block(0),
                div()
                    .text_size(px(32.))
                    .line_height(px(39.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            ))
            .child(slide(
                block(1),
                div()
                    .mt(px(14.))
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .text_color(pale_sand())
                    .child(detail),
            ))
            .child(slide(
                block(2),
                v_flex().mt(px(30.)).gap(px(10.)).children(answers),
            ))
            .child(slide(
                block(3),
                div()
                    .mt(px(18.))
                    .text_size(px(12.))
                    .text_color(dim_sand())
                    .child(text.onboarding.change_later),
            ));
        let back = onboarding.and_then(Onboarding::back);
        let back = back.map(|before| {
            press("back", text.back)
                .ml(px(-12.))
                .px(px(12.))
                .py(px(8.))
                .text_color(pale_sand())
                .hover(|style| style.text_color(sand()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.step_to(before, window, cx);
                }))
                .child(text.back)
        });
        div()
            .size_full()
            .child(
                h_flex()
                    .size_full()
                    .justify_center()
                    .items_center()
                    .gap(px(GAP))
                    .child(question)
                    .child(slide(block(2), example)),
            )
            .child(
                h_flex()
                    .absolute()
                    .bottom(px(28.))
                    .left(px(MARGIN))
                    .right(px(MARGIN))
                    .justify_between()
                    .opacity(block(0))
                    // Something on the left, or the place would go there.
                    .child(div().children(back))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(dim_sand())
                            .children(place),
                    ),
            )
            .into_any_element()
    }

    /// What friends would see, on a made-up profile.
    fn discord_example(&self, time: f32, width: f32) -> Div {
        let text = self.text();
        let time = time as i64;
        let (area, avatar) = PLAYED[(time / PLAYED_FOR) as usize % PLAYED.len()];
        let zone = self.zones.zone(area);
        let region = zone
            .and_then(|zone| self.zones.image(&zone.region))
            .and_then(|link| link.rsplit('/').next()?.strip_suffix(".png"))
            .unwrap_or_default();
        let line = |value: &str| {
            div()
                .truncate()
                .line_height(px(18.))
                .child(value.to_owned())
        };
        let face = div()
            .relative()
            .size(px(48.))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .overflow_hidden()
                    .bg(theme::raised())
                    .child(picture("avatars", DEMO[0].0).size_full().rounded_full()),
            )
            .child(
                div()
                    .absolute()
                    .right(px(-2.))
                    .bottom(px(-2.))
                    .size(px(16.))
                    .rounded_full()
                    .border_3()
                    .border_color(theme::sidebar())
                    .bg(theme::green()),
            );
        let playing = h_flex()
            .gap_1()
            .text_size(px(12.))
            .text_color(theme::muted())
            .child(text.onboarding.discord_playing)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::secondary())
                    .child("Aaru"),
            );
        let profile = h_flex().gap_3().child(face).child(
            v_flex()
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text.onboarding.traveler),
                )
                .child(playing),
        );
        let card = activity(
            Some(picture("regions", region).size(px(68.))),
            Some(picture("avatars", avatar).size(px(24.))),
            [
                zone.map(|zone| line(&zone.region)),
                zone.map(|zone| line(&zone.name)),
            ],
            Some(754 + time),
        );
        h_flex().w(px(width)).justify_center().child(
            v_flex()
                .w(px(width.min(440.)))
                .gap(px(18.))
                .child(profile)
                .child(
                    card.p_4()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(theme::raised()),
                ),
        )
    }

    /// The real DPS and the real buffs, side by side over a rough copy of the game. Each one
    /// can be ticked.
    fn overlay_example(&self, time: f32, width: f32, cx: &mut Context<Self>) -> Div {
        let time = if self.animated { time } else { 0. };
        let side = (width - CARDS_GAP) / 2.;
        let scale = side / FIGHT_AROUND;
        let text = self.text();
        let chosen = self
            .onboarding
            .as_ref()
            .map_or([true; 2], |o| o.over_fights);
        let parts = [
            (Part::Damage, text.onboarding.damage),
            (Part::Buffs, text.onboarding.buffs),
        ];
        let cards = parts.into_iter().enumerate().map(|(i, (part, name))| {
            let preview = Preview::fighting(text, &self.names, time).only(part);
            let layout = Layout::default();
            let size = preview.size(part).unwrap_or_default();
            let place = layout.place(part).position(size, FULL_SIZE.into());
            // Nothing from outside the screen.
            let left = |axis: usize, screen: f32| {
                let left = place[axis] + (size[axis] - FIGHT_AROUND) / 2.;
                px(-left.clamp(0., screen - FIGHT_AROUND) * scale)
            };
            let screen = game_screen(Scene::Fight, FULL_SIZE.into(), scale)
                .absolute()
                .left(left(0, FULL_SIZE.0))
                .top(left(1, FULL_SIZE.1))
                .child(preview.draw(layout, FULL_SIZE.into(), scale));
            let picture = div()
                .relative()
                .size(px(side))
                .rounded(px(CORNER))
                .overflow_hidden()
                .child(screen)
                .child(rounding());
            card(name, chosen[i], picture).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(onboarding) = &mut this.onboarding {
                    onboarding.over_fights = ticking(onboarding.over_fights, i);
                }
                cx.notify();
            }))
        });
        let cards = h_flex()
            .w(px(width))
            .items_start()
            .gap(px(CARDS_GAP))
            .children(cards);
        made_up(cards, text.onboarding.overlay_example)
    }

    /// The real radar and the real circle, side by side over the game. Each one can be ticked.
    fn chests_example(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let side = (width - CARDS_GAP) / 2.;
        let cards = [Shape::Radar, Shape::Circle].map(|shape| {
            let preview = Preview::exploring(&self.settings, shape);
            let (middle, around) = match preview.size(Part::Radar) {
                Some(size) => {
                    let [left, top] = Layout::default().radar.position(size, FULL_SIZE.into());
                    ([left + size[0] / 2., top + size[1] / 2.], RADAR_AROUND)
                }
                None => ([FULL_SIZE.0 / 2., FULL_SIZE.1 / 2.], CIRCLE_AROUND),
            };
            let name = self.text().overlay.shape(shape);
            let chosen = self.settings.overlay_chests.shape;
            let ticked = chosen == shape || chosen == Shape::Both;
            let picture = in_game([side; 2], middle, side / around, &preview);
            card(name, ticked, picture).on_click(cx.listener(move |this, _, _, cx| {
                let chosen = &mut this.settings.overlay_chests.shape;
                *chosen = chosen.ticking(shape);
                cx.notify();
            }))
        });
        let cards = h_flex()
            .w(px(width))
            .items_start()
            .gap(px(CARDS_GAP))
            .children(cards);
        made_up(cards, self.text().onboarding.chests_example)
    }

    /// The corner of a desktop, with Aaru waiting there. Its crystal turns red from time to
    /// time, as in a fight.
    fn startup_example(&self, time: f32, width: f32) -> Div {
        let text = self.text();
        let red = if self.animated { fight(time) } else { 0. };
        let tip = if red > 0.5 {
            text.tray.fighting
        } else {
            text.status.waiting
        };
        let logo = |path: &'static str| img(path).absolute().size_full();
        let icon = div()
            .relative()
            .size(px(34.))
            .child(logo(TRAY))
            .when(red > 0., |this| this.child(logo(TRAY_FIGHT).opacity(red)));
        // Other programs, that nobody has to recognise.
        let other = || div().size(px(22.)).rounded(px(6.)).bg(rgba(0xffffff1f));
        let bar = h_flex()
            .absolute()
            .bottom_0()
            .w_full()
            .h(px(BAR))
            .px(px(22.))
            .gap(px(16.))
            .justify_end()
            .bg(rgba(0x0b0e15d9))
            .child(
                h_flex()
                    .justify_center()
                    .size(px(50.))
                    .rounded(px(8.))
                    .bg(rgba(0xffffff14))
                    .child(icon),
            )
            .child(other())
            .child(other())
            .child(
                div()
                    .w(px(CLOCK))
                    .text_right()
                    .text_size(px(15.))
                    .text_color(theme::secondary())
                    .child("20:04"),
            );
        // Its middle is the icon's.
        let bubble = h_flex()
            .absolute()
            .bottom(px(BAR + 12.))
            .right(px(TIP_RIGHT))
            .w(px(TIP))
            .justify_center()
            .child(
                h_flex()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::raised())
                    .text_size(px(13.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Aaru"))
                    .child(div().text_color(theme::muted()).child(tip)),
            );
        div()
            .relative()
            .w(px(width))
            .h(px(width * 0.56))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0x2b3a55), 0.),
                linear_color_stop(rgb(0x1a2130), 1.),
            ))
            .child(bar)
            .child(bubble)
    }
}

/// A picture to tick, with its name.
fn card(name: &'static str, ticked: bool, picture: Div) -> Press {
    let tick = h_flex()
        .justify_center()
        .size(px(18.))
        .rounded(px(5.))
        .border_1()
        .border_color(if ticked { sand() } else { dim_sand() })
        .when(ticked, |this| {
            let mark = Icon::new(IconName::Check).size(px(13.));
            this.bg(sand()).text_color(rgb(0x1d1a12)).child(mark)
        });
    press(name, name)
        .role(Role::CheckBox)
        .aria_toggled(ticked.into())
        .flex_col()
        .gap(px(10.))
        .text_color(pale_sand())
        .hover(|style| style.text_color(sand()))
        .child(picture.when(!ticked, |this| this.opacity(0.45)))
        .child(h_flex().gap(px(8.)).child(tick).child(name))
}

/// Once one of the two is ticked, or no longer is. There is always one.
fn ticking(mut chosen: [bool; 2], one: usize) -> [bool; 2] {
    chosen[one] = !chosen[one];
    if chosen == [false; 2] {
        chosen[one] = true;
    }
    chosen
}

/// `note`: says that what is on the picture is not real.
fn made_up(picture: Div, note: &'static str) -> Div {
    let note = div().text_size(px(12.)).text_color(dim_sand()).child(note);
    v_flex()
        .items_center()
        .gap(px(12.))
        .child(picture)
        .child(note)
}

/// A piece of the game with the overlay on it. `middle`: what is there on a screen of
/// `FULL_SIZE`, drawn at `scale`.
fn in_game(size: [f32; 2], middle: [f32; 2], scale: f32, overlay: &Preview) -> Div {
    let [left, top] = [0, 1].map(|axis| size[axis] / 2. - middle[axis] * scale);
    let [x, y, width, height] = GAME_PLACE;
    let game = img(GAME)
        .absolute()
        .left(px(left + x * scale))
        .top(px(top + y * scale))
        .w(px(width * scale))
        .h(px(height * scale));
    let overlay = div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(FULL_SIZE.0 * scale))
        .h(px(FULL_SIZE.1 * scale))
        .child(overlay.draw(Layout::default(), FULL_SIZE.into(), scale));
    div()
        .relative()
        .w(px(size[0]))
        .h(px(size[1]))
        .rounded(px(CORNER))
        .overflow_hidden()
        .bg(rgb(0x1a2130))
        .child(game)
        .child(overlay)
        .child(rounding())
}

/// What a picture holds is only cut straight: this frame, outside but for its corners, rounds
/// it.
fn rounding() -> Div {
    div()
        .absolute()
        .inset(px(-CORNER))
        .rounded(px(CORNER * 2.))
        .border(px(CORNER))
        .border_color(theme::sidebar())
}

/// How red the crystal of the example is: a fight of 3 s, every 7 s.
fn fight(time: f32) -> f32 {
    let time = time.rem_euclid(7.);
    smooth(time, (3., 0.3)) - smooth(time, (6., 0.3))
}

/// Looks like an answer in the game's dialogues.
fn answer(id: &'static str, label: &'static str) -> Press {
    let dark = rgb(0x1d1a12);
    press(id, label)
        .h(px(48.))
        .px(px(20.))
        .gap(px(13.))
        .rounded(px(24.))
        .border_1()
        .border_color(rgb(0x3a372c))
        .bg(rgb(0x17160f))
        .text_size(px(14.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(sand())
        .hover(move |style| style.bg(sand()).text_color(dark))
        .child(Icon::empty().path(LOGO_ICON).size(px(15.)))
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::{DOORS, Onboarding, Step, beat, light};
    use crate::settings::Settings;

    #[test]
    fn a_door_follows_another() {
        // One step further, each door has taken the place of the next one.
        for (step, after) in [
            (Step::Discord, Step::Overlay),
            (Step::Overlay, Step::Chests),
            (Step::Chests, Step::Startup),
        ] {
            for door in 0..DOORS - 1 {
                assert_eq!(light(door + 1, step), light(door, after), "{door}");
            }
        }
        assert!((0..DOORS).all(|door| light(door, Step::Done) == 0.));
        // Nothing smaller than the logo, which stands alone.
        assert_eq!(light(2, Step::Entrance), 0.);
        assert!(light(3, Step::Entrance) > light(4, Step::Entrance));
    }

    #[test]
    fn the_questions_follow_each_other_both_ways() {
        let questions: Vec<Step> = Step::questions().collect();
        let mut asking = Onboarding::start(true);
        for (i, question) in questions.iter().enumerate() {
            let before = asking.step;
            assert!(asking.next() == *question);
            asking.go(*question);
            assert!(asking.back() == Some(before));
            let place = format!("{} / {}", i + 1, questions.len());
            assert_eq!(asking.place(*question), Some(place));
        }
        assert!(asking.next() == Step::Done);
    }

    #[test]
    fn an_update_only_asks_what_it_brought() {
        let new = vec![Step::Chests, Step::Startup];
        let mut asking = Onboarding::after_update(new, true);
        assert!(asking.step == Step::Chests && asking.back().is_none());
        assert_eq!(asking.place(Step::Chests).unwrap(), "1 / 2");
        asking.go(asking.next());
        assert!(asking.step == Step::Startup && asking.back() == Some(Step::Chests));
        assert!(asking.next() == Step::Done);
        // A question on its own has no place to tell.
        let alone = Onboarding::after_update(vec![Step::Startup], true);
        assert!(alone.place(Step::Startup).is_none() && alone.next() == Step::Done);
    }

    #[test]
    fn those_of_0_1_3_count_as_asked() {
        let asked = Settings::default().asked;
        let old = [Step::Discord, Step::Overlay];
        assert_eq!(asked, old.map(|step| step.key().to_owned()).into());
        assert!(!asked.contains(Step::Chests.key()) && !asked.contains(Step::Startup.key()));
    }

    #[test]
    fn the_pulse_has_no_jump() {
        let steps = (0..1000).map(|i| beat(i as f32 / 1000.));
        let steps: Vec<f32> = steps.collect();
        assert!(steps.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        assert!(steps[0].abs() < 0.01 && steps[999] == 0.);
    }
}
