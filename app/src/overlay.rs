//! What is drawn over the game: DPS and team in the bottom left corner, and the
//! next action of a rotation under the character.

#[cfg(windows)]
mod system;

use std::sync::Arc;
use std::time::Duration;

use aaru_core::combat::{Fight, Kind, Source};
use aaru_core::gear;
use aaru_core::training::{self, LATE_MS, Progress, Rotation, Step, Verdict, Wait};
use chrono::Local;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::assets::has_image;
use crate::engine::{Engine, Model, Status};
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;
use crate::view::Stats;

const REFRESH: Duration = Duration::from_millis(33);
/// While there is nothing to draw.
const REFRESH_IDLE: Duration = Duration::from_millis(200);
/// A finished fight stays this long, in milliseconds.
const KEPT_MS: i64 = 15_000;
/// Window size for which the game draws its interface at full size.
const FULL_SIZE: (f32, f32) = (1920., 1080.);
/// Below this, nothing could be read.
const SMALLEST: f32 = 0.6;
const SHOWN_BEFORE: usize = 3;
const SHOWN_AFTER: usize = 4;

/// What is printed on the keys of the player's keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    skill: char,
    burst: char,
    slots: [char; 4],
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            skill: 'E',
            burst: 'Q',
            slots: ['1', '2', '3', '4'],
        }
    }
}

#[cfg(windows)]
impl Keys {
    /// Skill, burst, then the characters.
    fn all_mut(&mut self) -> impl Iterator<Item = &mut char> {
        [&mut self.skill, &mut self.burst]
            .into_iter()
            .chain(&mut self.slots)
    }
}

/// Everything on display, to redraw only when it changes.
#[derive(Clone, Debug, Default, PartialEq)]
struct Scene {
    damage: Option<Damage>,
    training: Option<Training>,
}

#[derive(Clone, Debug, PartialEq)]
struct Damage {
    live: bool,
    seconds: i64,
    dps: f64,
    /// Icon of the toughest enemy.
    enemy: Option<&'static str>,
    team: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq)]
struct Member {
    avatar: u64,
    color: Hsla,
    dps: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Training {
    past: Vec<(Step, Verdict)>,
    now: Step,
    moment: Moment,
    /// Place in the team of the character to switch to.
    switch: Option<usize>,
    next: Vec<Step>,
}

/// When to play the next step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Moment {
    /// Nothing played yet: the player decides.
    Ready,
    /// In that many tenths of a second, and how much of the wait is over.
    Soon(i64, f32),
    Now,
    /// By that many tenths of a second.
    Late(i64),
}

impl Moment {
    fn new(progress: &Progress, now: i64) -> Self {
        let Some(Wait { from, until }) = progress.wait else {
            return Self::Ready;
        };
        let left = until - now;
        if progress.ongoing {
            Self::Now
        } else if left > 0 {
            let done = (now - from) as f32 / (until - from) as f32;
            Self::Soon((left + 99) / 100, done.clamp(0., 1.))
        } else if -left <= LATE_MS {
            Self::Now
        } else {
            Self::Late(-left / 100)
        }
    }
}

impl Scene {
    fn new(model: &Model, settings: &Settings, now: i64) -> Self {
        let rotation = settings.rotation.as_deref().and_then(training::by_id);
        let rotation = rotation.filter(|_| settings.overlay_training);
        Self {
            damage: Damage::new(model, now),
            training: rotation.and_then(|rotation| Training::new(model, rotation, now)),
        }
    }

    /// Whether it changes all the time.
    fn moving(&self) -> bool {
        self.training.is_some() || self.damage.as_ref().is_some_and(|d| d.live)
    }
}

