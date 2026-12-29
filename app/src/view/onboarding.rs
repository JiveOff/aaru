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
/// How much of the screen the DPS and the buffs show, their numbers have to be readable, then
/// the last actions.
const FIGHT_AROUND: f32 = 420.;
const LOG_AROUND: f32 = 768.;
/// Height of these pictures, for their width.
const FIGHT_SHAPE: f32 = 0.62;
const LOG_SHAPE: f32 = 0.142;
/// The same for the pity, over the wish screen.
const WISHES_AROUND: f32 = 480.;
const WISHES_SHAPE: f32 = 0.56;
/// Rounding of these examples.
const CORNER: f32 = 8.;
/// Between two pictures to tick.
const CARDS_GAP: f32 = 16.;
/// How much of the screen each way to show the chests shows.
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
    /// One for each scene of the overlay, in the order of its settings.
    Exploration,
    Combat,
    Wishes,
    Startup,
    /// The waiting screen has taken over.
    Done,
}

impl Step {
    /// Those that this system can do, in order.
    fn questions() -> impl Iterator<Item = Self> {
        let questions = [
            (Self::Discord, true),
            (Self::Exploration, overlay::AVAILABLE),
            (Self::Combat, overlay::AVAILABLE),
            (Self::Wishes, overlay::AVAILABLE),
            (Self::Startup, startup::available()),
        ];
        let asked = questions.into_iter().filter(|(_, available)| *available);
        asked.map(|(step, _)| step)
    }

    /// What it offers, in the settings once offered: they must not change. Something new to
    /// offer brings its question back after an update.
    fn offers(self) -> &'static [&'static str] {
        match self {
            Self::Discord => &["discord"],
            Self::Exploration => &["chests"],
            // With the last actions, which came with the DPS in 0.1.3.
            Self::Combat => &["overlay", BUFFS],
            Self::Wishes => &["pity"],
            Self::Startup => &["startup"],
            Self::Entrance | Self::Done => &[],
        }
    }

    /// Above the question: when what it offers is over the game.
    fn scene(self, text: &Text) -> Option<&'static str> {
        match self {
            Self::Exploration => Some(text.onboarding.exploring),
            Self::Combat => Some(text.onboarding.fighting),
            Self::Wishes => Some(text.onboarding.wishing),
            _ => None,
        }
    }
}

const BUFFS: &str = "buffs";

