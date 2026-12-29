//! The window that installs Aaru, or removes it: the logo, whose crystal fills
//! up, then the door that leads to Aaru. The work itself is in `crate::setup`.

use std::path::PathBuf;

use crate::setup::{self, Installed, Problem, Task};

use super::loading::halo;
use super::logo::{Place, doors, filling};
use super::motion::{glide, smooth};
use super::onboarding::{dim_sand, pale_sand, sand};
use super::*;

const WINDOW: Size<Pixels> = size(px(460.), px(600.));
/// The logo, from the middle of the window.
const LOGO: Place = Place {
    x: 0.,
    y: -128.,
    size: 170.,
};
/// The doors open around this point of the logo, a little under its centre.
const UNDER_CENTER: f32 = 12. / 256.;
/// How much larger each door is than the one inside it, as in the first questions.
const DOOR: f32 = 2.3;
/// Light of the doors, from the inside to the outside.
const LIGHTS: [f32; 4] = [0., 0.8, 0.5, 0.25];
/// From the middle of the window to the first line.
const CONTENT: f32 = -14.;
/// Above it, the doors fade away on this height.
const FADE: f32 = 70.;
const WIDTH: f32 = 316.;
const LINUX: bool = cfg!(target_os = "linux");

/// Moments, in seconds. Installing takes less time than filling the crystal, which is
/// there to be seen.
const ENTRANCE: (f32, f32) = (0.05, 0.4);
const FILL: (f32, f32) = (0.1, 1.2);
/// Until the work is done, the crystal stops halfway.
const HALF: f32 = FILL.0 + FILL.1 / 2.;
const PAUSE: f32 = 0.3;
const DOOR_OPENS: f32 = 0.8;
/// The time that the new window takes to come, at least.
const LEAVING: f32 = 1.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Ask,
    /// Whether the data must really go.
    Sure,
    Working,
    /// Aaru is opening.
    Leaving,
    Removed,
}

/// What came out of the work. `None` while it goes on.
type Outcome = Option<Result<Option<PathBuf>>>;

struct Setup {
    task: Task,
    language: Lang,
    step: Step,
    /// When it began.
    since: Instant,
    folder: PathBuf,
    desktop: bool,
    /// Whether the data goes too.
    data: bool,
    outcome: Outcome,
    error: Option<SharedString>,
}

