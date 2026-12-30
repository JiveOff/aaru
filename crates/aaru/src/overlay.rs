//! What is drawn over the game: DPS, damage and team, the last actions played, and the
//! next action of a rotation.
//! The player chooses where, see `layout`.

pub mod buffs;
mod guide;
mod land;
pub mod layout;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod nearby;
mod node;
mod pity;
#[cfg(windows)]
mod system;
pub mod web;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
pub use linux::{application, open};

use std::sync::Arc;
use std::time::{Duration, Instant};

use aaru_core::account::gear;
use aaru_core::combat::training::{
    self, LATE_MS, Progress, Rotation, Session, Step, Verdict, Wait,
};
use aaru_core::combat::{Element as Affinity, Fight, Kind, Source};
use aaru_core::export::gcsim::{self, Stay};
use aaru_core::map::world::Player;
use aaru_core::names::Names;
use chrono::Local;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::assets::has_image;
use crate::engine::{Engine, Model, Status};
use crate::glide::Glide;
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;
use crate::view::Stats;
use crate::view::motion::{glide, smooth};

use buffs::{Buffs, Ring};
use guide::Lead;
use layout::{Edge, Element as Part, Layout, Place, Scene};
use nearby::{Chests, Nearby, Shape};
use node::{Child, Node, div, h_flex, v_flex};
use pity::Pity;

/// Elsewhere, it is drawn in checking builds, over nothing.
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux", feature = "driver"));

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
/// The chests and the guide, from their place to the one they have in fights.
const CROSS: f32 = 0.45;
/// Pace of the radar's zoom: most of it takes about half a second.
const ZOOM: f32 = 5.;
/// The mouse's pointer over the game counts after this long.
const POINTER: Duration = Duration::from_millis(700);
/// A finished fight stays this long after its last hit, and its last actions less, in
/// milliseconds: Antoine found 15 s too long.
const KEPT_MS: i64 = 6_000;
const LOG_KEPT_MS: i64 = 2_000;
/// Window size for which the game draws its interface at full size.
pub const FULL_SIZE: (f32, f32) = (1920., 1080.);
/// Below this, nothing could be read.
const SMALLEST: f32 = 0.6;
/// All of the overlay's window, for `Overlay::area`.
const WHOLE: [f32; 4] = [0., 0., 1., 1.];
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
/// Room for the last actions, which rarely fill it.
const LOG: [f32; 2] = [700., 62.];
const LOG_PADDING: f32 = 6.;
const LOG_FACE: f32 = 36.;
const LOG_TURNS: usize = 4;
const TURN_PADDING: f32 = 13.;
const TURN_GAP: f32 = 9.;
const WORD_GAP: f32 = 7.;
/// Stands for the start of a turn too long to be shown whole.
const CUT: &str = "…";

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
struct Display {
    damage: Option<Damage>,
    log: Option<Log>,
    buffs: Option<Buffs>,
    training: Option<Training>,
    nearby: Option<Nearby>,
    lead: Option<Lead>,
    pity: Option<Pity>,
    /// The chests or the guide are there during a fight, where they have another place.
    in_fight: bool,
}

/// The last actions, oldest first.
#[derive(Clone, Debug, PartialEq)]
struct Log {
    turns: Vec<Played>,
}

#[derive(Clone, Debug, PartialEq)]
struct Played {
    avatar: u64,
    name: String,
    color: Hsla,
    words: Vec<String>,
    /// Turns played before this one: tells a new one from the others.
    index: usize,
    /// Still on the field.
    current: bool,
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

impl Display {
    /// `log`: to show the last actions too, with the walk cancels or not.
    fn new(
        model: &Model,
        session: Option<&Session>,
        log: Option<(&Names, bool)>,
        now: i64,
    ) -> Self {
        Self {
            damage: Damage::new(model, now),
            log: log.and_then(|(names, walks)| Log::new(model, names, walks, now)),
            buffs: None,
            pity: None,
            training: session.and_then(|session| Training::new(model, session, now)),
            nearby: None,
            lead: None,
            in_fight: false,
        }
    }

    fn with(self, nearby: Option<Nearby>, lead: Option<Lead>) -> Self {
        Self {
            nearby,
            lead,
            ..self
        }
    }

    /// Where its elements go. The buffs make room for the next action.
    fn arranged(&self, layout: Layout) -> Layout {
        let mut layout = match self.training {
            Some(_) => layout.above_action(),
            None => layout,
        };
        if self.in_fight {
            layout.radar = layout.place(Part::FightRadar);
        }
        layout
    }

    fn player(&self) -> Option<Player> {
        let lead = self.lead.as_ref().and_then(|lead| lead.player);
        lead.or(self.nearby.as_ref().map(|nearby| nearby.player))
    }

    /// The chests or the guide.
    fn has_radar(&self) -> bool {
        self.nearby.is_some() || self.lead.is_some()
    }

    /// Whether it changes all the time.
    fn moving(&self) -> bool {
        self.training.is_some()
            || self.buffs.is_some()
            || self.damage.as_ref().is_some_and(|d| d.live)
    }
}

/// Not before the first fight either, which nothing says is over.
fn fighting(model: &Model) -> bool {
    !model.combat.fights.is_empty() && !model.combat.over()
}

/// The fight on display, and whether it goes on.
fn shown_fight(model: &Model, now: i64, kept_ms: i64) -> Option<(&Fight, bool)> {
    let fight = model.combat.fights.back().filter(|f| !f.hits.is_empty())?;
    let live = !model.combat.over();
    let kept = live || now - fight.last_at()? <= kept_ms;
    kept.then_some((fight, live))
}

impl Log {
    fn new(model: &Model, names: &Names, walks: bool, now: i64) -> Option<Self> {
        let (fight, live) = shown_fight(model, now, LOG_KEPT_MS)?;
        // Also who did nothing, as when only passing a buff on.
        let turns = gcsim::stays_so_far(fight, walks, now);
        let on_field = model.combat.on_field.filter(|_| live);
        let last = turns.len().checked_sub(1)?;
        let turns = turns
            .into_iter()
            .enumerate()
            .skip((last + 1).saturating_sub(LOG_TURNS));
        let turns = turns.map(|(index, Stay { avatar, words, .. })| Played {
            avatar,
            name: names.avatar(avatar),
            color: color(model, avatar),
            words,
            index,
            current: index == last && on_field == Some(avatar),
        });
        Some(Self::fitting(turns.collect()))
    }

    /// The most recent ones that fit.
    fn fitting(mut turns: Vec<Played>) -> Self {
        let room = LOG[0] - LOG_PADDING * 2. - 2.;
        while turns.len() > 1 && turns.iter().map(Played::width).sum::<f32>() > room {
            turns.remove(0);
        }
        if let [turn] = &mut turns[..] {
            while turn.width() > room && turn.words.len() > 2 {
                let cut = usize::from(turn.words[0] == CUT);
                turn.words.drain(..=cut);
                turn.words.insert(0, CUT.into());
            }
        }
        Self { turns }
    }

    fn width(&self) -> f32 {
        self.turns.iter().map(Played::width).sum::<f32>() + LOG_PADDING * 2. + 2.
    }