/// Whether the player already chose it in the settings.
fn chosen(offer: &str, settings: &Settings) -> bool {
    match offer {
        "discord" => settings.discord,
        "overlay" => settings.overlay,
        "chests" => settings.overlay_chests.on,
        // Until then, these follow the DPS.
        BUFFS => settings.overlay_buffs.is_some(),
        "pity" => settings.overlay_pity.is_some(),
        // Without an answer from the system, nothing to offer. In a thread: Windows wants
        // its own way to be asked, other than the window's.
        "startup" => {
            let on = std::thread::spawn(startup::is_on).join();
            on.is_ok_and(|on| on.unwrap_or(true))
        }
        _ => true,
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
    /// What an update did not bring in its questions: the player already decided.
    known: Vec<&'static str>,
    /// Whether the last actions, the DPS and the buffs are ticked.
    over_fights: [bool; 3],
    /// Whether the pity and Radiance are.
    over_wishes: [bool; 2],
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

    /// Only the questions with something of `new`, which has at least one.
    fn after_update(new: &[&'static str], settings: &Settings, still: bool) -> Self {
        let questions: Vec<Step> = Step::questions()
            .filter(|step| step.offers().iter().any(|offer| new.contains(offer)))
            .collect();
        let offers = questions.iter().flat_map(|step| step.offers());
        let known: Vec<_> = offers.copied().filter(|o| !new.contains(o)).collect();
        let step = questions.first().copied().unwrap_or(Step::Done);
        let mut over_fights = [true; 3];
        if known.contains(&"overlay") {
            over_fights = [
                settings.shows_actions(settings.overlay),
                settings.overlay,
                true,
            ];
        }
        Self {
            update: true,
            step,
            known,
            over_fights,
            // Through one door.
            from: f32::from(step as u8) - 1.,
            ..Self::asking(questions, still)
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
            known: vec![],
            over_fights: [true; 3],
            over_wishes: [true; 2],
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

    /// Whether the player already decided on a part of this question.
    fn adds(&self, step: Step) -> bool {
        step.offers().iter().any(|offer| self.known.contains(offer))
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
        Step::Done => 0.,
        _ if size > 1 => light / 2.,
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
        // These examples are still. Discord's only changes each second, see `ticking`.
        let calm = matches!(step, Step::Discord | Step::Exploration | Step::Wishes);
        if !onboarding.still && (!calm || time < SETTLED) {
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
        let offers = Step::questions().flat_map(|step| step.offers()).copied();
        let new = offers.filter(|offer| !asked.contains(*offer));
        let (used, new): (Vec<_>, Vec<_>) = new.partition(|offer| chosen(offer, &self.settings));
        if !used.is_empty() {
            // Turned off later, they must not come back as something new.
            let used = used.into_iter().map(str::to_owned);
            self.settings.asked.extend(used);
            self.save();
        }
        if new.is_empty() {
            return false;
        }
        let still = cx.reduce_motion();
        self.onboarding = Some(Onboarding::after_update(&new, &self.settings, still));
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
            Step::Exploration => self.settings.overlay_chests.on = yes,
            // The rest stays as it was.
            Step::Combat if !yes && onboarding.adds(Step::Combat) => {
                self.settings.overlay_buffs = Some(false);
            }
            Step::Combat => {
                let [log, damage, buffs] = onboarding.over_fights.map(|ticked| yes && ticked);
                self.settings.overlay = damage;
                self.settings.overlay_actions = Some(log);
                self.settings.overlay_buffs = Some(buffs);
            }
            Step::Wishes => {
                let [pity, radiance] = onboarding.over_wishes.map(|ticked| yes && ticked);
                self.settings.overlay_pity = Some(pity);
                self.settings.overlay_radiance = Some(radiance);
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
        let asked = onboarding.questions.iter().flat_map(|step| step.offers());
        let asked = asked.map(|offer| (*offer).to_owned());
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
            Step::Exploration => {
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
            Step::Combat => {
                let adds = self.onboarding.as_ref().is_some_and(|o| o.adds(step));
                let texts = if adds {
                    [text.onboarding.add_buffs, text.onboarding.add_buffs_detail]
                } else {
                    [
                        text.onboarding.ask_overlay,
                        text.onboarding.ask_overlay_detail,
                    ]
                };
                let chosen = self.over_fights();
                let yes = if adds && chosen[2] {
                    text.onboarding.add_buffs_yes
                } else {
                    text.onboarding.overlay_yes(chosen)
                };
                let example = self.overlay_example(time, example, cx);
                self.question(step, texts, yes, time, example, cx)
            }
            Step::Wishes => {
                let texts = [text.onboarding.ask_pity, text.onboarding.ask_pity_detail];
                let yes = text.onboarding.pity_yes(self.over_wishes());
                let example = self.wishes_example(example, cx);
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
        let scene = step.scene(text);
        let no = if onboarding.is_some_and(|o| o.adds(step)) {
            text.onboarding.as_before
        } else {
            text.onboarding.not_now
        };
        let answers = [("yes", yes, true), ("no", no, false)];
        let answers = answers.map(|(id, label, yes)| {
            answer(id, label).on_click(cx.listener(move |this, _, window, cx| {
                this.answer(yes, window, cx);
            }))
        });
        let question = v_flex()
            .w(px(QUESTION))
            .flex_shrink_0()
            .children(above(text, update, scene).map(|above| slide(block(0), above)))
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
                v_flex()
                    .mt(px(18.))
                    .gap(px(2.))
                    .text_size(px(12.))
                    .text_color(dim_sand())
                    .children(scene.map(|_| text.onboarding.windowed))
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

    fn over_fights(&self) -> [bool; 3] {
        let onboarding = self.onboarding.as_ref();
        onboarding.map_or([true; 3], |o| o.over_fights)
    }

    fn over_wishes(&self) -> [bool; 2] {
        let onboarding = self.onboarding.as_ref();
        onboarding.map_or([true; 2], |o| o.over_wishes)
    }

    /// The real last actions, DPS and buffs over a rough copy of the game, placed as they are
    /// there. Each one can be ticked.
    fn overlay_example(&self, time: f32, width: f32, cx: &mut Context<Self>) -> Div {
        let time = if self.animated { time } else { 0. };
        let text = self.text();
        let chosen = self.over_fights();
        let adds = self
            .onboarding
            .as_ref()
            .is_some_and(|o| o.adds(Step::Combat));
        let half = (width - CARDS_GAP) / 2.;
        let parts = [
            (
                0,
                Part::Log,
                text.onboarding.actions,
                [width, width * LOG_SHAPE],
                LOG_AROUND,
            ),
            (
                1,
                Part::Damage,
                text.onboarding.damage,
                [half, half * FIGHT_SHAPE],
                FIGHT_AROUND,
            ),
            (
                2,
                Part::Buffs,
                text.onboarding.buffs,
                [half, half * FIGHT_SHAPE],
                FIGHT_AROUND,
            ),
        ];
        let [log, damage, buffs] = parts.map(|(at, part, name, size, around)| {
            let preview = Preview::fighting(text, &self.names, time).only(part);
            let picture = piece(size, around, &preview, part, None);
            let new = (adds && part == Part::Buffs).then_some(text.onboarding.new_here);
            card(name, chosen[at], new, picture).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(onboarding) = &mut this.onboarding {
                    onboarding.over_fights = ticking(onboarding.over_fights, at);
                }
                cx.notify();
            }))
        });
        let below = h_flex()
            .items_start()
            .gap(px(CARDS_GAP))
            .child(damage)
            .child(buffs);
        let cards = v_flex()
            .w(px(width))
            .gap(px(CARDS_GAP))
            .child(log)
            .child(below);
        made_up(cards, text.onboarding.overlay_example)
    }

    /// The real pity, in the corner of a wish screen: its lines can be ticked.
    fn wishes_example(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let chosen = self.over_wishes();
        let preview = Preview::wishing(text, chosen);
        let size = [width, width * WISHES_SHAPE];
        let banner = picture("splash", DEMO[0].0)
            .absolute()
            .size_full()
            .object_fit(ObjectFit::Cover);
        let picture = piece(
            size,
            WISHES_AROUND,
            &preview,
            Part::Pity,
            Some(banner.into_any_element()),
        );
        let lines = [(0, text.onboarding.pity), (1, text.wishes.radiance)];
        let ticks = lines.map(|(at, name)| {
            tick(name, chosen[at], None).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(onboarding) = &mut this.onboarding {
                    onboarding.over_wishes = ticking(onboarding.over_wishes, at);
                }
                cx.notify();
            }))
        });
        let ticks = h_flex().justify_center().gap(px(40.)).children(ticks);
        let example = v_flex().gap(px(10.)).child(picture).child(ticks);
        made_up(example, text.onboarding.pity_example)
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
            card(name, ticked, None, picture).on_click(cx.listener(move |this, _, _, cx| {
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

/// Over a question: whether an update brought it, and when the overlay shows it.
fn above(text: &Text, update: bool, scene: Option<&'static str>) -> Option<Div> {
    let dim = |words: &'static str| div().text_color(dim_sand()).child(words);
    let words = match (update, scene) {
        (true, Some(scene)) => vec![dim(text.onboarding.new), dim("·"), div().child(scene)],
        (true, None) => vec![div().child(text.onboarding.new)],
        (false, Some(scene)) => vec![div().child(scene)],
        (false, None) => return None,
    };
    let above = h_flex()
        .gap(px(6.))
        .mb(px(10.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::accent())
        .children(words);
    Some(above)
}

/// Something to tick, by its name. `new`: said beside it.
fn tick(name: &'static str, ticked: bool, new: Option<&'static str>) -> Press {
    let mark = h_flex()
        .justify_center()
        .size(px(18.))
        .rounded(px(5.))
        .border_1()
        .border_color(if ticked { sand() } else { dim_sand() })
        .when(ticked, |this| {
            let mark = Icon::new(IconName::Check).size(px(13.));
            this.bg(sand()).text_color(rgb(0x1d1a12)).child(mark)
        });
    let new = new.map(|new| {
        div()
            .px(px(6.))
            .rounded(px(5.))
            .border_1()
            .border_color(theme::accent().opacity(0.4))
            .text_size(px(11.))
            .text_color(theme::accent())
            .child(new)
    });
    press(name, name)
        .role(Role::CheckBox)
        .aria_toggled(ticked.into())
        .text_color(pale_sand())
        .hover(|style| style.text_color(sand()))
        .child(h_flex().gap(px(8.)).child(mark).child(name).children(new))
}

/// The same with its picture, above.
fn card(name: &'static str, ticked: bool, new: Option<&'static str>, picture: Div) -> Press {
    tick(name, ticked, new)
        .flex_col_reverse()
        .gap(px(10.))
        .child(picture.when(!ticked, |this| this.opacity(0.45)))
}

/// Once one of them is ticked, or no longer is. There is always one.
fn ticking<const N: usize>(mut chosen: [bool; N], one: usize) -> [bool; N] {
    chosen[one] = !chosen[one];
    if chosen == [false; N] {
        chosen[one] = true;
    }
    chosen
}

/// A piece of the screen around this element of the overlay, `around` wide. `behind`: over the
/// whole piece, or a rough copy of the game.
fn piece(
    size: [f32; 2],
    around: f32,
    preview: &Preview,
    part: Part,
    behind: Option<AnyElement>,
) -> Div {
    let scale = size[0] / around;
    let layout = Layout::default();
    let element = preview.size(part).unwrap_or_default();
    let place = layout.place(part).position(element, FULL_SIZE.into());
    // Nothing from outside the screen.
    let from = |axis: usize, screen: f32| {
        let shown = size[axis] / scale;
        let from = place[axis] + (element[axis] - shown) / 2.;
        px(-from.clamp(0., screen - shown) * scale)
    };
    let width = px(FULL_SIZE.0 * scale);
    let screen = if behind.is_some() {
        div().w(width).h(px(FULL_SIZE.1 * scale))
    } else {
        game_screen(Scene::Fight, FULL_SIZE.into(), scale)
    };
    let screen = screen
        .absolute()
        .left(from(0, FULL_SIZE.0))
        .top(from(1, FULL_SIZE.1))
        .child(preview.draw(layout, FULL_SIZE.into(), scale));
    div()
        .relative()
        .w(px(size[0]))
        .h(px(size[1]))
        .rounded(px(CORNER))
        .overflow_hidden()
        .bg(rgb(0x1a2130))
        .children(behind)
        .child(screen)
        .child(rounding())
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
    use super::{BUFFS, DOORS, Onboarding, Step, beat, chosen, light, overlay, ticking};
    use crate::settings::Settings;

    #[test]
    fn a_door_follows_another() {
        // One step further, each door has taken the place of the next one.
        for (step, after) in [
            (Step::Discord, Step::Exploration),
            (Step::Exploration, Step::Combat),
            (Step::Combat, Step::Wishes),
            (Step::Wishes, Step::Startup),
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
        let settings = Settings {
            overlay: true,
            overlay_log: false,
            ..Settings::default()
        };
        let after = |new: &[&'static str]| Onboarding::after_update(new, &settings, true);
        let mut asking = after(&["chests", BUFFS, "pity"]);
        assert!(asking.step == Step::Exploration && asking.back().is_none());
        assert!(!asking.adds(Step::Exploration) && !asking.adds(Step::Wishes));
        assert_eq!(asking.place(Step::Exploration).unwrap(), "1 / 3");
        asking.go(asking.next());
        // The DPS and the last actions as the player left them.
        assert!(asking.step == Step::Combat && asking.adds(Step::Combat));
        assert_eq!(asking.over_fights, [false, true, true]);
        assert!(asking.back() == Some(Step::Exploration));
        asking.go(asking.next());
        assert!(asking.step == Step::Wishes && asking.next() == Step::Done);
        // A question on its own has no place to tell.
        let alone = after(&["pity"]);
        assert!(alone.place(Step::Wishes).is_none() && alone.next() == Step::Done);
    }

    #[test]
    fn those_of_0_1_3_count_as_asked() {
        let asked = Settings::default().asked;
        assert_eq!(asked, ["discord", "overlay"].map(String::from).into());
        let all = Step::questions().flat_map(|step| step.offers());
        let new = all.filter(|offer| !asked.contains(**offer));
        let new: Vec<_> = new.copied().filter(|offer| *offer != "startup").collect();
        if overlay::AVAILABLE {
            assert_eq!(new, ["chests", BUFFS, "pity"]);
        }
    }

    #[test]
    fn what_was_chosen_in_the_settings_is_not_offered() {
        let mut settings = Settings {
            overlay: true,
            ..Settings::default()
        };
        // They follow the DPS: nobody chose them yet.
        assert!(settings.shows_buffs() && !chosen(BUFFS, &settings));
        settings.overlay_buffs = Some(false);
        assert!(chosen(BUFFS, &settings) && !chosen("pity", &settings));
    }

    #[test]
    fn one_is_always_ticked() {
        assert_eq!(ticking([true, true], 0), [false, true]);
        assert_eq!(ticking([false, true], 1), [false, true]);
    }

    #[test]
    fn the_pulse_has_no_jump() {
        let steps = (0..1000).map(|i| beat(i as f32 / 1000.));
        let steps: Vec<f32> = steps.collect();
        assert!(steps.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        assert!(steps[0].abs() < 0.01 && steps[999] == 0.);
    }
}