impl Damage {
    fn new(model: &Model, now: i64) -> Option<Self> {
        let fight = model.combat.fights.back().filter(|f| !f.hits.is_empty())?;
        let live = !model.combat.over();
        if !live && now - fight.last_at()? > KEPT_MS {
            return None;
        }
        let seconds = fight.seconds();
        let mut team: Vec<Member> = Vec::new();
        for share in fight.shares() {
            if let Source::Avatar {
                avatar, team: true, ..
            } = share.source
            {
                // Entering a new area gives a character another entity.
                match team.iter_mut().find(|m| m.avatar == avatar) {
                    Some(member) => member.dps += share.damage / seconds,
                    None => team.push(Member {
                        avatar,
                        color: color(model, avatar),
                        dps: share.damage / seconds,
                    }),
                }
            }
        }
        for avatar in &fight.team {
            if !team.iter().any(|m| m.avatar == *avatar) {
                team.push(Member {
                    avatar: *avatar,
                    color: color(model, *avatar),
                    dps: 0.,
                });
            }
        }
        team.sort_by(|a, b| b.dps.total_cmp(&a.dps));
        Some(Self {
            live,
            seconds: seconds as i64,
            dps: fight.dps(),
            enemy: toughest(fight),
            team,
        })
    }
}

/// Of a character's element.
fn color(model: &Model, avatar: u64) -> Hsla {
    let mut characters = model.roster.characters.iter();
    let depot = characters.find(|c| c.avatar == avatar).map(|c| c.depot);
    let element = depot.and_then(gear::depot).and_then(|d| d.element());
    element.map_or(theme::secondary(), theme::element)
}

/// The boss rather than those around it.
fn toughest(fight: &Fight) -> Option<&'static str> {
    let enemies = fight.enemies.values().filter_map(|enemy| match enemy.kind {
        Kind::Monster(id) => Some((enemy.max_hp.unwrap_or(0.), gear::monster_icon(id)?)),
        _ => None,
    });
    let drawn = enemies.filter(|(_, icon)| has_image(&format!("monsters/{icon}")));
    drawn
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, icon)| icon)
}

impl Training {
    /// Nothing for another team than the rotation's, or once it is complete.
    fn new(model: &Model, rotation: &Rotation, now: i64) -> Option<Self> {
        let team = model.combat.team_avatars();
        if !rotation.is_for(&team) {
            return None;
        }
        let attempt = model.combat.attempt(now);
        let progress = Progress::new(rotation, attempt.as_deref(), Some(now));
        let step = progress.next.first()?.clone();
        let slot = |avatar| {
            let mut team = team.iter();
            team.position(|a| training::person(*a) == training::person(avatar))
        };
        let on_field = model.combat.on_field.and_then(slot);
        let switch = slot(step.avatar).filter(|slot| Some(*slot) != on_field);
        let before = progress.past.len().saturating_sub(SHOWN_BEFORE);
        let past = progress.past[before..].iter();
        Some(Self {
            past: past.map(|p| (p.expected.clone(), p.verdict)).collect(),
            moment: Moment::new(&progress, now),
            switch,
            next: progress.next[1..]
                .iter()
                .take(SHOWN_AFTER)
                .cloned()
                .collect(),
            now: step,
        })
    }
}

pub struct Overlay {
    engine: Arc<Engine>,
    stats: WeakEntity<Stats>,
    scene: Scene,
    keys: Keys,
    text: &'static Text,
}

/// Opens the overlay's window. It stays open from then on, and shows nothing
/// while the setting is off or the game is not in front.
pub fn open(engine: Arc<Engine>, stats: WeakEntity<Stats>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            size(px(FULL_SIZE.0), px(FULL_SIZE.1)),
        ))),
        titlebar: None,
        focus: false,
        // Windows shows it over the game, in `Follower`.
        show: !cfg!(windows),
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| Overlay::new(engine, stats, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(e) = opened.await {
            eprintln!("cannot open the overlay: {e:#}");
        }
    })
    .detach();
}

