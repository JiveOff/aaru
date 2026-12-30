//! What each element says at a given time.

use aaru_core::account::gear;
use aaru_core::combat::training::{LATE_MS, Progress, Session, Step, Verdict, Wait};
use aaru_core::combat::{Fight, Kind, Source, training};
use aaru_core::export::gcsim;
use aaru_core::export::gcsim::Stay;
use aaru_core::map::world::Player;
use aaru_core::names::Names;
use chrono::Local;
use gpui_kit::*;

use super::buffs::Buffs;
use super::guide::Lead;
use super::layout::{Element as Part, Layout};
use super::nearby::Nearby;
use super::pity::Pity;
use super::{
    DAMAGE_PADDING, DAMAGE_WIDTH, LOG, LOG_FACE, LOG_PADDING, ROW, SHOWN_AFTER, SHOWN_BEFORE,
    TITLE, TURN_GAP, TURN_PADDING, WORD_GAP,
};
use crate::assets::has_image;
use crate::engine::{Engine, Model, Status};
use crate::theme;
use crate::view::Stats;

/// A finished fight stays this long after its last hit, and its last actions less, in
/// milliseconds.
const KEPT_MS: i64 = 6_000;

const LOG_KEPT_MS: i64 = 2_000;

const LOG_TURNS: usize = 4;

/// Stands for the start of a turn too long to be shown whole.
pub(super) const CUT: &str = "…";

/// Everything on display, to redraw only when it changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Display {
    pub(super) damage: Option<Damage>,
    pub(super) log: Option<Log>,
    pub(super) buffs: Option<Buffs>,
    pub(super) training: Option<Training>,
    pub(super) nearby: Option<Nearby>,
    pub(super) lead: Option<Lead>,
    pub(super) pity: Option<Pity>,
    /// The chests or the guide are there during a fight, where they have another place.
    pub(super) in_fight: bool,
}

/// The last actions, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Log {
    pub(super) turns: Vec<Played>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Played {
    pub(super) avatar: u64,
    pub(super) name: String,
    pub(super) color: Hsla,
    pub(super) words: Vec<String>,
    /// Turns played before this one: tells a new one from the others.
    pub(super) index: usize,
    /// Still on the field.
    pub(super) current: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Damage {
    pub(super) live: bool,
    pub(super) seconds: i64,
    pub(super) dps: f64,
    pub(super) total: f64,
    pub(super) enemy: Option<&'static str>,
    pub(super) team: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Member {
    pub(super) avatar: u64,
    pub(super) color: Hsla,
    pub(super) dps: f64,
    pub(super) damage: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Training {
    pub(super) past: Vec<(Step, Verdict)>,
    pub(super) now: Step,
    pub(super) moment: Moment,
    /// Place in the team of the character to switch to.
    pub(super) switch: Option<usize>,
    pub(super) next: Vec<Step>,
}

/// When to play the next step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Moment {
    /// Nothing played yet: the player decides.
    Ready,
    /// In that many tenths of a second, and how much of the wait is over.
    Soon(i64, f32),
    Now,
    /// By that many tenths of a second.
    Late(i64),
}

impl Moment {
    pub(super) fn new(progress: &Progress, now: i64) -> Self {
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
    pub(super) fn new(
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

    pub(super) fn with(self, nearby: Option<Nearby>, lead: Option<Lead>) -> Self {
        Self {
            nearby,
            lead,
            ..self
        }
    }

    pub(super) fn arranged(&self, layout: Layout) -> Layout {
        let mut layout = match self.training {
            Some(_) => layout.above_action(),
            None => layout,
        };
        if self.in_fight {
            layout.radar = layout.place(Part::FightRadar);
        }
        layout
    }

    pub(super) fn player(&self) -> Option<Player> {
        let lead = self.lead.as_ref().and_then(|lead| lead.player);
        lead.or(self.nearby.as_ref().map(|nearby| nearby.player))
    }

    pub(super) fn has_radar(&self) -> bool {
        self.nearby.is_some() || self.lead.is_some()
    }

    pub(super) fn moving(&self) -> bool {
        self.training.is_some()
            || self.buffs.is_some()
            || self.damage.as_ref().is_some_and(|d| d.live)
    }
}

/// Not before the first fight either, which nothing says is over.
pub(super) fn fighting(model: &Model) -> bool {
    !model.combat.fights.is_empty() && !model.combat.over()
}

/// The first hit on an enemy that cannot be hurt yet is taken back when the server answers:
/// a fight only shows after that time.
const ANSWERED_MS: i64 = 400;

fn shown_fight(model: &Model, now: i64, kept_ms: i64) -> Option<(&Fight, bool)> {
    let fights = &model.combat.fights;
    let begun = |f: &&Fight| !f.hits.is_empty() && now - f.hits[0].at >= ANSWERED_MS;
    let fight = fights.iter().rev().find(begun)?;
    let last = fights.back().is_some_and(|last| std::ptr::eq(last, fight));
    let live = last && !model.combat.over();
    // Still there when the next one began: it stays until that one shows.
    let next = fights.back().filter(|_| !last).and_then(|f| f.hits.first());
    let until = next.map_or(now, |hit| hit.at);
    let kept = live || until - fight.last_at()? <= kept_ms;
    kept.then_some((fight, live))
}

impl Log {
    pub(super) fn new(model: &Model, names: &Names, walks: bool, now: i64) -> Option<Self> {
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

    pub(super) fn fitting(mut turns: Vec<Played>) -> Self {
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

    pub(super) fn width(&self) -> f32 {
        self.turns.iter().map(Played::width).sum::<f32>() + LOG_PADDING * 2. + 2.
    }

    pub(super) fn newest(&self) -> Option<usize> {
        self.turns.last().map(|turn| turn.index)
    }
}

impl Played {
    /// About: slightly more than drawn.
    pub(super) fn width(&self) -> f32 {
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
pub(super) enum Talent {
    Skill { held: bool },
    Burst,
}

pub(super) fn button(word: &str) -> Option<Talent> {
    match word.chars().last()? {
        'E' => Some(Talent::Skill {
            held: word.ends_with("hE"),
        }),
        'Q' => Some(Talent::Burst),
        _ => None,
    }
}

impl Damage {
    pub(super) fn size(&self) -> [f32; 2] {
        let rows = ROW * self.team.len() as f32;
        let height = DAMAGE_PADDING * 2. + TITLE.iter().sum::<f32>() + rows;
        [DAMAGE_WIDTH, height]
    }

    pub(super) fn new(model: &Model, now: i64) -> Option<Self> {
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
pub(super) fn color(model: &Model, avatar: u64) -> Hsla {
    let element = model.roster.element(avatar);
    element.map_or(theme::secondary(), theme::element)
}

/// The boss rather than those around it.
pub(super) fn toughest(fight: &Fight) -> Option<&'static str> {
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
    pub(super) fn new(model: &Model, session: &Session, now: i64) -> Option<Self> {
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

/// What the game shows now, with the elements chosen in the settings. `fights`: with the DPS
/// and what goes along. `pointer`: see [`Pointer`].
pub(super) fn on_display(engine: &Engine, stats: &Stats, fights: bool, pointer: bool) -> Display {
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
            let anytime = settings.overlay_buffs_anytime && guided;
            let buffs = Buffs::new(&model, settings, anytime, now);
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
