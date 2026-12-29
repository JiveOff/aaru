//! First launch, when nothing was ever saved: an entrance, then two questions.
//! Each step goes through a door in the shape of the logo.

use crate::accounts;
use crate::assets::LOGO_ICON;
use crate::overlay::layout::Layout;
use crate::overlay::{self, DEMO, FULL_SIZE, Preview};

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
/// The numbers have to be readable: larger than on the small screen they are on.
const OVERLAY_SCALE: f32 = 0.62;

/// Areas of Natlan and characters of the made-up activity, in turn.
const PLAYED: [(u64, u64); 3] = [(44, 10000106), (45, 10000103), (43, 10000107)];
const PLAYED_FOR: i64 = 3;

/// The colours of the logo's sandstone, rather than those of the pages.
fn sand() -> Hsla {
    rgb(0xf2e2ba).into()
}
fn pale_sand() -> Hsla {
    rgb(0xb9b3a4).into()
}
fn dim_sand() -> Hsla {
    rgb(0x928d81).into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Entrance,
    Discord,
    Overlay,
    /// The waiting screen has taken over.
    Done,
}

pub(super) struct Onboarding {
    started: Instant,
    step: Step,
    /// When it began.
    since: Instant,
    before: Option<Step>,
    /// How many doors were behind when it began.
    from: f32,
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
        // The questions come with images: they have the time to arrive.
        for (avatar, ..) in DEMO {
            has_image(&format!("avatars/{avatar}"));
        }
        let now = Instant::now();
        Self {
            started: now,
            step: Step::Entrance,
            since: now,
            before: None,
            from: 0.,
            still,
        }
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
        Step::Discord | Step::Overlay if size > 1 => light / 2.,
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
        // Discord's example only changes each second, see `ticking`.
        if !onboarding.still && (step != Step::Discord || time < SETTLED) {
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
                    .on_click(cx.listener(|this, _, _, cx| this.step_to(Step::Discord, cx)))
            });
        Some(screen.into_any_element())
    }

    /// Again, from the settings. Accounts and settings stay as they are until the
    /// last answer, which saves the two answers.
    pub(super) fn play_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Page::Overview, window, cx);
        self.onboarding = Some(Onboarding::start(!self.animated));
        self.stage = Stage::Onboarding;
        cx.notify();
    }

    /// The last question and the doors, which give way to the waiting screen.
    pub(super) fn threshold(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let onboarding = self.onboarding.as_ref().filter(|o| o.fading())?;
        let time = onboarding.time();
        let question = (time < LEAVING).then(|| {
            div()
                .absolute()
                .size_full()
                .opacity(1. - time / LEAVING)
                .child(self.screen(
                    onboarding.before.unwrap_or(Step::Overlay),
                    SETTLED,
                    window,
                    cx,
                ))
        });
        let layer = div().absolute().inset_0().child(onboarding.doors());
        Some(layer.children(question))
    }

    /// Clicks are for the step on display, not for the one that leaves.
    fn step_to(&mut self, step: Step, cx: &mut Context<Self>) {
        let Some(onboarding) = &mut self.onboarding else {
            return;
        };
        if onboarding.before.is_some() && onboarding.time() < CONTENT_IN {
            return;
        }
        onboarding.go(step);
        if step == Step::Done {
            self.end_onboarding(cx);
        }
        cx.notify();
    }

    fn answer(&mut self, yes: bool, cx: &mut Context<Self>) {
        match self.onboarding.as_ref().map(|o| o.step) {
            Some(Step::Discord) => {
                self.settings.discord = yes;
                let next = if overlay::AVAILABLE {
                    Step::Overlay
                } else {
                    Step::Done
                };
                self.step_to(next, cx);
            }
            Some(Step::Overlay) => {
                self.settings.overlay = yes;
                self.step_to(Step::Done, cx);
            }
            _ => {}
        }
    }

    /// Nothing is saved or shown to others before this.
    fn end_onboarding(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Loading;
        self.loader = Loader::new();
        self.set_discord(self.settings.discord);
        self.open_overlay(cx);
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
                    text.onboarding.discord_yes,
                    if overlay::AVAILABLE { "1 / 2" } else { "1 / 1" },
                ];
                self.question(
                    texts,
                    time,
                    self.discord_example(time, example),
                    Step::Entrance,
                    cx,
                )
            }
            Step::Overlay | Step::Done => {
                let texts = [
                    text.onboarding.ask_overlay,
                    text.onboarding.ask_overlay_detail,
                    text.onboarding.overlay_yes,
                    "2 / 2",
                ];
                self.question(
                    texts,
                    time,
                    self.overlay_example(time, example),
                    Step::Discord,
                    cx,
                )
            }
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

    /// `texts`: title, detail, positive answer, and place among the questions.
    fn question(
        &self,
        [title, detail, yes, place]: [&'static str; 4],
        time: f32,
        example: Div,
        back: Step,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let block = |i: usize| smooth(time, (CONTENT_IN + i as f32 * STAGGER, BLOCK));
        let answers = [("yes", yes, true), ("no", text.onboarding.not_now, false)];
        let answers = answers.map(|(id, label, yes)| {
            answer(id, label).on_click(cx.listener(move |this, _, _, cx| this.answer(yes, cx)))
        });
        let question = v_flex()
            .w(px(QUESTION))
            .flex_shrink_0()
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
        let back = press("back", text.back)
            .ml(px(-12.))
            .px(px(12.))
            .py(px(8.))
            .text_color(pale_sand())
            .hover(|style| style.text_color(sand()))
            .on_click(cx.listener(move |this, _, _, cx| this.step_to(back, cx)))
            .child(text.back);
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
                    .child(back)
                    .child(div().text_size(px(12.)).text_color(dim_sand()).child(place)),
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

    /// The real overlay, on a rough copy of the game.
    fn overlay_example(&self, time: f32, width: f32) -> Div {
        let time = if self.animated { time } else { 0. };
        let preview = Preview::fighting(self.text(), time);
        game_screen(px(width)).child(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .w(px(FULL_SIZE.0 * OVERLAY_SCALE))
                .h(px(FULL_SIZE.1 * OVERLAY_SCALE))
                .child(preview.draw(Layout::default(), OVERLAY_SCALE)),
        )
    }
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
    use super::{DOORS, Step, beat, light};

    #[test]
    fn a_door_follows_another() {
        // One step further, each door has taken the place of the next one.
        for door in 0..DOORS - 1 {
            let (now, next) = (light(door + 1, Step::Discord), light(door, Step::Overlay));
            assert_eq!(now, next, "{door}");
        }
        assert!((0..DOORS).all(|door| light(door, Step::Done) == 0.));
        // Nothing smaller than the logo, which stands alone.
        assert_eq!(light(2, Step::Entrance), 0.);
        assert!(light(3, Step::Entrance) > light(4, Step::Entrance));
    }

    #[test]
    fn the_pulse_has_no_jump() {
        let steps = (0..1000).map(|i| beat(i as f32 / 1000.));
        let steps: Vec<f32> = steps.collect();
        assert!(steps.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        assert!(steps[0].abs() < 0.01 && steps[999] == 0.);
    }
}
