//! What is drawn over the game: DPS, damage and team, and the next action of a rotation.
//! The player chooses where, see `layout`.

pub mod layout;
#[cfg(windows)]
mod system;

use std::sync::Arc;
use std::time::{Duration, Instant};

use aaru_core::combat::{Element as Affinity, Fight, Kind, Source};
use aaru_core::gear;
use aaru_core::training::{self, LATE_MS, Progress, Rotation, Session, Step, Verdict, Wait};
use chrono::Local;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::assets::{has_image, image};
use crate::engine::{Engine, Model, Status};
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;
use crate::view::Stats;
use crate::view::motion::smooth;

use layout::{Edge, Element as Part, Layout};

const REFRESH: Duration = Duration::from_millis(33);
/// While there is nothing to draw.
const REFRESH_IDLE: Duration = Duration::from_millis(200);
/// The game needs the graphics card more than the overlay does: no more than
/// about 60 to 80 frames per second, whatever the screen's rate. This is for any
/// window without the focus, as the overlay always is. GPUI's own limit there is
/// 30 frames per second, which shows.
pub const SHORTEST_FRAME: Duration = Duration::from_millis(12);
/// Lengths in seconds. The action to play never waits for the end of one.
const APPEAR: f32 = 0.22;
const DISAPPEAR: f32 = 0.25;
const NEW_STEP: f32 = 0.18;
/// A finished fight stays this long, in milliseconds.
const KEPT_MS: i64 = 15_000;
/// Window size for which the game draws its interface at full size.
pub const FULL_SIZE: (f32, f32) = (1920., 1080.);
/// Below this, nothing could be read.
const SMALLEST: f32 = 0.6;
/// Height of a character's row.
const ROW: f32 = 32.;
/// Lines of text above the rows, and the space under them.
const TITLE: [f32; 3] = [34., 20., 8.];
const DAMAGE_PADDING: f32 = 14.;
const DAMAGE_WIDTH: f32 = 330.;
/// The action to play.
const ACTION: [f32; 2] = [236., 92.];
/// Between that action and the steps around it.
const ACTION_GAP: f32 = 10.;
/// Room for the next steps on the right of the action. With less, they go
/// under it: what comes next must stay on display.
const NEXT_ROOM: f32 = 480.;
const TILES_HEIGHT: f32 = 60.;
const TILES_PADDING: f32 = 15.;
const TILES_GAP: f32 = 16.;
const FACE: f32 = 34.;
const FACE_GAP: f32 = 7.;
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
    total: f64,
    /// Icon of the toughest enemy.
    enemy: Option<&'static str>,
    team: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq)]
struct Member {
    avatar: u64,
    color: Hsla,
    dps: f64,
    damage: f64,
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
    fn new(model: &Model, session: Option<&Session>, now: i64) -> Self {
        Self {
            damage: Damage::new(model, now),
            training: session.and_then(|session| Training::new(model, session, now)),
        }
    }

    /// Whether it changes all the time.
    fn moving(&self) -> bool {
        self.training.is_some() || self.damage.as_ref().is_some_and(|d| d.live)
    }
}

impl Damage {
    fn size(&self) -> [f32; 2] {
        let rows = ROW * self.team.len() as f32;
        let height = DAMAGE_PADDING * 2. + TITLE.iter().sum::<f32>() + rows;
        [DAMAGE_WIDTH, height]
    }