    fn newest(&self) -> Option<usize> {
        self.turns.last().map(|turn| turn.index)
    }
}

impl Played {
    /// About: slightly more than drawn.
    fn width(&self) -> f32 {
        let words = self.words.iter().map(|word| {
            let letters = word.chars().count() as f32;
            if button(word).is_some() {
                letters * 11. + 17.
            } else {
                letters * 13.
            }
        });
        let gaps = WORD_GAP * self.words.len().saturating_sub(1) as f32;
        let name = self.name.chars().count() as f32 * 8.;
        let text = (words.sum::<f32>() + gaps).max(name);
        TURN_PADDING * 2. + LOG_FACE + TURN_GAP + text
    }
}

/// A talent, set apart from the attacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Talent {
    Skill { held: bool },
    Burst,
}

fn button(word: &str) -> Option<Talent> {
    match word.chars().last()? {
        'E' => Some(Talent::Skill {
            held: word.ends_with("hE"),
        }),
        'Q' => Some(Talent::Burst),
        _ => None,
    }
}

impl Damage {
    fn size(&self) -> [f32; 2] {
        let rows = ROW * self.team.len() as f32;
        let height = DAMAGE_PADDING * 2. + TITLE.iter().sum::<f32>() + rows;
        [DAMAGE_WIDTH, height]
    }