impl Overlay {
    #[cfg_attr(not(windows), expect(unused_variables))]
    fn new(
        engine: Arc<Engine>,
        stats: WeakEntity<Stats>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(windows)]
        let mut follower = system::Follower::new(window);
        cx.spawn(async move |this, cx| {
            let mut wanted = false;
            loop {
                // Between two updates, as `follow` requires.
                #[cfg(windows)]
                let (shown, keys) = follower.as_mut().map_or_else(Default::default, |f| {
                    let shown = f.follow(wanted);
                    (shown, if shown { f.keys() } else { Keys::default() })
                });
                #[cfg(not(windows))]
                let (shown, keys) = (wanted, Keys::default());
                let Ok((on, moving)) = this.update(cx, |this, cx| this.refresh(shown, keys, cx))
                else {
                    break;
                };
                wanted = on;
                let wait = if shown && moving {
                    REFRESH
                } else {
                    REFRESH_IDLE
                };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
        Self {
            engine,
            stats,
            scene: Scene::default(),
            keys: Keys::default(),
            text: Text::of(Settings::default().language),
        }
    }

    /// Tells whether the overlay is wanted, and whether it changes all the time.
    fn refresh(&mut self, shown: bool, keys: Keys, cx: &mut Context<Self>) -> (bool, bool) {
        let Some(stats) = self.stats.upgrade() else {
            return (false, false);
        };
        let settings = stats.read(cx).settings();
        let text = Text::of(settings.language);
        let wanted = settings.overlay;
        let scene = if shown {
            let model = self.engine.model();
            match model.status {
                Status::Playing | Status::Replay => {
                    Scene::new(&model, settings, Local::now().timestamp_millis())
                }
                _ => Scene::default(),
            }
        } else {
            Scene::default()
        };
        if scene != self.scene || keys != self.keys || !std::ptr::eq(text, self.text) {
            (self.scene, self.keys, self.text) = (scene, keys, text);
            cx.notify();
        }
        (wanted, self.scene.moving())
    }

    fn damage(&self, damage: &Damage, ui: Ui) -> impl IntoElement {
        let text = self.text;
        let most = damage.team.first().map_or(1., |m| m.dps.max(1.));
        let rows = damage.team.iter().map(|member| {
            h_flex()
                .h(ui.px(32.))
                .gap(ui.px(9.))
                .child(ui.face(member.avatar, 26.))
                .child(
                    div()
                        .flex_1()
                        .h(ui.px(5.))
                        .rounded_full()
                        .bg(rgba(0xffffff1f))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(member.color)
                                .w(relative((member.dps / most) as f32)),
                        ),
                )
                .child(
                    h_flex()
                        .w(ui.px(64.))
                        .justify_end()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text.number(member.dps)),
                )
        });
        let state = if damage.live {
            text.live
        } else {
            text.training_review
        };
        let clock = format!("{}:{:02}", damage.seconds / 60, damage.seconds % 60);
        let title = h_flex()
            .gap(ui.px(11.))
            .mb(ui.px(8.))
            .children(damage.enemy.map(|icon| ui.picture("monsters", icon, 46.)))
            .child(
                v_flex()
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap(ui.px(6.))
                            .child(
                                div()
                                    .text_size(ui.px(30.))
                                    .line_height(ui.px(34.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(text.number(damage.dps)),
                            )
                            .child(div().text_color(faint()).child(text.dps)),
                    )
                    .child(
                        div()
                            .text_size(ui.px(12.5))
                            .text_color(faint())
                            .child(format!("{state} · {clock}")),
                    ),
            );
        // Hides the game's chat button.
        panel(ui, 0.97)
            .flex_col()
            .items_stretch()
            .absolute()
            .left(ui.px(28.))
            .bottom(ui.px(20.))
            .w(ui.px(270.))
            .px(ui.px(15.))
            .py(ui.px(13.))
            .child(title)
            .children(rows)
    }

    fn training(&self, training: &Training, ui: Ui) -> impl IntoElement {
        // The same character's steps follow a single picture.
        let tiles = |steps: Vec<(&Step, Hsla)>| {
            let mut before = None;
            let tiles = steps.into_iter().map(move |(step, color)| {
                let new = before.replace(step.avatar) != Some(step.avatar);
                h_flex()
                    .flex_shrink_0()
                    .gap(ui.px(7.))
                    .when(new, |this| this.child(ui.face(step.avatar, 34.)))
                    .child(self.word(&step.word, 18., color, ui))
            });
            panel(ui, 0.8)
                .flex_shrink_0()
                .h(ui.px(60.))
                .px(ui.px(14.))
                .gap(ui.px(16.))
                .children(tiles.collect::<Vec<_>>())
        };
        let past: Vec<_> = training
            .past
            .iter()
            .map(|(step, verdict)| (step, theme::verdict(*verdict)))
            .collect();
        let next: Vec<_> = training.next.iter().map(|s| (s, theme::text())).collect();
        let side = || h_flex().flex_1().min_w_0();
        h_flex()
            .absolute()
            .left_0()
            .right_0()
            .bottom(ui.px(142.))
            .gap(ui.px(10.))
            .child(side().justify_end().when(!past.is_empty(), |this| {
                this.child(tiles(past).opacity(0.8))
            }))
            .child(self.now(training, ui))
            .child(side().when(!next.is_empty(), |this| this.child(tiles(next))))
    }

    fn now(&self, training: &Training, ui: Ui) -> impl IntoElement {
        let text = self.text;
        let seconds = |tenths: i64| text.seconds(tenths as f64 / 10.);
        let (color, label, done) = match training.moment {
            Moment::Ready => (theme::accent(), text.when_ready.to_owned(), 0.),
            Moment::Soon(left, done) => {
                let label = format!("{} {}", text.step_in, seconds(left));
                (theme::accent(), label, done)
            }
            Moment::Now => (theme::green(), text.now.to_owned(), 1.),
            Moment::Late(by) => {
                let label = format!("{} {}", text.step_late, seconds(by));
                (theme::yellow(), label, 1.)
            }
        };
        let switch = training.switch.and_then(|slot| self.keys.slots.get(slot));
        panel(ui, 0.8)
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .w(ui.px(236.))
            .h(ui.px(92.))
            .px(ui.px(14.))
            .pb(ui.px(6.))
            .gap(ui.px(13.))
            .border_color(color)
            .child(ui.face(training.now.avatar, 56.))
            .child(
                v_flex()
                    .gap(ui.px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(ui.px(18.))
                            // The accent is too dark for text over the game.
                            .text_color(color.blend(gpui_kit::white().opacity(0.25)))
                            .child(label),
                    )
                    .child(
                        h_flex()
                            .gap(ui.px(7.))
                            .children(switch.map(|key| key_cap(*key, 15., ui)))
                            .child(self.word(&training.now.word, 25., theme::text(), ui)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(ui.px(14.))
                    .right(ui.px(14.))
                    .bottom(ui.px(6.))
                    .h(ui.px(4.))
                    .rounded_full()
                    .bg(rgba(0xffffff1f))
                    .child(div().h_full().rounded_full().w(relative(done)).bg(color)),
            )
    }

    /// The key to press, or the attacks as they are written in rotations.
    fn word(&self, word: &str, height: f32, color: Hsla, ui: Ui) -> AnyElement {
        let key = match word.chars().last() {
            Some('E') => self.keys.skill,
            Some('Q') => self.keys.burst,
            _ => {
                return div()
                    .text_size(ui.px(height))
                    .line_height(ui.px(height * 1.45))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(word.to_owned())
                    .into_any_element();
            }
        };
        h_flex()
            .gap(ui.px(5.))
            .child(key_cap(key, height * 0.85, ui))
            .when(word.starts_with('h'), |this| {
                this.child(
                    div()
                        .text_size(ui.px(12.))
                        .text_color(faint())
                        .child(self.text.hold),
                )
            })
            .into_any_element()
    }
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Ui::new(window.viewport_size());
        div()
            .relative()
            .size_full()
            .font_family(cx.theme().font_family.clone())
            .text_color(theme::text())
            .text_size(ui.px(13.))
            .children(self.scene.damage.as_ref().map(|d| self.damage(d, ui)))
            .children(self.scene.training.as_ref().map(|t| self.training(t, ui)))
    }
}

/// Sizes that follow the game's window, as its own interface does.
#[derive(Clone, Copy)]
struct Ui {
    scale: f32,
}

impl Ui {
    fn new(window: Size<Pixels>) -> Self {
        let scale = (window.width / px(FULL_SIZE.0)).min(window.height / px(FULL_SIZE.1));
        Self {
            scale: scale.max(SMALLEST),
        }
    }

    fn px(self, size: f32) -> Pixels {
        px(size * self.scale)
    }

    fn face(self, avatar: u64, size: f32) -> impl IntoElement {
        self.picture("avatars", avatar, size)
    }

    fn picture(self, folder: &str, name: impl std::fmt::Display, size: f32) -> impl IntoElement {
        let size = self.px(size);
        div()
            .size(size)
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .bg(rgba(0xffffff18))
            .child(
                img(format!("images/{folder}/{name}.webp"))
                    .size(size)
                    .rounded_full(),
            )
    }
}

fn faint() -> Hsla {
    rgb(0xa3a8b1).into()
}

fn panel(ui: Ui, opacity: f32) -> Div {
    let background: Hsla = rgb(0x0c0d0e).into();
    h_flex()
        .rounded(ui.px(12.))
        .border_1()
        .border_color(rgba(0xffffff1c))
        .bg(background.opacity(opacity))
}

/// Drawn like the game's own.
fn key_cap(key: char, size: f32, ui: Ui) -> impl IntoElement {
    h_flex()
        .h(ui.px(size * 1.75))
        .min_w(ui.px(size * 1.75))
        .px(ui.px(size * 0.45))
        .flex_shrink_0()
        .justify_center()
        .rounded(ui.px(size * 0.33))
        .bg(rgb(0xf4f1ea))
        .text_color(rgb(0x3b4354))
        .text_size(ui.px(size))
        .line_height(ui.px(size * 1.2))
        .font_weight(FontWeight::BOLD)
        .child(key.to_string())
}

#[cfg(test)]
mod tests {
    // Not everything: `gpui_kit::test` would replace the usual `#[test]`.
    use super::{Moment, Progress, SMALLEST, Ui, Wait, px, size};

    fn moment(from: i64, until: i64, ongoing: bool, now: i64) -> Moment {
        let progress = Progress {
            wait: Some(Wait { from, until }),
            ongoing,
            ..Progress::default()
        };
        Moment::new(&progress, now)
    }

    #[test]
    fn counts_down_then_tells_the_delay() {
        assert_eq!(Moment::new(&Progress::default(), 0), Moment::Ready);
        assert_eq!(moment(1000, 3000, false, 1500), Moment::Soon(15, 0.25));
        assert_eq!(moment(1000, 3000, false, 3000), Moment::Now);
        // As lenient as the review of the fight.
        assert_eq!(moment(1000, 3000, false, 4000), Moment::Now);
        assert_eq!(moment(1000, 3000, false, 4200), Moment::Late(12));
        // Already playing it.
        assert_eq!(moment(1000, 3000, true, 6000), Moment::Now);
        // Played much too late: the next one was already due.
        assert_eq!(moment(1000, 1000, false, 1000), Moment::Now);
    }

    #[test]
    fn follows_the_size_of_the_window() {
        let scale = |w, h| Ui::new(size(px(w), px(h))).scale;
        assert_eq!(scale(1920., 1200.), 1.);
        assert_eq!(scale(3440., 1440.), 1440. / 1080.);
        assert_eq!(scale(800., 600.), SMALLEST);
    }
}