    fn new(model: &Model, now: i64) -> Option<Self> {
        let fight = model.combat.fights.back().filter(|f| !f.hits.is_empty())?;
        let live = !model.combat.over();
        if !live && now - fight.last_at()? > KEPT_MS {
            return None;
        }
        let tally = fight.tally(model.count);
        let seconds = tally.seconds();
        let mut team: Vec<Member> = Vec::new();
        for share in tally.shares() {
            if let Source::Avatar {
                avatar, team: true, ..
            } = share.source
            {
                // Entering a new area gives a character another entity.
                match team.iter_mut().find(|m| m.avatar == avatar) {
                    Some(member) => {
                        member.dps += share.damage / seconds;
                        member.damage += share.damage;
                    }
                    None => team.push(Member {
                        avatar,
                        color: color(model, avatar),
                        dps: share.damage / seconds,
                        damage: share.damage,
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
                    damage: 0.,
                });
            }
        }
        team.sort_by(|a, b| b.dps.total_cmp(&a.dps));
        Some(Self {
            live,
            seconds: seconds as i64,
            dps: tally.dps(),
            total: tally.total(),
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

/// A character's bar on display, on its way to where it should be.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    avatar: u64,
    /// Row, from the top.
    row: f32,
    /// Length, from 0 to 1.
    length: f32,
}

#[derive(Default)]
struct Bars {
    shown: Vec<Bar>,
    /// Last time they moved. `None`: they are in place.
    moved: Option<Instant>,
}

impl Bars {
    fn update(&mut self, team: &[Member], animated: bool) {
        let step = self
            .moved
            .map_or(1. / 60., |at| at.elapsed().as_secs_f32().min(0.1));
        let share = if animated {
            1. - (-step * 14.).exp()
        } else {
            1.
        };
        self.moved = (!self.approach(team, share)).then(Instant::now);
    }

    /// Goes this share of the way. True once in place.
    fn approach(&mut self, team: &[Member], share: f32) -> bool {
        let most = team.first().map_or(1., |m| m.dps.max(1.));
        let mut settled = true;
        let bars = team.iter().enumerate().map(|(i, member)| {
            let target = Bar {
                avatar: member.avatar,
                row: i as f32,
                length: (member.dps / most) as f32,
            };
            let known = self.shown.iter().find(|b| b.avatar == member.avatar);
            let from = known.copied().unwrap_or(Bar {
                length: 0.,
                ..target
            });
            let bar = Bar {
                row: from.row + (target.row - from.row) * share,
                length: from.length + (target.length - from.length) * share,
                ..target
            };
            // Less than half a pixel.
            if (bar.row - target.row).abs() < 0.015 && (bar.length - target.length).abs() < 0.003 {
                target
            } else {
                settled = false;
                bar
            }
        });
        self.shown = bars.collect();
        settled
    }
}

/// When things appeared or left. `None`: long ago.
#[derive(Default)]
struct Motion {
    damage: Option<Instant>,
    /// The finished fight that is fading out.
    gone: Option<(Damage, Instant)>,
    training: Option<Instant>,
    /// Another action to play.
    step: Option<Instant>,
    bars: Bars,
}

impl Motion {
    fn change(&mut self, before: &Scene, after: &Scene) {
        let now = Instant::now();
        match (&before.damage, &after.damage) {
            (None, Some(_)) => {
                self.damage = Some(now);
                self.gone = None;
                self.bars = Bars::default();
            }
            (Some(damage), None) => self.gone = Some((damage.clone(), now)),
            _ => {}
        }
        match (&before.training, &after.training) {
            (None, Some(_)) => self.training = Some(now),
            (Some(a), Some(b)) if (&a.now, &a.next) != (&b.now, &b.next) => self.step = Some(now),
            _ => {}
        }
    }

    /// Forgets what is over. True as long as something moves.
    fn settle(&mut self) -> bool {
        let over = |at: Instant, length| at.elapsed().as_secs_f32() >= length;
        self.damage.take_if(|at| over(*at, APPEAR));
        self.gone.take_if(|(_, at)| over(*at, DISAPPEAR));
        self.training.take_if(|at| over(*at, APPEAR));
        self.step.take_if(|at| over(*at, NEW_STEP));
        self.damage.is_some()
            || self.gone.is_some()
            || self.training.is_some()
            || self.step.is_some()
            || self.bars.moved.is_some()
    }
}

/// Progress from 0 to 1.
fn progress(since: Option<Instant>, length: f32) -> f32 {
    since.map_or(1., |at| smooth(at.elapsed().as_secs_f32(), (0., length)))
}

impl Training {
    /// Nothing for another team than the rotation's, or once it is complete.
    fn new(model: &Model, session: &Session, now: i64) -> Option<Self> {
        let rotation = session.rotation;
        let team = model.combat.team_avatars();
        if !rotation.is_for(&team) {
            return None;
        }
        let attempt = session.attempt(&model.combat, now);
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
    layout: Layout,
    animated: bool,
    motion: Motion,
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
        inactive_frame_interval: Some(SHORTEST_FRAME),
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
            layout: Layout::default(),
            animated: true,
            motion: Motion::default(),
        }
    }

    /// Tells whether the overlay is wanted, and whether it changes all the time.
    fn refresh(&mut self, shown: bool, keys: Keys, cx: &mut Context<Self>) -> (bool, bool) {
        let Some(stats) = self.stats.upgrade() else {
            return (false, false);
        };
        let stats = stats.read(cx);
        let settings = stats.settings();
        let session = stats.session().filter(|_| settings.overlay_training);
        let text = Text::of(settings.language);
        let wanted = settings.overlay;
        let layout = settings.overlay_layout;
        self.animated = settings.animations;
        let scene = if shown {
            let model = self.engine.model();
            match model.status {
                Status::Playing | Status::Replay => {
                    Scene::new(&model, session, Local::now().timestamp_millis())
                }
                _ => Scene::default(),
            }
        } else {
            Scene::default()
        };
        if !shown || !self.animated {
            // Out of sight: gone at once.
            self.motion = Motion::default();
        } else if scene != self.scene {
            self.motion.change(&self.scene, &scene);
        }
        if scene != self.scene
            || keys != self.keys
            || layout != self.layout
            || !std::ptr::eq(text, self.text)
        {
            (self.scene, self.keys, self.text) = (scene, keys, text);
            self.layout = layout;
            cx.notify();
        }
        (wanted, self.scene.moving())
    }
}

/// How to draw a scene, over the game or in the settings.
struct Drawing<'a> {
    text: &'static Text,
    keys: Keys,
    motion: &'a Motion,
    layout: Layout,
    ui: Ui,
    screen: [f32; 2],
}

impl Drawing<'_> {
    /// `shown`: how much of it has come into place, from 0 to 1.
    fn damage(&self, damage: &Damage, shown: f32) -> Div {
        let (text, ui) = (self.text, self.ui);
        let place = self.layout.damage;
        let [left, top] = place.position(damage.size(), self.screen);
        // Comes from the edge it is attached to.
        let away = (1. - shown) * 24.;
        let left = match place.x.from {
            Edge::Start => left - away,
            Edge::Middle => left,
            Edge::End => left + away,
        };
        let rows = damage.team.iter().enumerate().map(|(i, member)| {
            let mut bars = self.motion.bars.shown.iter();
            let bar = bars.find(|b| b.avatar == member.avatar);
            let (row, length) = bar.map_or((i as f32, 0.), |b| (b.row, b.length));
            h_flex()
                .absolute()
                .top(ui.px(row * ROW))
                .left_0()
                .right_0()
                .h(ui.px(ROW))
                // Overtaken: the one going up stays readable where they cross.
                .when(row < i as f32 - 0.1, |this| this.opacity(0.25))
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
                                .w(relative(length)),
                        ),
                )
                .child(
                    h_flex()
                        .w(ui.px(64.))
                        .justify_end()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text.number(member.dps)),
                )
                .child(
                    h_flex()
                        .w(ui.px(48.))
                        .justify_end()
                        .text_color(faint())
                        .child(text.brief(member.damage)),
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
            .mb(ui.px(TITLE[2]))
            .h(ui.px(TITLE[0] + TITLE[1]))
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
                                    .line_height(ui.px(TITLE[0]))
                                    .font_weight(FontWeight::BOLD)
                                    .child(text.number(damage.dps)),
                            )
                            .child(div().text_color(faint()).child(text.dps)),
                    )
                    .child(
                        div()
                            .text_size(ui.px(12.5))
                            .line_height(ui.px(TITLE[1]))
                            .text_color(faint())
                            .child(format!("{state} · {clock}")),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .items_end()
                    .child(
                        div()
                            .text_size(ui.px(18.))
                            .line_height(ui.px(TITLE[0]))
                            .font_weight(FontWeight::SEMIBOLD)
                            // In full, no room is left beside a large DPS.
                            .child(text.brief(damage.total)),
                    )
                    .child(
                        div()
                            .text_size(ui.px(12.5))
                            .line_height(ui.px(TITLE[1]))
                            .text_color(faint())
                            .child(text.damage),
                    ),
            );
        // By default, hides the game's chat button.
        panel(ui, 0.97)
            .flex_col()
            .items_stretch()
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .opacity(shown)
            .w(ui.px(DAMAGE_WIDTH))
            .h(ui.px(damage.size()[1]))
            .px(ui.px(15.))
            // The border is part of it.
            .pt(ui.px(DAMAGE_PADDING) - px(1.))
            .child(title)
            .child(
                div()
                    .relative()
                    .h(ui.px(ROW * damage.team.len() as f32))
                    .children(rows),
            )
    }

    fn training(&self, training: &Training) -> Div {
        let ui = self.ui;
        let [left, top] = self.layout.action.position(ACTION, self.screen);
        let right = left + ACTION[0];
        let mut past: Vec<_> = training
            .past
            .iter()
            .map(|(step, verdict)| (step, theme::verdict(*verdict)))
            .collect();
        let next: Vec<_> = training.next.iter().map(|s| (s, theme::text())).collect();
        // Near the left edge, only the last ones, which fit.
        while !past.is_empty() && self.width(&past) > left - ACTION_GAP {
            past.remove(0);
        }
        // The rotation moves on to the left. Only what surrounds the action to
        // play fades in: that one can be read at once.
        let step = progress(self.motion.step, NEW_STEP);
        let shown = progress(self.motion.training, APPEAR);
        let slide = (1. - step) * 26.;
        let side = |top: f32, height: f32| {
            h_flex()
                .absolute()
                .top(ui.px(top))
                .h(ui.px(height))
                .opacity(shown)
        };
        let beside = || side(0., ACTION[1]);
        div()
            .absolute()
            .left_0()
            .top(ui.px(top + (1. - shown) * 12.))
            .w(ui.px(self.screen[0]))
            .h(ui.px(ACTION[1]))
            .when(!past.is_empty(), |this| {
                let gap = self.screen[0] - left + ACTION_GAP - slide;
                let past = self.tiles(past).opacity(0.8);
                this.child(beside().right(ui.px(gap)).child(past))
            })
            .when(!next.is_empty(), |this| {
                let next = self.tiles(next);
                if self.screen[0] - right >= NEXT_ROOM {
                    let gap = right + ACTION_GAP + slide;
                    return this.child(beside().left(ui.px(gap)).child(next));
                }
                let under = ACTION[1] + ACTION_GAP;
                let fits = top + under + TILES_HEIGHT <= self.screen[1];
                let top = if fits {
                    under
                } else {
                    -ACTION_GAP - TILES_HEIGHT
                };
                let gap = self.screen[0] - right - slide;
                this.child(side(top, TILES_HEIGHT).right(ui.px(gap)).child(next))
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(ui.px(left))
                    .child(self.now(training)),
            )
    }

    /// The same character's steps follow a single picture.
    fn tiles(&self, steps: Vec<(&Step, Hsla)>) -> Div {
        let ui = self.ui;
        let mut before = None;
        let tiles = steps.into_iter().map(|(step, color)| {
            let new = before.replace(step.avatar) != Some(step.avatar);
            h_flex()
                .flex_shrink_0()
                .gap(ui.px(FACE_GAP))
                .when(new, |this| this.child(ui.face(step.avatar, FACE)))
                .child(self.word(&step.word, 18., color))
        });
        let tiles: Vec<_> = tiles.collect();
        panel(ui, 0.8)
            .flex_shrink_0()
            .h(ui.px(TILES_HEIGHT))
            .px(ui.px(TILES_PADDING))
            .gap(ui.px(TILES_GAP))
            .children(tiles)
    }

    /// Of `tiles`, about: slightly more than drawn.
    fn width(&self, steps: &[(&Step, Hsla)]) -> f32 {
        let mut before = None;
        let widths = steps.iter().map(|(step, _)| {
            let new = before.replace(step.avatar) != Some(step.avatar);
            let face = if new { FACE + FACE_GAP } else { 0. };
            let hold = if step.word.starts_with('h') { 60. } else { 0. };
            let word = 13. * step.word.chars().count() as f32;
            face + word.max(28.) + hold
        });
        let gaps = TILES_GAP * steps.len().saturating_sub(1) as f32;
        widths.sum::<f32>() + gaps + TILES_PADDING * 2.
    }

    fn now(&self, training: &Training) -> impl IntoElement {
        let (text, ui) = (self.text, self.ui);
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
        // A flash of light tells that the action has changed.
        let flash = 1. - progress(self.motion.step, NEW_STEP);
        panel(ui, 0.8)
            .when(flash > 0., |this| {
                let background: Hsla = rgb(0x0c0d0e).into();
                this.bg(background.blend(color.opacity(0.3 * flash)).opacity(0.8))
            })
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .w(ui.px(ACTION[0]))
            .h(ui.px(ACTION[1]))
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
                            .child(self.word(&training.now.word, 25., theme::text())),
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
    fn word(&self, word: &str, height: f32, color: Hsla) -> AnyElement {
        let ui = self.ui;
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
        if let Some(damage) = &self.scene.damage {
            self.motion.bars.update(&damage.team, self.animated);
        } else {
            self.motion.bars.moved = None;
        }
        if self.motion.settle() {
            window.request_animation_frame();
        }
        let viewport = window.viewport_size();
        let drawing = Drawing {
            text: self.text,
            keys: self.keys,
            motion: &self.motion,
            layout: self.layout,
            ui,
            screen: [viewport.width, viewport.height].map(|l| l / ui.px(1.)),
        };
        let shown = progress(self.motion.damage, APPEAR);
        let damage = self.scene.damage.as_ref();
        let damage = damage.map(|d| drawing.damage(d, shown));
        let gone = self.motion.gone.as_ref();
        let gone = gone.map(|(d, at)| {
            let left = progress(Some(*at), DISAPPEAR);
            // Fades where it is.
            drawing.damage(d, 1.).opacity(1. - left)
        });
        let training = self.scene.training.as_ref();
        div()
            .relative()
            .size_full()
            .font_family(cx.theme().font_family.clone())
            .text_color(theme::text())
            .text_size(ui.px(13.))
            .children(damage.or(gone))
            .children(training.map(|t| drawing.training(t)))
    }
}

/// Length of the made-up fight, in seconds.
const DEMO_SECONDS: i64 = 29;
/// Team of the made-up fight: avatar, element and DPS.
pub const DEMO: [(u64, Affinity, f64); 4] = [
    (10000106, Affinity::Pyro, 61_200.),
    (10000107, Affinity::Cryo, 14_900.),
    (10000103, Affinity::Geo, 11_800.),
    (10000032, Affinity::Pyro, 8_500.),
];

/// The overlay as the settings show it, on a small screen.
pub struct Preview {
    text: &'static Text,
    damage: Damage,
    training: Option<Training>,
    motion: Motion,
}

impl Preview {
    /// Made-up numbers, for the current team and the rotation chosen.
    pub fn new(model: &Model, settings: &Settings) -> Self {
        let rotation = settings.rotation.as_deref().and_then(training::by_id);
        let rotation = rotation.or_else(|| training::all().first());
        let mut team = model.combat.team_avatars();
        if team.is_empty() {
            team = match rotation {
                Some(rotation) => rotation.team.clone(),
                None => DEMO.map(|(avatar, ..)| avatar).to_vec(),
            };
        }
        let team = team.iter().zip([61_200., 14_900., 11_800., 8_500.]);
        let team: Vec<_> = team
            .map(|(avatar, dps)| Member {
                avatar: *avatar,
                color: color(model, *avatar),
                dps,
                damage: dps * DEMO_SECONDS as f64,
            })
            .collect();
        let mut motion = Motion::default();
        motion.bars.approach(&team, 1.);
        let steps = rotation.map(Rotation::steps).unwrap_or_default();
        let mut steps = steps.into_iter();
        let past: Vec<_> = steps.by_ref().take(SHOWN_BEFORE).collect();
        let now = steps.next().filter(|_| settings.overlay_training);
        Self {
            text: Text::of(settings.language),
            damage: Damage {
                live: true,
                seconds: DEMO_SECONDS,
                dps: team.iter().map(|m| m.dps).sum(),
                total: team.iter().map(|m| m.damage).sum(),
                enemy: model.combat.fights.back().and_then(toughest),
                team,
            },
            training: now.map(|now| Training {
                past: past.into_iter().map(|s| (s, Verdict::Good)).collect(),
                now,
                moment: Moment::Soon(8, 0.6),
                switch: None,
                next: steps.take(SHOWN_AFTER).collect(),
            }),
            motion,
        }
    }

    /// A made-up fight that goes on, for someone who has not played yet.
    pub fn fighting(text: &'static Text, time: f32) -> Self {
        let team = |time: f32| {
            let members = DEMO.into_iter().enumerate();
            let members = members.map(|(i, (avatar, element, dps))| {
                let dps = dps * f64::from(1. + 0.09 * (time * 1.3 + i as f32 * 2.).sin());
                Member {
                    avatar,
                    color: theme::element(element),
                    dps,
                    damage: dps * (DEMO_SECONDS as f64 + f64::from(time)),
                }
            });
            members.collect::<Vec<_>>()
        };
        // The bars slide, but the numbers have to be readable.
        let mut motion = Motion::default();
        motion.bars.approach(&team(time), 1.);
        let team = team((time * 3.).floor() / 3.);
        Self {
            text,
            damage: Damage {
                live: true,
                seconds: DEMO_SECONDS + time as i64,
                dps: team.iter().map(|m| m.dps).sum(),
                total: team.iter().map(|m| m.damage).sum(),
                enemy: None,
                team,
            },
            training: None,
            motion,
        }
    }

    /// Its size, if it is on display.
    pub fn size(&self, part: Part) -> Option<[f32; 2]> {
        match part {
            Part::Damage => Some(self.damage.size()),
            Part::Action => self.training.is_some().then_some(ACTION),
        }
    }

    /// `scale`: of a screen of `FULL_SIZE`.
    pub fn draw(&self, layout: Layout, scale: f32) -> Div {
        let ui = Ui { scale };
        let drawing = Drawing {
            text: self.text,
            keys: Keys::default(),
            motion: &self.motion,
            layout,
            ui,
            screen: FULL_SIZE.into(),
        };
        let training = self.training.as_ref();
        div()
            .absolute()
            .inset_0()
            .text_color(theme::text())
            .text_size(ui.px(13.))
            .child(drawing.damage(&self.damage, 1.))
            .children(training.map(|t| drawing.training(t)))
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
            .child(img(image(folder, name)).size(size).rounded_full())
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
    use super::{Bars, Member, Moment, Progress, SMALLEST, Ui, Wait, px, size, theme};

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
    fn bars_grow_and_change_places() {
        let member = |avatar, dps| Member {
            avatar,
            color: theme::text(),
            dps,
            damage: dps,
        };
        let mut bars = Bars::default();
        assert!(!bars.approach(&[member(1, 100.), member(2, 50.)], 0.5));
        assert_eq!((bars.shown[0].row, bars.shown[0].length), (0., 0.5));
        assert!(bars.approach(&[member(1, 100.), member(2, 50.)], 1.));
        // The second one takes the lead: halfway, both are between the rows.
        let team = [member(2, 200.), member(1, 100.)];
        assert!(!bars.approach(&team, 0.5));
        assert_eq!((bars.shown[0].row, bars.shown[0].length), (0.5, 0.75));
        assert_eq!((bars.shown[1].row, bars.shown[1].length), (0.5, 0.75));
        while !bars.approach(&team, 0.3) {}
        assert_eq!((bars.shown[1].row, bars.shown[1].length), (1., 0.5));
    }

    #[test]
    fn follows_the_size_of_the_window() {
        let scale = |w, h| Ui::new(size(px(w), px(h))).scale;
        assert_eq!(scale(1920., 1200.), 1.);
        assert_eq!(scale(3440., 1440.), 1440. / 1080.);
        assert_eq!(scale(800., 600.), SMALLEST);
    }
}