    fn new(model: &Model, now: i64) -> Option<Self> {
        let (fight, live) = shown_fight(model, now, KEPT_MS)?;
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

/// Of a character's element, also for one that is not in the account.
fn color(model: &Model, avatar: u64) -> Hsla {
    let element = model.roster.element(avatar);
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
    damage: Fade<Damage>,
    log: Fade<Log>,
    buffs: Fade<Buffs>,
    pity: Fade<Pity>,
    /// The counts before, while they roll to the new ones.
    rolled: Option<(Pity, Instant)>,
    /// A lucky wish, see `Pity::lucky`.
    gamba: Option<Instant>,
    /// It leaves when nothing is left to take, or when a fight begins.
    nearby: Fade<Nearby>,
    /// These two leave at once.
    training: Fade<Training>,
    lead: Fade<Lead>,
    /// These two have another place in fights.
    crossing: Option<Crossing>,
    /// Another character's turn.
    turn: Option<Instant>,
    /// Another action to play.
    step: Option<Instant>,
    bars: Bars,
}

/// The chests and the guide, between their two places.
#[derive(Clone, Copy)]
struct Crossing {
    /// Where they were when it began: 0 at their usual place, 1 at the one of fights.
    from: f32,
    at: Instant,
}

/// An element that comes and goes.
struct Fade<T> {
    came: Option<Instant>,
    /// What it showed last, and when it left.
    gone: Option<(T, Instant)>,
}

impl<T> Default for Fade<T> {
    fn default() -> Self {
        Self {
            came: None,
            gone: None,
        }
    }
}

impl<T: Clone> Fade<T> {
    /// True if it has just come.
    fn change(&mut self, before: Option<&T>, after: Option<&T>, now: Instant) -> bool {
        match (before, after) {
            (None, Some(_)) => {
                *self = Self {
                    came: Some(now),
                    gone: None,
                };
                true
            }
            (Some(gone), None) => {
                self.gone = Some((gone.clone(), now));
                false
            }
            _ => false,
        }
    }

    /// Forgets what is over. True as long as it moves.
    fn settle(&mut self) -> bool {
        let over = |at: Instant, length| at.elapsed().as_secs_f32() >= length;
        self.came.take_if(|at| over(*at, APPEAR));
        self.gone.take_if(|(_, at)| over(*at, DISAPPEAR));
        self.came.is_some() || self.gone.is_some()
    }

    /// How much of it has come into place, from 0 to 1.
    fn shown(&self) -> f32 {
        progress(self.came, APPEAR)
    }

    /// What is on display, or was until now.
    fn last<'a>(&'a self, item: Option<&'a T>) -> Option<&'a T> {
        item.or(self.gone.as_ref().map(|(gone, _)| gone))
    }

    /// `draw` is given how much of it has come into place. What left fades where it was.
    fn draw(&self, item: Option<&T>, draw: impl Fn(&T, f32) -> Node) -> Option<Node> {
        match (item, &self.gone) {
            (Some(item), _) => Some(draw(item, self.shown())),
            (None, Some((gone, at))) => {
                let left = 1. - progress(Some(*at), DISAPPEAR);
                Some(draw(gone, 1.).opacity(left))
            }
            (None, None) => None,
        }
    }
}

impl Motion {
    fn change(&mut self, before: &Display, after: &Display) {
        let now = Instant::now();
        let (b, a) = (before, after);
        if self
            .damage
            .change(b.damage.as_ref(), a.damage.as_ref(), now)
        {
            self.bars = Bars::default();
        }
        self.log.change(b.log.as_ref(), a.log.as_ref(), now);
        self.buffs.change(b.buffs.as_ref(), a.buffs.as_ref(), now);
        self.pity.change(b.pity.as_ref(), a.pity.as_ref(), now);
        if let (Some(a), Some(b)) = (&before.pity, &after.pity)
            && a != b
        {
            let lucky = b.lucky.is_some() && a.lucky != b.lucky;
            if lucky {
                self.gamba = Some(now);
            }
            // Out of sight under the emote, the counts wait until it goes.
            let wait = if lucky { pity::GAMBA_HIDES } else { 0. };
            self.rolled = Some((a.clone(), now + Duration::from_secs_f32(wait)));
        }
        self.nearby
            .change(b.nearby.as_ref(), a.nearby.as_ref(), now);
        self.training
            .change(b.training.as_ref(), a.training.as_ref(), now);
        self.lead.change(b.lead.as_ref(), a.lead.as_ref(), now);
        self.training.gone = None;
        self.lead.gone = None;
        if let (Some(a), Some(b)) = (&before.log, &after.log)
            && a.newest() < b.newest()
        {
            self.turn = Some(now);
        }
        if let (Some(a), Some(b)) = (&before.training, &after.training)
            && (&a.now, &a.next) != (&b.now, &b.next)
        {
            self.step = Some(now);
        }
    }

    /// Where the chests and the guide are between their two places, as in `Crossing`.
    fn crossed(&self, in_fight: bool) -> f32 {
        let to = f32::from(u8::from(in_fight));
        self.crossing.map_or(to, |Crossing { from, at }| {
            from + (to - from) * glide(at.elapsed().as_secs_f32() / CROSS)
        })
    }

    /// Forgets what is over. True as long as something moves.
    fn settle(&mut self) -> bool {
        self.crossing
            .take_if(|crossing| crossing.at.elapsed().as_secs_f32() >= CROSS);
        for step in [&mut self.turn, &mut self.step] {
            step.take_if(|at| at.elapsed().as_secs_f32() >= NEW_STEP);
        }
        self.rolled
            .take_if(|(_, at)| at.elapsed().as_secs_f32() >= pity::CHANGE);
        self.gamba
            .take_if(|at| at.elapsed().as_secs_f32() >= pity::GAMBA);
        // All of them, even once one is found to move.
        let elements = [
            self.damage.settle(),
            self.log.settle(),
            self.buffs.settle(),
            self.pity.settle(),
            self.rolled.is_some(),
            self.gamba.is_some(),
            self.nearby.settle(),
            self.training.settle(),
            self.lead.settle(),
        ];
        elements.contains(&true)
            || self.crossing.is_some()
            || self.turn.is_some()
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

/// What is on display, and how it moves. Each place that shows it has its own.
struct Board {
    display: Display,
    keys: Keys,
    text: &'static Text,
    layout: Layout,
    animated: bool,
    motion: Motion,
    /// The player, between two of their positions.
    walk: Option<Glide>,
    /// How far the radar shows, and when it last moved.
    zoom: Option<(f32, Instant)>,
    /// See [`Ui`].
    density: f32,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            display: Display::default(),
            keys: Keys::default(),
            text: Text::of(Settings::default().language),
            layout: Layout::default(),
            animated: true,
            motion: Motion::default(),
            walk: None,
            zoom: None,
            density: 1.,
        }
    }
}

impl Board {
    /// What the game and the settings want on display. `None`: out of sight, where
    /// things are gone at once. True if it changes.
    fn update(
        &mut self,
        display: Option<Display>,
        keys: Keys,
        settings: &Settings,
        animated: bool,
    ) -> bool {
        let text = Text::of(settings.language);
        let layout = settings.overlay_layout;
        self.animated = animated;
        let shown = display.is_some();
        let mut display = display.unwrap_or_default();
        if let (Some(buffs), Some(before)) = (&mut display.buffs, &self.display.buffs) {
            buffs.follow(before);
        }
        // What leaves fades where it was.
        if shown && !display.has_radar() {
            display.in_fight = self.display.in_fight;
        }
        if !shown || !self.animated {
            self.motion = Motion::default();
        } else if display != self.display {
            let crosses = display.in_fight != self.display.in_fight
                && display.has_radar()
                && self.display.has_radar()
                && layout.place(Part::FightRadar) != layout.radar;
            if crosses {
                self.motion.crossing = Some(Crossing {
                    from: self.motion.crossed(self.display.in_fight),
                    at: Instant::now(),
                });
            }
            self.motion.change(&self.display, &display);
        }
        self.follow(display.player(), shown);
        let changed = display != self.display
            || keys != self.keys
            || layout != self.layout
            || !std::ptr::eq(text, self.text);
        if changed {
            (self.display, self.keys, self.text) = (display, keys, text);
            self.layout = layout;
        }
        changed
    }

    /// Slides to where the player is now.
    fn follow(&mut self, player: Option<Player>, shown: bool) {
        if !shown {
            self.walk = None;
        }
        // In place at once when it appears.
        if !shown || self.display.nearby.is_none() {
            self.zoom = None;
        }
        if let Some(player) = player
            && self.walk.is_none_or(|walk| walk.to != player)
        {
            let before = self.walk.filter(|_| self.animated);
            self.walk = Some(Glide::new(before.as_ref(), player));
        }
    }

    /// The player is between two positions, or the radar zooms. Drawn at `REFRESH`, not at
    /// every frame: it lasts as long as the walk, and the game needs the graphics card.
    fn walking(&self) -> bool {
        let zooms = self.display.nearby.as_ref().is_some_and(|nearby| {
            let target = nearby.span(self.player().unwrap_or(nearby.player));
            self.zoom.is_some_and(|(span, _)| span != target)
        });
        let walks = self
            .walk
            .is_some_and(|walk| walk.progress() < 1. || walk.turns());
        zooms || walks && self.display.player().is_some()
    }

    /// Where to draw the player now.
    fn player(&self) -> Option<Player> {
        self.walk.map(|walk| Player {
            at: walk.at(),
            facing: walk.facing(),
            ..walk.to
        })
    }

    /// Another target can be the nearest at once: the radar takes its time.
    fn zoom(&mut self) {
        let Some(nearby) = &self.display.nearby else {
            return;
        };
        let target = nearby.span(self.player().unwrap_or(nearby.player));
        let from = self.zoom.filter(|_| self.animated);
        let span = from.map_or(target, |(span, at)| {
            let share = 1. - (-at.elapsed().as_secs_f32().min(0.1) * ZOOM).exp();
            let span = span * (target / span).powf(share);
            // Less than half a pixel.
            if (span / target - 1.).abs() < 0.003 {
                target
            } else {
                span
            }
        });
        self.zoom = Some((span, Instant::now()));
    }

    /// Call before drawing. True as long as something moves.
    fn advance(&mut self) -> bool {
        self.zoom();
        if let Some(damage) = &self.display.damage {
            self.motion.bars.update(&damage.team, self.animated);
        } else {
            self.motion.bars.moved = None;
        }
        let settling = self.motion.settle();
        settling || self.circles()
    }

    /// The circle around the character is wide: it turns at every frame.
    fn circles(&self) -> bool {
        let shape = self.display.nearby.as_ref().map(|nearby| nearby.shape);
        shape.is_some_and(Shape::has_circle) && self.walk.is_some_and(|walk| walk.turns())
    }

    /// `game`: size of the game's picture.
    fn draw(&self, game: Size<Pixels>) -> Node {
        let ui = Ui {
            density: self.density,
            ..Ui::new(game)
        };
        let drawing = Drawing {
            text: self.text,
            keys: self.keys,
            motion: &self.motion,
            layout: self.display.arranged(self.layout),
            radar: [self.layout.radar, self.layout.place(Part::FightRadar)],
            crossed: self.motion.crossed(self.display.in_fight),
            ui,
            screen: [game.width, game.height].map(|l| l / ui.px(1.)),
        };
        div()
            .absolute()
            .w(game.width)
            .h(game.height)
            .text_color(theme::text())
            .text_size(ui.px(13.))
            .children(drawing.elements(
                &self.display,
                self.player(),
                self.zoom.map(|(span, _)| span),
            ))
    }
}

/// The mouse's pointer over the game: the player is in a dialogue or a menu.
#[derive(Default)]
struct Pointer {
    since: Option<Instant>,
    /// It was seen hidden: showing means something.
    hides: bool,
    looked: Option<Instant>,
    stays: bool,
    #[cfg(target_os = "linux")]
    follower: x11::Follower,
}

impl Pointer {
    /// Whether it has been there long enough: Alt shows it too, often for a moment.
    /// `visible`: `None` when the game is not in front, or when the system does not tell.
    fn stays(&mut self, visible: Option<bool>, now: Instant) -> bool {
        self.hides |= visible == Some(false);
        let shows = self.hides && visible == Some(true);
        self.since = shows.then(|| self.since.unwrap_or(now));
        self.since.is_some_and(|since| now - since >= POINTER)
    }

    fn look(&mut self) -> bool {
        if self.looked.is_none_or(|at| at.elapsed() >= REFRESH_IDLE) {
            self.looked = Some(Instant::now());
            #[cfg(windows)]
            let visible = system::pointer();
            #[cfg(target_os = "linux")]
            let visible = self.follower.place().and_then(|_| self.follower.pointer());
            #[cfg(not(any(windows, target_os = "linux")))]
            let visible = None;
            self.stays = self.stays(visible, Instant::now());
        }
        self.stays
    }
}

/// What the game shows now, with the elements chosen in the settings. `fights`: with the DPS
/// and what goes along. `pointer`: see [`Pointer`].
fn on_display(engine: &Engine, stats: &Stats, fights: bool, pointer: bool) -> Display {
    let settings = stats.settings();
    let session = stats.session();
    let session = session.filter(|_| fights && settings.overlay_training);
    let log = settings.shows_actions(fights);
    let log = log.then(|| (stats.names(), settings.show_walks));
    let model = engine.model();
    match model.status {
        Status::Playing | Status::Replay => {
            let now = Local::now().timestamp_millis();
            // Before the rest: the animation of a wish can look like a scene.
            let pity = Pity::new(&model, settings, now);
            // A recording is read at once, long after.
            if model.status == Status::Playing && model.world.watching(now) {
                return Display {
                    pity,
                    ..Display::default()
                };
            }
            // What guides the player on their way. The figures are also read in menus.
            let guided = model.status == Status::Replay || !pointer;
            let lead = guided.then(|| Lead::new(&model, settings, now)).flatten();
            let nearby = guided.then(|| match &lead {
                Some(_) => Nearby::of_route(&model, settings),
                None => Nearby::new(&model, stats.names(), settings),
            });
            let buffs = Buffs::new(&model, settings, now);
            let display = Display::new(&model, session, log, now);
            let display = Display {
                damage: display.damage.filter(|_| fights),
                buffs,
                pity,
                ..display
            };
            let nearby = nearby.flatten();
            let guided = nearby.is_some() || lead.is_some();
            Display {
                in_fight: guided && fighting(&model),
                ..display.with(nearby, lead)
            }
        }
        _ => Display::default(),
    }
}

/// The window over the game.
pub struct Overlay {
    engine: Arc<Engine>,
    stats: WeakEntity<Stats>,
    board: Board,
    /// Where the game is in this window: left, top, width and height, in shares of it.
    area: [f32; 4],
    /// Size of the game's picture, once told to `stats`.
    game: Option<[u32; 2]>,
}

/// On Linux, it depends on what the overlay needs.
#[cfg(not(target_os = "linux"))]
pub fn application(_: &Settings) -> Application {
    gpui_kit::application()
}

/// Opens the overlay's window. It stays open from then on, and shows nothing
/// while the setting is off or the game is not in front.
#[cfg(not(target_os = "linux"))]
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
        cx.new(|cx| {
            Overlay::follow(window, cx);
            Overlay::new(engine, stats)
        })
    });
    cx.spawn(async move |_| {
        if let Err(e) = opened.await {
            eprintln!("cannot open the overlay: {e:#}");
        }
    })
    .detach();
}