/// Opens this window alone, and returns when it is closed.
pub fn run(task: Task, settings: &Settings) {
    let (language, animations) = (settings.language, settings.animations);
    overlay::application(settings)
        .with_assets(crate::assets::Files)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply(cx);
            apply_system_reduce_motion(cx);
            motion::follow(animations, cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, WINDOW, cx))),
                is_resizable: false,
                is_minimizable: false,
                app_id: Some("aaru".into()),
                window_decorations: Some(WindowDecorations::Client),
                ..TitleBar::window_options()
            };
            let window = gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_window_title("Aaru");
                cx.new(|_| Setup::new(task, language))
            });
            cx.spawn(async move |cx| match window.await {
                Ok((window, _)) => {
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                }
                Err(e) => {
                    eprintln!("cannot open the window: {e:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

impl Setup {
    fn new(task: Task, language: Lang) -> Self {
        Self {
            task,
            language,
            step: Step::Ask,
            since: Instant::now(),
            folder: setup::usual_folder(),
            desktop: false,
            data: false,
            outcome: None,
            error: None,
        }
    }

    fn text(&self) -> &'static Text {
        Text::of(self.language)
    }

    fn time(&self) -> f32 {
        self.since.elapsed().as_secs_f32()
    }

    fn go(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        self.since = Instant::now();
        cx.notify();
    }

    /// Starts what this window is for. Only once: the button is gone afterwards.
    fn work(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.outcome = None;
        self.go(Step::Working, cx);
        let (task, folder) = (self.task.clone(), self.folder.clone());
        let (desktop, data) = (self.desktop, self.data);
        let work = cx.background_executor().spawn(async move {
            match task {
                Task::Install { .. } => setup::install(&folder, desktop).map(Some),
                Task::Replace(installed) => setup::replace(&installed).map(Some),
                Task::Open(installed) => Ok(Some(installed.program)),
                Task::Uninstall => setup::uninstall(data).map(|()| None),
            }
        });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |this, cx| {
                this.outcome = Some(outcome);
                // The other half, however long it took.
                if let Some(half) = Instant::now().checked_sub(Duration::from_secs_f32(HALF)) {
                    this.since = this.since.max(half);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The next step, when it is time.
    fn advance(&mut self, animated: bool, cx: &mut Context<Self>) {
        let waited = |time: f32| !animated || self.time() > time;
        match self.step {
            Step::Working if matches!(self.outcome, Some(Err(_))) || waited(FILL.1 + PAUSE) => {
                match self.outcome.take() {
                    None => {}
                    Some(Ok(Some(program))) => self.leave(&program, cx),
                    Some(Ok(None)) => self.go(Step::Removed, cx),
                    Some(Err(e)) => self.fail(&e, cx),
                }
            }
            Step::Leaving if waited(LEAVING) => cx.quit(),
            _ => {}
        }
    }

    fn fail(&mut self, error: &anyhow::Error, cx: &mut Context<Self>) {
        eprintln!("{error:#}");
        let text = self.text().setup;
        self.error = Some(match error.downcast_ref() {
            Some(Problem::StillOpen) => text.still_open.into(),
            Some(Problem::NotEmpty) => text.not_empty.into(),
            None => format!("{} {error:#}", text.failed).into(),
        });
        self.go(Step::Ask, cx);
    }

    /// Opens Aaru, and goes through the door.
    fn leave(&mut self, program: &std::path::Path, cx: &mut Context<Self>) {
        match setup::open(program, self.language) {
            Ok(()) => self.go(Step::Leaving, cx),
            Err(e) => self.fail(&e, cx),
        }
    }

    fn open_as_it_is(&mut self, cx: &mut Context<Self>) {
        let kept = setup::keep_as_is().and_then(|()| Ok(restart::program()?.to_owned()));
        match kept {
            Ok(program) => self.leave(&program, cx),
            Err(e) => self.fail(&e, cx),
        }
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(path) = paths.first() {
                    this.folder = setup::folder_in(path);
                    this.error = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// How much of the crystal is lit. It empties when Aaru goes away.
    fn filled(&self, animated: bool) -> f32 {
        let moved = match self.step {
            Step::Ask | Step::Sure => 0.,
            Step::Working if animated => ((self.time() - FILL.0) / FILL.1).clamp(0., 1.),
            Step::Working if self.outcome.is_none() => 0.5,
            Step::Working | Step::Leaving | Step::Removed => 1.,
        };
        let waiting = self.step == Step::Working && self.outcome.is_none();
        let moved = if waiting { moved.min(0.5) } else { moved };
        // Gentle at both ends.
        let moved = moved * moved * (3. - 2. * moved);
        match self.task {
            Task::Install { .. } | Task::Replace(_) => moved,
            Task::Open(_) => 1.,
            Task::Uninstall => 1. - moved,
        }
    }

    fn logo(&self, shown: f32, animated: bool) -> impl IntoElement {
        let opened = match self.step {
            Step::Leaving if animated => glide(self.time() / DOOR_OPENS),
            _ => 0.,
        };
        // Two doors further, nothing is left but the dark.
        let behind = 2. * opened;
        let around = |size: f32| Place {
            y: LOGO.y + UNDER_CENTER * (LOGO.size - size),
            size,
            ..LOGO
        };
        let frames = LIGHTS.iter().enumerate().map(|(i, light)| {
            let size = LOGO.size * DOOR.powf(i as f32 + behind);
            (around(size), light * shown * (1. - opened))
        });
        let light = shown * (1. - smooth(opened, (0., 0.5)));
        let logo = around(LOGO.size * DOOR.powf(behind));
        div()
            .absolute()
            .size_full()
            .child(doors(frames.collect()))
            // Nothing goes through the words.
            .child(
                div()
                    .absolute()
                    .top(relative(0.5))
                    .bottom_0()
                    .mt(px(CONTENT - FADE))
                    .w_full()
                    .opacity(1. - opened)
                    .child(div().h(px(FADE)).bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::sidebar().opacity(0.), 0.),
                        linear_color_stop(theme::sidebar(), 1.),
                    )))
                    .child(div().size_full().bg(theme::sidebar())),
            )
            .child(halo(logo, self.filled(animated) * light))
            .child(filling(logo, self.filled(animated), light))
    }

    fn content(&self, cx: &mut Context<Self>) -> Div {
        let text = self.text().setup;
        let content = v_flex()
            .absolute()
            .top(relative(0.5))
            .mt(px(CONTENT))
            .w_full()
            .items_center();
        match (self.step, &self.task) {
            (Step::Leaving, _) => content,
            (Step::Working, Task::Uninstall) => content.child(title(text.removing)),
            (Step::Working, Task::Open(_)) => content.child(title("Aaru")),
            (Step::Working, _) => {
                let asking = LINUX && self.outcome.is_none() && self.time() > HALF;
                let doing = if asking {
                    text.asking_password
                } else {
                    text.installing
                };
                content.child(title("Aaru")).child(detail(doing))
            }
            (Step::Removed, _) => content.child(title(text.removed)).child(
                pill("close", self.text().close, false)
                    .mt(px(24.))
                    .on_click(|_, _, cx| cx.quit()),
            ),
            (Step::Sure, _) => content
                .child(title(text.sure))
                .child(detail(text.sure_detail))
                // Not where the last click was: a double click must not delete anything.
                .child(self.cancel(cx).mt(px(22.)))
                .child(
                    pill("delete", text.sure_action, true)
                        .mt(px(10.))
                        .on_click(cx.listener(|this, _, _, cx| this.work(cx))),
                ),
            (Step::Ask, Task::Uninstall) => self.ask_uninstall(content, cx),
            (Step::Ask, Task::Install { known }) => self.ask_install(content, *known, cx),
            (Step::Ask, Task::Replace(installed)) => self.ask_replace(content, installed, cx),
            (Step::Ask, Task::Open(installed)) => content
                .child(title(text.installed))
                .child(detail(text.installed_detail))
                .child(self.go_button(text.open, cx))
                .children(self.put_back(installed, cx))
                .children(self.problem()),
        }
    }

    fn ask_install(&self, content: Div, known: bool, cx: &mut Context<Self>) -> Div {
        let text = self.text().setup;
        let elsewhere = cfg!(windows) && self.folder != setup::usual_folder();
        let megabytes = setup::size() / 1_000_000;
        let note = elsewhere.then(|| note(text.other_folder, dim_sand()));
        content
            .child(title(if known { text.install_known } else { "Aaru" }))
            .child(if known {
                detail(text.install_known_detail)
            } else {
                let about = format!("{} · {megabytes} {}", updates::VERSION, text.megabytes);
                detail(about)
            })
            .child(self.folder_row(cx))
            .children(self.problem().or(note))
            .child(self.go_button(text.install, cx))
            .children(password(text.password))
            .when(!LINUX, |this| {
                this.child(
                    self.checkbox("desktop", text.desktop, self.desktop)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.desktop = !this.desktop;
                            cx.notify();
                        })),
                )
            })
    }

    /// The same version again: a damaged one, or another build. Never an older one.
    fn put_back(&self, installed: &Installed, cx: &mut Context<Self>) -> Option<Press> {
        if installed.version != updates::VERSION {
            return None;
        }
        let replace = Task::Replace(installed.clone());
        let button = pill("put-back", self.text().setup.put_back, false)
            .mt(px(10.))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.task = replace.clone();
                this.work(cx);
            }));
        Some(button)
    }

    fn ask_replace(&self, content: Div, installed: &Installed, cx: &mut Context<Self>) -> Div {
        let text = self.text().setup;
        content
            .child(title(format!("Aaru {}", updates::VERSION)))
            .when(!installed.version.is_empty(), |this| {
                this.child(detail(format!("{} {}", text.replace, installed.version)))
            })
            .child(self.go_button(text.replace_action, cx))
            .children(password(text.password))
            .children(self.problem())
    }

    fn ask_uninstall(&self, content: Div, cx: &mut Context<Self>) -> Div {
        let text = self.text().setup;
        content
            .child(title(text.remove))
            .child(detail(text.remove_detail).when(self.data, |this| this.opacity(0.35)))
            .child(
                pill("go", text.remove_action, true)
                    .mt(px(22.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.data {
                            this.go(Step::Sure, cx);
                        } else {
                            this.work(cx);
                        }
                    })),
            )
            .child(self.cancel(cx))
            .child(
                self.checkbox("data", text.remove_data, self.data)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.data = !this.data;
                        cx.notify();
                    })),
            )
            .children(self.problem())
    }

    /// The button that does what the window is for.
    fn go_button(&self, label: &'static str, cx: &mut Context<Self>) -> Press {
        pill("go", label, true)
            .mt(px(14.))
            .on_click(cx.listener(|this, _, _, cx| this.work(cx)))
    }

    /// Back to the question, or out.
    fn cancel(&self, cx: &mut Context<Self>) -> Press {
        pill("cancel", self.text().setup.cancel, false)
            .mt(px(10.))
            .on_click(cx.listener(|this, _, _, cx| match this.step {
                Step::Sure => this.go(Step::Ask, cx),
                _ => cx.quit(),
            }))
    }

    fn folder_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().setup;
        let folder = self.folder.display().to_string();
        h_flex()
            .mt(px(16.))
            .w(px(WIDTH))
            .h(px(36.))
            .pl(px(16.))
            .pr(px(6.))
            .gap(px(8.))
            .rounded(px(18.))
            .bg(theme::text().opacity(0.04))
            .text_size(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(pale_sand())
                    .child(folder),
            )
            .child(
                press("folder", text.change_folder)
                    .flex_shrink_0()
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(13.))
                    .text_color(sand())
                    .hover(|style| style.bg(sand().opacity(0.12)))
                    .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)))
                    .child(text.change_folder),
            )
    }

    fn checkbox(&self, id: &'static str, label: &'static str, on: bool) -> Press {
        let square = div()
            .size(px(15.))
            .rounded(px(4.))
            .border_1()
            .border_color(if on { sand() } else { dim_sand().opacity(0.7) })
            .flex()
            .items_center()
            .justify_center()
            .when(on, |this| {
                let check = Icon::new(IconName::Check).size(px(11.));
                this.bg(sand()).child(check.text_color(rgb(0x1d1a12)))
            });
        press(id, label)
            .selected(on)
            .mt(px(14.))
            .px(px(8.))
            .py(px(4.))
            .gap(px(9.))
            .rounded(px(6.))
            .text_size(px(12.5))
            .text_color(pale_sand())
            .hover(|style| style.text_color(sand()))
            .child(square)
            .child(label)
    }

    fn problem(&self) -> Option<Div> {
        let error = self.error.clone()?;
        Some(note(error, theme::red()))
    }

    /// Under the rest: the language, and the way in without installing anything.
    fn bottom(&self, cx: &mut Context<Self>) -> Option<Div> {
        let Task::Install { known } = self.task else {
            return None;
        };
        if self.step != Step::Ask {
            return None;
        }
        let link = |id: &'static str, label: &'static str, lit: bool| {
            press(id, label)
                .px(px(9.))
                .py(px(8.))
                .text_size(px(12.))
                .text_color(if lit { sand() } else { dim_sand() })
                .hover(|style| style.text_color(sand()))
                .child(label)
        };
        let languages = [Lang::French, Lang::English].map(|lang| {
            let chosen = self.language == lang;
            link(lang.code(), lang.name(), chosen)
                .selected(chosen)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.language = lang;
                    cx.notify();
                }))
        });
        let without = link("without", self.text().setup.without, false)
            .on_click(cx.listener(|this, _, _, cx| this.open_as_it_is(cx)));
        Some(
            h_flex()
                .absolute()
                .bottom(px(12.))
                .w_full()
                .justify_center()
                // Someone who knows Aaru has already chosen, in the settings.
                .when(!known, |this| {
                    this.children(languages)
                        .child(div().text_color(dim_sand()).child("·"))
                })
                .child(without),
        )
    }

    /// Moves the window, and closes it.
    fn title_bar(&self) -> impl IntoElement {
        let close = self.text().close;
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .child(
                TitleBar::new()
                    .window_controls(false)
                    .bg(transparent_black())
                    .border_color(transparent_black()),
            )
            .child(
                div()
                    .id("close-window")
                    .role(Role::Button)
                    .aria_label(close)
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(46.))
                    .h(TITLE_BAR_HEIGHT)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme::muted())
                    .hover(|style| style.bg(theme::red()).text_color(theme::text()))
                    // Windows closes it by itself there.
                    .window_control_area(WindowControlArea::Close)
                    .when(!cfg!(windows), |this| {
                        this.on_click(|_, window, _| window.remove_window())
                    })
                    .child(Icon::new(IconName::WindowClose).small()),
            )
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let animated = !cx.reduce_motion();
        self.advance(animated, cx);
        let shown = match self.step {
            _ if !animated => 1.,
            Step::Leaving => 1.,
            _ => smooth(self.time(), ENTRANCE),
        };
        // Only the words change from one step to the next.
        let first = self.step == Step::Ask && self.error.is_none();
        let held = self.outcome.is_none() && self.time() > HALF + 0.1;
        let moving =
            shown < 1. || self.step == Step::Leaving || (self.step == Step::Working && !held);
        if moving {
            window.request_animation_frame();
        }
        let content = self.content(cx).opacity(shown);
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::sidebar())
            .text_color(theme::text())
            .text_size(px(13.))
            .child(self.logo(if first { shown } else { 1. }, animated))
            .child(content)
            .children(self.bottom(cx))
            .child(self.title_bar())
    }
}

fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(22.))
        .line_height(px(30.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn detail(text: impl Into<SharedString>) -> Div {
    div()
        .mt(px(3.))
        .max_w(px(350.))
        .text_center()
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(pale_sand())
        .child(text.into())
}

fn note(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .mt(px(8.))
        .max_w(px(350.))
        .text_center()
        .text_size(px(11.5))
        .line_height(px(16.))
        .text_color(color)
        .child(text.into())
}

/// Said before the desktop asks for it.
fn password(text: &'static str) -> Option<Div> {
    LINUX.then(|| note(text, dim_sand()).max_w(px(WIDTH)).mt(px(14.)))
}

/// Like the answers to the first questions. `strong`: what the window is for.
fn pill(id: &'static str, label: &'static str, strong: bool) -> Press {
    let dark = rgb(0x1d1a12);
    press(id, label)
        .w(px(WIDTH))
        .h(px(46.))
        .justify_center()
        .rounded(px(23.))
        .border_1()
        .border_color(rgb(if strong { 0x57503c } else { 0x2f2c24 }))
        .bg(rgb(if strong { 0x1d1a11 } else { 0x0f0e0b }))
        .text_size(px(14.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if strong { sand() } else { pale_sand() })
        .hover(move |style| {
            if strong {
                style.bg(sand()).text_color(dark)
            } else {
                style.bg(rgb(0x1d1a11))
            }
        })
        .child(label)
}