impl Overlay {
    #[cfg(not(target_os = "linux"))]
    #[cfg_attr(not(windows), expect(unused_variables))]
    fn follow(window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(windows)]
        let mut follower = system::Follower::new(window);
        cx.spawn(async move |this, cx| {
            let mut wanted = false;
            let mut pointer = Pointer::default();
            loop {
                // Between two updates, as `follow` requires.
                #[cfg(windows)]
                let (shown, keys) = follower.as_mut().map_or_else(Default::default, |f| {
                    let shown = f.follow(wanted);
                    (shown, if shown { f.keys() } else { Keys::default() })
                });
                #[cfg(not(windows))]
                let (shown, keys) = (wanted, Keys::default());
                let pointer = pointer.look();
                let refreshed = this.update(cx, |this, cx| this.refresh(shown, keys, pointer, cx));
                let Ok((on, moving)) = refreshed else {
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
    }

    fn new(engine: Arc<Engine>, stats: WeakEntity<Stats>) -> Self {
        Self {
            engine,
            stats,
            board: Board::default(),
            area: WHOLE,
            game: None,
        }
    }

    #[cfg(target_os = "linux")]
    fn set_area(&mut self, area: [f32; 4], cx: &mut Context<Self>) {
        if self.area != area {
            self.area = area;
            cx.notify();
        }
    }

    /// The preview of the settings has the shape of the game's picture.
    fn tell_size(&mut self, game: Size<Pixels>, density: f32, cx: &mut Context<Self>) {
        let size = [game.width, game.height].map(|side| (side / px(1.) * density).round() as u32);
        if self.game.replace(size) == Some(size) {
            return;
        }
        let stats = self.stats.clone();
        cx.defer(move |cx| {
            let _ = stats.update(cx, |stats, cx| stats.saw_game(size, cx));
        });
    }

    /// Tells whether the overlay is wanted, and whether it changes all the time.
    fn refresh(
        &mut self,
        shown: bool,
        keys: Keys,
        pointer: bool,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        let Some(stats) = self.stats.upgrade() else {
            return (false, false);
        };
        let stats = stats.read(cx);
        let settings = stats.settings();
        let display = shown.then(|| on_display(&self.engine, stats, settings.overlay, pointer));
        let wanted = stats.wants_overlay();
        let changed = self.board.update(display, keys, settings, stats.animated());
        let walking = self.board.walking();
        if changed || walking {
            cx.notify();
        }
        (wanted, walking || self.board.display.moving())
    }
}

/// How to draw the elements, over the game or in the settings.
struct Drawing<'a> {
    text: &'static Text,
    keys: Keys,
    motion: &'a Motion,
    layout: Layout,
    /// The usual place of the chests and the guide, and the one of fights.
    radar: [Place; 2],
    /// How far they are from the first to the second, from 0 to 1.
    crossed: f32,
    ui: Ui,
    screen: [f32; 2],
}

impl Drawing<'_> {
    /// Left and top of the chests or the guide, of this size.
    fn radar_position(&self, size: [f32; 2]) -> [f32; 2] {
        let [usual, fight] = self.radar.map(|place| place.position(size, self.screen));
        [0, 1].map(|axis| usual[axis] + (fight[axis] - usual[axis]) * self.crossed)
    }

    /// Everything on display, what matters most on top. `player` and `span`: where to draw the
    /// player and how far the radar shows, when they move.
    fn elements(&self, display: &Display, player: Option<Player>, span: Option<f32>) -> Vec<Node> {
        let motion = self.motion;
        let nearby = motion
            .nearby
            .draw(display.nearby.as_ref(), |nearby, shown| {
                let player = player.unwrap_or(nearby.player);
                let span = span.unwrap_or_else(|| nearby.span(player));
                let taken = self.taken(display, nearby);
                self.nearby(nearby, player, span, &taken).opacity(shown)
            });
        let lead = motion.lead.draw(display.lead.as_ref(), |lead, shown| {
            let player = lead.player.map(|own| player.unwrap_or(own));
            self.lead(lead, player, shown)
        });
        let damage = display.damage.as_ref();
        let damage = motion.damage.draw(damage, |d, shown| self.damage(d, shown));
        let log = display.log.as_ref();
        let log = motion.log.draw(log, |log, shown| self.log(log, shown));
        let buffs = display.buffs.as_ref();
        let buffs = motion
            .buffs
            .draw(buffs, |b, shown| self.buffs(b).opacity(shown));
        let pity = display.pity.as_ref();
        // Over the counts.
        let gamba = pity.and_then(|pity| self.gamba(pity));
        let pity = motion
            .pity
            .draw(pity, |p, shown| self.pity(p).opacity(shown));
        let training = display.training.as_ref();
        let training = motion
            .training
            .draw(training, |t, shown| self.training(t, shown));
        [nearby, lead, damage, log, buffs, pity, gamba, training]
            .into_iter()
            .flatten()
            .collect()
    }

    /// Where the other elements are: left, top, width and height. The marks of the circle
    /// stay away from them.
    fn taken(&self, display: &Display, nearby: &Nearby) -> Vec<[f32; 4]> {
        let area = |place: Place, size: [f32; 2]| {
            let [left, top] = place.position(size, self.screen);
            [left, top, size[0], size[1]]
        };
        let radar_area = |size: [f32; 2]| {
            let [left, top] = self.radar_position(size);
            [left, top, size[0], size[1]]
        };
        let log = self.motion.log.last(display.log.as_ref()).map(|log| {
            let [left, top, room, height] = area(self.layout.log, LOG);
            let width = log.width().min(room);
            let left = match self.layout.log.x.from {
                Edge::Start => left,
                Edge::Middle => left + (room - width) / 2.,
                Edge::End => left + room - width,
            };
            [left, top, width, height]
        });
        let damage = display.damage.as_ref();
        let damage = damage.map(|d| area(self.layout.damage, d.size()));
        let action = display.training.as_ref();
        let action = action.map(|_| area(self.layout.action, ACTION));
        let radar = nearby.shape.has_radar();
        let radar = radar.then(|| radar_area(nearby::RADAR));
        let lead = display.lead.as_ref();
        let lead = lead.map(|lead| radar_area(lead.size()));
        let buffs = display.buffs.as_ref();
        let buffs = buffs.map(|buffs| area(self.layout.buffs, buffs.size()));
        [damage, log, buffs, action, radar, lead]
            .into_iter()
            .flatten()
            .collect()
    }

    /// `shown`: how much of it has come into place, from 0 to 1.
    #[expect(clippy::too_many_lines, reason = "older than the limit")]
    fn damage(&self, damage: &Damage, shown: f32) -> Node {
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
            text.menu.live
        } else {
            text.training.review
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

    fn log(&self, log: &Log, shown: f32) -> Node {
        let ui = self.ui;
        let place = self.layout.log;
        let [left, top] = place.position(LOG, self.screen);
        let away = (1. - shown) * 12.;
        let top = match place.y.from {
            Edge::Start | Edge::Middle => top - away,
            Edge::End => top + away,
        };
        let new = progress(self.motion.turn, NEW_STEP);
        let last = log.turns.len().saturating_sub(1);
        let turns = log.turns.iter().enumerate().map(|(i, turn)| {
            let opacity = match last - i {
                0 => new,
                3.. => 0.5,
                _ => 0.85,
            };
            self.turn(turn).opacity(opacity)
        });
        let turns = panel(ui, 0.8)
            .flex_shrink_0()
            .h_full()
            .px(ui.px(LOG_PADDING))
            .children(turns);
        h_flex()
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .w(ui.px(LOG[0]))
            .h(ui.px(LOG[1]))
            .opacity(shown)
            // Grows away from the edge it is attached to.
            .map(|this| match place.x.from {
                Edge::Start => this.justify_start(),
                Edge::Middle => this.justify_center(),
                Edge::End => this.justify_end(),
            })
            .child(turns)
    }

    fn turn(&self, turn: &Played) -> Node {
        let ui = self.ui;
        let words = turn.words.iter().map(|word| match button(word) {
            Some(talent) => talent_tag(word, talent, turn.color, ui),
            None => div().child(word.clone()),
        });
        h_flex()
            .flex_shrink_0()
            .h(ui.px(48.))
            .px(ui.px(TURN_PADDING))
            .gap(ui.px(TURN_GAP))
            .rounded(ui.px(8.))
            .when(turn.current, |this| this.bg(rgba(0xffffff14)))
            .child(ui.face(turn.avatar, LOG_FACE))
            .child(
                v_flex()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .text_size(ui.px(12.))
                            .line_height(ui.px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(turn.color)
                            .child(turn.name.clone()),
                    )
                    // Without any, the name alone, in the middle.
                    .children((!turn.words.is_empty()).then(|| {
                        h_flex()
                            .h(ui.px(25.))
                            .gap(ui.px(WORD_GAP))
                            .text_size(ui.px(17.))
                            .line_height(ui.px(23.))
                            .font_weight(FontWeight::BOLD)
                            .children(words)
                    })),
            )
    }

    fn training(&self, training: &Training, shown: f32) -> Node {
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
    fn tiles(&self, steps: Vec<(&Step, Hsla)>) -> Node {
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

    fn now(&self, training: &Training) -> Node {
        let (text, ui) = (self.text, self.ui);
        let seconds = |tenths: i64| text.seconds(tenths as f64 / 10.);
        let (color, label, done) = match training.moment {
            Moment::Ready => (theme::accent(), text.overlay.when_ready.to_owned(), 0.),
            Moment::Soon(left, done) => {
                let label = format!("{} {}", text.overlay.step_in, seconds(left));
                (theme::accent(), label, done)
            }
            Moment::Now => (theme::green(), text.training.now.to_owned(), 1.),
            Moment::Late(by) => {
                let label = format!("{} {}", text.overlay.step_late, seconds(by));
                (theme::orange(), label, 1.)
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
                            // Lighter, to be read over the game.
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
    fn word(&self, word: &str, height: f32, color: Hsla) -> Node {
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
                    .child(word.to_owned());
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
                        .child(self.text.overlay.hold),
                )
            })
    }
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let [left, top, width, height] = self.area;
        let game = size(viewport.width * width, viewport.height * height);
        self.board.density = window.scale_factor();
        if self.board.display != Display::default() {
            self.tell_size(game, window.scale_factor(), cx);
        }
        if self.board.advance() {
            window.request_animation_frame();
        }
        let drawn = self.board.draw(game);
        let drawn = drawn
            .left(viewport.width * left)
            .top(viewport.height * top)
            .font_family(cx.theme().font_family.clone());
        div().relative().size_full().child(drawn)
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

/// Their actions.
const DEMO_WORDS: [&[&str]; 4] = [
    &["Q", "N2C", "3N1D"],
    &["E", "Q"],
    &["E", "Q", "N1"],
    &["E", "N2"],
];

/// The overlay as the settings show it, on a small screen.
pub struct Preview {
    text: &'static Text,
    display: Display,
    motion: Motion,
}

impl Preview {
    /// Made-up numbers, for the current team and the rotation chosen.
    pub fn new(model: &Model, settings: &Settings, names: &Names) -> Self {
        let text = Text::of(settings.language);
        let rotation = settings.rotation.as_deref().and_then(training::by_id);
        let rotation = rotation.or_else(|| training::all().first());
        let mut team = model.combat.team_avatars();
        if team.is_empty() {
            team = match rotation {
                Some(rotation) => rotation.team.clone(),
                None => DEMO.map(|(avatar, ..)| avatar).to_vec(),
            };
        }
        let turns = team.iter().zip(DEMO_WORDS).enumerate();
        let turns = turns.map(|(index, (avatar, words))| Played {
            avatar: *avatar,
            name: names.avatar(*avatar),
            color: color(model, *avatar),
            words: words.iter().map(|word| (*word).into()).collect(),
            index,
            current: index + 1 == team.len(),
        });
        let log = Log::fitting(turns.collect());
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
        // On the page for OBS, they are always there.
        let fights = settings.overlay || settings.streaming.on;
        let steps = rotation.map(Rotation::steps).unwrap_or_default();
        let lead = Lead::new(model, settings, Local::now().timestamp_millis());
        let mut steps = steps.into_iter();
        let past: Vec<_> = steps.by_ref().take(SHOWN_BEFORE).collect();
        let now = steps.next().filter(|_| fights && settings.overlay_training);
        Self {
            text,
            display: Display {
                damage: fights.then(|| Damage {
                    live: true,
                    seconds: DEMO_SECONDS,
                    dps: team.iter().map(|m| m.dps).sum(),
                    total: team.iter().map(|m| m.damage).sum(),
                    enemy: model.combat.fights.back().and_then(toughest),
                    team,
                }),
                log: settings.shows_actions(fights).then_some(log),
                buffs: settings.shows_buffs().then(|| {
                    Buffs::example(
                        text,
                        settings.overlay_buff_amounts,
                        settings.overlay_buff_ring,
                    )
                }),
                training: now.map(|now| Training {
                    past: past.into_iter().map(|s| (s, Verdict::Good)).collect(),
                    now,
                    moment: Moment::Soon(8, 0.6),
                    switch: None,
                    next: steps.take(SHOWN_AFTER).collect(),
                }),
                nearby: match &lead {
                    Some(_) => Nearby::of_route(model, settings),
                    None => Nearby::example(settings),
                },
                lead,
                pity: Pity::example().wanted(settings),
                in_fight: false,
            },
            motion,
        }
    }

    /// The elements of a scene of the settings.
    pub fn of_scene(scene: Scene, model: &Model, settings: &Settings, names: &Names) -> Self {
        let in_fights = settings.overlay_chests.in_fights;
        let preview = Self::new(model, settings, names);
        let mut preview = preview.keep(|part| match part {
            Part::Radar if scene == Scene::Fight => in_fights,
            part => scene.elements().contains(&part),
        });
        preview.display.in_fight = scene == Scene::Fight;
        preview
    }

    /// A made-up fight that goes on, for someone who has not played yet.
    pub fn fighting(text: &'static Text, names: &Names, time: f32) -> Self {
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
        let turns = DEMO.into_iter().zip(DEMO_WORDS).enumerate();
        let turns = turns.map(|(index, ((avatar, element, _), words))| Played {
            avatar,
            name: names.avatar(avatar),
            color: theme::element(element),
            words: words.iter().map(|word| (*word).into()).collect(),
            index,
            current: index + 1 == DEMO.len(),
        });
        Self {
            text,
            display: Display {
                damage: Some(Damage {
                    live: true,
                    seconds: DEMO_SECONDS + time as i64,
                    dps: team.iter().map(|m| m.dps).sum(),
                    total: team.iter().map(|m| m.damage).sum(),
                    enemy: None,
                    team,
                }),
                log: Some(Log::fitting(turns.collect())),
                buffs: Some(Buffs::example(text, false, Ring::Element).after(time)),
                ..Display::default()
            },
            motion,
        }
    }

    /// Without its other elements.
    pub fn only(self, part: Part) -> Self {
        self.keep(|other| other == part)
    }

    /// The nearby chests and the guide count as `Part::Radar`.
    fn keep(self, wanted: impl Fn(Part) -> bool) -> Self {
        let all = self.display;
        Self {
            display: Display {
                damage: all.damage.filter(|_| wanted(Part::Damage)),
                log: all.log.filter(|_| wanted(Part::Log)),
                buffs: all.buffs.filter(|_| wanted(Part::Buffs)),
                training: all.training.filter(|_| wanted(Part::Action)),
                nearby: all.nearby.filter(|_| wanted(Part::Radar)),
                lead: all.lead.filter(|_| wanted(Part::Radar)),
                pity: all.pity.filter(|_| wanted(Part::Pity)),
                in_fight: all.in_fight,
            },
            ..self
        }
    }

    /// The nearby chests alone, around a made-up player.
    pub fn exploring(settings: &Settings, shape: Shape) -> Self {
        let settings = Settings {
            language: settings.language,
            images: settings.images,
            overlay_chests: Chests {
                on: true,
                shape,
                ..Chests::default()
            },
            ..Settings::default()
        };
        Self {
            text: Text::of(settings.language),
            display: Display {
                nearby: Nearby::example(&settings),
                ..Display::default()
            },
            motion: Motion::default(),
        }
    }

    /// The pity and the count of Radiance, or one of them, over a wish screen.
    pub fn wishing(text: &'static Text, [pity, radiance]: [bool; 2]) -> Self {
        let settings = Settings {
            overlay_pity: Some(pity),
            overlay_radiance: Some(radiance),
            ..Settings::default()
        };
        Self {
            text,
            display: Display {
                pity: Pity::example().wanted(&settings),
                ..Display::default()
            },
            motion: Motion::default(),
        }
    }

    /// Its size, if it is on display.
    pub fn size(&self, part: Part) -> Option<[f32; 2]> {
        let display = &self.display;
        match part {
            Part::Damage => display.damage.as_ref().map(Damage::size),
            Part::Action => display.training.is_some().then_some(ACTION),
            Part::Log => display.log.is_some().then_some(LOG),
            Part::Buffs => display.buffs.as_ref().map(Buffs::size),
            Part::Pity => display.pity.as_ref().map(Pity::size),
            Part::Radar | Part::FightRadar => {
                if let Some(lead) = &display.lead {
                    return Some(lead.size());
                }
                let radar = display.nearby.as_ref().filter(|n| n.shape.has_radar());
                radar.is_some().then_some(nearby::RADAR)
            }
        }
    }

    /// Where its elements go.
    pub fn arranged(&self, layout: Layout) -> Layout {
        self.display.arranged(layout)
    }

    /// `layout`: as from `arranged`. `scale`: of a screen of this size, usually `FULL_SIZE`.
    pub fn draw(&self, layout: Layout, screen: [f32; 2], scale: f32) -> Node {
        let ui = Ui { scale, density: 1. };
        let drawing = Drawing {
            text: self.text,
            keys: Keys::default(),
            motion: &self.motion,
            layout,
            radar: [layout.radar; 2],
            crossed: 0.,
            ui,
            screen,
        };
        // As far as chosen, without the zoom.
        let span = self.display.nearby.as_ref().map(|nearby| nearby.range);
        div()
            .absolute()
            .inset_0()
            .text_color(theme::text())
            .text_size(ui.px(13.))
            .children(drawing.elements(&self.display, None, span))
    }
}

/// Sizes that follow the game's window, as its own interface does.
#[derive(Clone, Copy)]
struct Ui {
    scale: f32,
    /// The screen's pixels in one of GPUI's.
    density: f32,
}

impl Ui {
    fn new(window: Size<Pixels>) -> Self {
        let scale = (window.width / px(FULL_SIZE.0)).min(window.height / px(FULL_SIZE.1));
        Self {
            scale: scale.max(SMALLEST),
            density: 1.,
        }
    }

    fn px(self, size: f32) -> Pixels {
        px(size * self.scale)
    }

    /// On a whole pixel, for what moves: GPUI rounds each part of a drawing on its own, and a
    /// picture would shake in its frame.
    fn whole(self, place: f32) -> Pixels {
        px((place * self.scale * self.density).round() / self.density)
    }

    fn face(self, avatar: u64, size: f32) -> Node {
        self.picture("avatars", avatar, size)
    }

    fn picture(self, folder: &'static str, name: impl std::fmt::Display, size: f32) -> Node {
        let size = self.px(size);
        div()
            .size(size)
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .bg(rgba(0xffffff18))
            .child(Child::Picture {
                folder,
                name: name.to_string(),
                size,
            })
    }
}

fn faint() -> Hsla {
    rgb(0xa3a8b1).into()
}

fn panel(ui: Ui, opacity: f32) -> Node {
    let background: Hsla = rgb(0x0c0d0e).into();
    h_flex()
        .rounded(ui.px(12.))
        .border_1()
        .border_color(rgba(0xffffff1c))
        .bg(background.opacity(opacity))
}

/// A burst is filled, a skill outlined, with a thick line under it when held.
fn talent_tag(word: &str, talent: Talent, color: Hsla, ui: Ui) -> Node {
    let tag = h_flex()
        .relative()
        .h(ui.px(23.))
        .px(ui.px(7.))
        .rounded(ui.px(5.))
        .text_size(ui.px(15.))
        .line_height(ui.px(20.))
        .border(ui.px(1.5))
        .border_color(color);
    let tag = match talent {
        Talent::Burst => tag.bg(color).text_color(rgb(0x111315)),
        Talent::Skill { held } => tag.text_color(color).when(held, |this| {
            let line = div().absolute().left_0().right_0().bottom_0();
            this.child(line.h(ui.px(3.)).bg(color))
        }),
    };
    tag.child(word.to_owned())
}

/// Drawn like the game's own.
fn key_cap(key: char, size: f32, ui: Ui) -> Node {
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
    use super::{
        Bars, Board, CROSS, CUT, Chests, DEMO, Display, Duration, Glide, Instant, Keys, LOG,
        Layout, Log, Member, Model, Moment, Names, Nearby, POINTER, Part, Played, Pointer, Preview,
        Progress, SMALLEST, Scene, Settings, Shape, Step, Talent, Training, Ui, Verdict, Wait,
        button, color, px, size, theme,
    };
    use aaru_core::lang::Lang;

    fn played(index: usize, words: &[&str]) -> Played {
        Played {
            avatar: 1,
            name: "Mavuika".into(),
            color: theme::text(),
            words: words.iter().map(|word| (*word).into()).collect(),
            index,
            current: false,
        }
    }

    #[test]
    fn waits_for_the_pointer_to_stay() {
        let (mut pointer, start) = (Pointer::default(), Instant::now());
        let short = Duration::from_millis(1);
        // Never seen hidden: the system may not tell the truth.
        assert!(!pointer.stays(Some(true), start));
        assert!(!pointer.stays(Some(true), start + POINTER));
        let start = start + POINTER * 2;
        assert!(!pointer.stays(Some(false), start));
        assert!(!pointer.stays(Some(true), start));
        assert!(!pointer.stays(Some(true), start + POINTER - short));
        assert!(pointer.stays(Some(true), start + POINTER));
        // Back at once.
        assert!(!pointer.stays(Some(false), start + POINTER + short));
        assert!(!pointer.stays(Some(true), start + POINTER * 2));
        // The game is no longer in front.
        assert!(!pointer.stays(None, start + POINTER * 4));
    }

    #[test]
    fn by_default_no_element_hides_the_pity() {
        let settings = Settings {
            overlay: true,
            overlay_buff_amounts: true,
            overlay_chests: Chests {
                on: true,
                ..Chests::default()
            },
            ..Settings::default()
        };
        let model = Model::new(&settings).unwrap();
        let preview = Preview::new(&model, &settings, &Names::load(Lang::English).unwrap());
        let layout = preview.arranged(settings.overlay_layout);
        // 16:10, 16:9, 21:9 and 32:9.
        for width in [1728., 1920., 2520., 2580., 3840.] {
            let area = |part| {
                let size = preview.size(part)?;
                let [left, top] = layout.place(part).position(size, [width, 1080.]);
                Some([left, top, left + size[0], top + size[1]])
            };
            let pity = area(Part::Pity).unwrap();
            assert_eq!([width - pity[2], pity[1]], [28., 92.]);
            let others = [Scene::Exploration, Scene::Fight].map(Scene::elements);
            for part in others.concat() {
                let Some(other) = area(part) else { continue };
                let apart = (0..2).any(|i| pity[i] >= other[i + 2] || other[i] >= pity[i + 2]);
                assert!(apart, "{part:?} at {width}");
            }
        }
    }

    #[test]
    fn keeps_the_last_actions_that_fit() {
        let short = |index| played(index, &["E", "Q", "N1"]);
        let shown = |turns| {
            let log = Log::fitting(turns);
            assert!(log.turns.iter().map(Played::width).sum::<f32>() <= LOG[0]);
            log
        };
        assert_eq!(shown((0..4).map(short).collect()).turns.len(), 4);
        let long = ["E", "N5CD"].repeat(6);
        let log = shown(vec![short(0), short(1), played(2, &long)]);
        assert_eq!(log.newest(), Some(2));
        assert_eq!(log.turns.len(), 1);
        // Its last actions are the ones that stay.
        let endless = ["E", "N5CD"].repeat(20);
        let log = shown(vec![played(0, &endless)]);
        let words = &log.turns[0].words;
        assert_eq!(words[0], CUT);
        assert_eq!(words.last().unwrap(), "N5CD");
        assert!(words.len() > 5);
    }

    #[test]
    fn colors_characters_that_are_not_in_the_account() {
        let model = Model::new(&Settings::default()).unwrap();
        for (avatar, element, _) in DEMO {
            assert_eq!(color(&model, avatar), theme::element(element));
        }
        // The Traveler's element is not known without the account.
        assert_eq!(color(&model, 10000005), theme::secondary());
    }

    #[test]
    fn tells_talents_from_attacks() {
        assert_eq!(button("E"), Some(Talent::Skill { held: false }));
        assert_eq!(button("hE"), Some(Talent::Skill { held: true }));
        assert_eq!(button("2hE"), Some(Talent::Skill { held: true }));
        assert_eq!(button("Q"), Some(Talent::Burst));
        assert_eq!(button("3N1D"), None);
    }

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
    fn the_radar_follows_the_player_then_fades() {
        let mut settings = Settings::default();
        settings.overlay_chests.on = true;
        let mut nearby = Nearby::example(&settings);
        let mut board = Board::default();
        let show = |board: &mut Board, nearby| {
            let display = Display {
                nearby,
                ..Display::default()
            };
            board.update(Some(display), Keys::default(), &settings, true)
        };
        assert!(show(&mut board, nearby.clone()));
        // In place at once.
        assert!(!show(&mut board, nearby.clone()));
        let [north, up, west] = nearby.as_ref().unwrap().player.at;
        assert_eq!(board.walk.unwrap().at(), [north, up, west]);
        nearby.as_mut().unwrap().player.at = [north + 4., up, west];
        assert!(show(&mut board, nearby));
        assert!(board.walking() && board.walk.unwrap().at()[0] < north + 1.);
        // Next to the nearest one, a chest: the radar goes there little by little.
        let mut close = Nearby::example(&settings).unwrap();
        close.player.at = [north + 42., up, west - 37.5];
        assert!(show(&mut board, Some(close.clone())));
        board.walk = Some(Glide::new(None, close.player));
        board.zoom = Some((150., Instant::now()));
        assert!(close.span(close.player) < 19. && board.walking());
        while board.walking() {
            std::thread::sleep(Duration::from_millis(2));
            board.advance();
        }
        assert_eq!(board.zoom.unwrap().0, close.span(close.player));
        assert!(show(&mut board, None));
        assert!(!board.walking() && board.advance());
        // Out of sight, nothing is left of it.
        board.update(None, Keys::default(), &settings, true);
        assert!(!board.advance() && board.walk.is_none());
    }

    #[test]
    fn the_chests_do_without_the_dps_and_the_dps_without_them() {
        let parts = |overlay: bool, chests: bool, obs: bool| {
            let mut settings = Settings {
                overlay,
                ..Settings::default()
            };
            settings.overlay_chests.on = chests;
            settings.streaming.on = obs;
            let model = Model::new(&settings).unwrap();
            let names = Names::load(settings.language).unwrap();
            let display = Preview::new(&model, &settings, &names).display;
            let fight = [display.damage.is_some(), display.log.is_some()];
            assert_eq!(settings.over_game(), overlay || chests);
            (fight, display.nearby.is_some())
        };
        assert_eq!(parts(true, false, false), ([true; 2], false));
        assert_eq!(parts(false, true, false), ([false; 2], true));
        assert_eq!(parts(false, true, true), ([true; 2], true));
    }

    #[test]
    fn a_scene_of_the_settings_has_its_own_elements() {
        let names = Names::load(Lang::English).unwrap();
        let settings = Settings::default().with_all_elements();
        let model = Model::new(&settings).unwrap();
        let scene = |scene, settings: &Settings| {
            let preview = Preview::of_scene(scene, &model, settings, &names);
            let parts = [
                Part::Damage,
                Part::Log,
                Part::Buffs,
                Part::Radar,
                Part::Pity,
            ];
            parts.map(|part| preview.size(part).is_some())
        };
        let exploration = scene(Scene::Exploration, &settings);
        assert_eq!(exploration, [false, false, false, true, false]);
        let fight = scene(Scene::Fight, &settings);
        assert_eq!(fight, [true, true, true, true, false]);
        let wishes = scene(Scene::Wishes, &settings);
        assert_eq!(wishes, [false, false, false, false, true]);
        let mut settings = settings;
        settings.overlay_chests.in_fights = false;
        assert!(!scene(Scene::Fight, &settings)[3] && scene(Scene::Exploration, &settings)[3]);
    }

    #[test]
    fn the_chests_change_place_during_a_fight() {
        let mut layout = Layout::default();
        layout.place_mut(Part::FightRadar).x.gap = 500;
        let place = |in_fight| {
            let display = Display {
                in_fight,
                ..Display::default()
            };
            display.arranged(layout).radar.x.gap
        };
        assert_eq!([place(false), place(true)], [60, 500]);
    }

    #[test]
    fn the_chests_slide_to_their_place_in_fights() {
        let mut settings = Settings::default();
        settings.overlay_chests.on = true;
        let chests = Nearby::example(&settings);
        let show = |board: &mut Board, settings: &Settings, nearby: bool, in_fight, animated| {
            let display = Display {
                nearby: chests.clone().filter(|_| nearby),
                in_fight,
                ..Display::default()
            };
            board.update(Some(display), Keys::default(), settings, animated);
            board.motion.crossed(board.display.in_fight)
        };
        // The same place: nothing to draw again.
        let mut board = Board::default();
        show(&mut board, &settings, true, false, true);
        show(&mut board, &settings, true, true, true);
        assert!(board.motion.crossing.is_none());
        settings.overlay_layout.place_mut(Part::FightRadar).x.gap = 500;
        // In place at once when they appear, wherever that is.
        let mut board = Board::default();
        assert_eq!(show(&mut board, &settings, true, true, true), 1.);
        assert!(show(&mut board, &settings, true, false, true) > 0.9);
        // A new fight halfway: back from where they are.
        let half = Duration::from_secs_f32(CROSS / 4.);
        board.motion.crossing.as_mut().unwrap().at -= half;
        let before = board.motion.crossed(false);
        assert!(before > 0.05 && before < 0.95);
        assert!((show(&mut board, &settings, true, true, true) - before).abs() < 0.05);
        board.motion.crossing.as_mut().unwrap().at -= half * 4;
        assert_eq!(board.motion.crossed(true), 1.);
        board.advance();
        assert!(board.motion.crossing.is_none());
        // The last one is taken during the fight: it fades there.
        assert_eq!(show(&mut board, &settings, false, false, true), 1.);
        assert!(board.motion.crossing.is_none());
        // Without animations.
        show(&mut board, &settings, true, true, false);
        assert_eq!(show(&mut board, &settings, true, false, false), 0.);
    }

    #[test]
    fn the_buffs_follow_the_dps_until_their_switch_is_used() {
        let shown = |overlay, overlay_buffs| {
            let settings = Settings {
                overlay,
                overlay_buffs,
                ..Settings::default()
            };
            let model = Model::new(&settings).unwrap();
            let names = Names::load(settings.language).unwrap();
            let display = Preview::new(&model, &settings, &names).display;
            assert_eq!(display.damage.is_some(), overlay);
            assert_eq!(settings.over_game(), overlay || display.buffs.is_some());
            display.buffs.is_some()
        };
        assert!(shown(true, None) && !shown(false, None));
        assert!(shown(false, Some(true)) && !shown(true, Some(false)));
    }

    /// Fails if the drawing uses a style that `node` does not write in HTML.
    #[test]
    fn the_whole_drawing_exists_in_html() {
        let mut settings = Settings {
            language: Lang::French,
            overlay: true,
            ..Settings::default()
        };
        settings.overlay_chests.on = true;
        settings.overlay_chests.shape = Shape::Both;
        settings.overlay_chests.range = 100;
        let model = Model::new(&settings).unwrap();
        let names = Names::load(settings.language).unwrap();
        let mut display = Preview::new(&model, &settings, &names).display;
        let turn = &mut display.log.as_mut().unwrap().turns[0];
        turn.name = "<b>&".into();
        turn.words[0] = "hE".into();
        let step = |word: &str| Step {
            avatar: 10000106,
            word: word.into(),
            at: 0,
        };
        display.training = Some(Training {
            past: vec![(step("N3C"), Verdict::Good)],
            now: step("hE"),
            moment: Moment::Soon(8, 0.6),
            switch: Some(1),
            next: vec![step("Q"), step("N1")],
        });
        let mut board = Board::default();
        board.update(Some(display), Keys::default(), &settings, true);
        let html = |width, height| board.draw(size(px(width), px(height))).html(px(16.));
        let full = html(1920., 1080.);
        for text in [
            "96\u{202f}400",
            "&lt;b&gt;&amp;",
            "hE",
            "N3C",
            "Coffre délicat",
            "12 m plus haut",
            "38 m",
        ] {
            assert!(full.contains(&format!(">{text}</div>")), "{text}");
        }
        assert_eq!(full.matches("<div").count(), full.matches("</div>").count());
        // The arrow, and the challenge's icon with the color of its marks.
        assert!(full.contains("<polygon fill=\"rgba(76,194,255,1)\""));
        assert!(full.contains("<svg style=\"display:block;width:"));
        assert_eq!(full.matches("<svg").count(), full.matches("</svg>").count());
        // Twice as large, down to the text.
        assert!(full.contains("font-size:13px;line-height:21px;"));
        assert!(html(3840., 2160.).contains("font-size:26px;line-height:42px;"));
    }

    #[test]
    fn follows_the_size_of_the_window() {
        let scale = |w, h| Ui::new(size(px(w), px(h))).scale;
        assert_eq!(scale(1920., 1200.), 1.);
        assert_eq!(scale(3440., 1440.), 1440. / 1080.);
        assert_eq!(scale(800., 600.), SMALLEST);
    }
}
