//! Follows fights: who hits, who gets hit, how hard.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::buffs::{self, Buff, Stats};
use crate::endgame::Endgame;
use crate::gear;
use crate::holds;
use crate::origins::{self, Origin};
use crate::protocol::{self, Command, DpsTest, PROP_HP, PROP_MAX_HP, PROP_RESISTS};
use crate::reactions::Reaction;
use crate::roster::{Character, Roster};
use crate::steps;
use crate::tracker;
use crate::tree::Message;

/// Without news from the game, a fight is over after this long without a hit.
const FIGHT_GAP_MS: i64 = 10_000;
/// The same while enemies are still fighting, as a boss can be out of reach, or
/// when one of them comes back.
const ENGAGED_GAP_MS: i64 = 60_000;
/// Enemies may come back, or the next wave appear, this soon after the last one left.
const RELEASE_MS: i64 = 5_000;
/// The game lists the enemies fighting every second: beyond this, it has stopped.
const LISTED_MS: i64 = 3_000;
const KEPT_FIGHTS: usize = 20;
const REMEMBERED_HITS: usize = 512;
/// An action this shortly before the first hit belongs to the fight.
const OPENING_MS: i64 = 8_000;
/// The hit that starts a DPS test's timer comes at most this long before it.
const TRIGGER_MS: i64 = 1_000;
/// Shots further apart than this do not belong to the same string.
const STRING_MS: i64 = 1_000;
/// Shots in a string, for those that have to be counted: Clorinde's.
const STRING_STEPS: u8 = 3;
const KEPT_CASTS: usize = 128;
/// What proves that a skill is held comes within this time.
const HOLD_MS: i64 = 1_500;
/// Beyond this, in metres, the character is far from the enemy.
const FAR: f32 = 8.0;

fn sum(hits: &[Hit]) -> f64 {
    hits.iter().fold(0.0, |sum, h| sum + f64::from(h.damage))
}

pub type EntityId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Avatar(u64),
    Monster(u64),
    /// Summon, projectile, trap… and the entity that placed it.
    Gadget {
        owner: Option<EntityId>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub kind: Kind,
    pub level: Option<u64>,
    pub hp: Option<f32>,
    pub max_hp: Option<f32>,
    /// As told by the server, in `gear::RESISTS` order: 0.1 is 10%. What the
    /// team's effects take away is not in the packets.
    #[serde(default)]
    pub resists: Option<[f32; 8]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// Unix milliseconds.
    pub at: i64,
    pub attacker: EntityId,
    /// The attacker, or whoever placed it.
    pub owner: EntityId,
    pub source: Source,
    /// Dealt by one of the character's summons.
    pub indirect: bool,
    pub target: EntityId,
    pub damage: f32,
    pub crit: bool,
    pub element: Element,
    pub origin: Origin,
    /// Hash of the effect's internal name, see `origins::hash`.
    pub ability: Option<u64>,
    /// Type of the summon or projectile that hit.
    pub gadget: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Avatar {
        entity: EntityId,
        avatar: u64,
        /// False for other players' characters.
        team: bool,
    },
    Monster(u64),
    /// An enemy hurt by its own effect, such as a broken boss shield.
    SelfInflicted,
    /// The environment, and reactions whose owner the game did not tell: it then names
    /// the world or the target itself.
    Unattributed,
}

impl Source {
    pub fn entity(self) -> Option<EntityId> {
        match self {
            Self::Avatar { entity, .. } => Some(entity),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Element {
    Physical,
    Pyro,
    Hydro,
    Dendro,
    Electro,
    Cryo,
    Anemo,
    Geo,
    Other(u64),
}

impl Element {
    fn new(id: u64) -> Self {
        match id {
            0 => Self::Physical,
            1 => Self::Pyro,
            2 => Self::Hydro,
            3 => Self::Dendro,
            4 => Self::Electro,
            5 => Self::Cryo,
            7 => Self::Anemo,
            8 => Self::Geo,
            other => Self::Other(other),
        }
    }

    /// "pyro", as in the data files, the images and gcsim. `None` without an element.
    pub fn key(self) -> Option<&'static str> {
        Some(match self {
            Self::Pyro => "pyro",
            Self::Hydro => "hydro",
            Self::Dendro => "dendro",
            Self::Electro => "electro",
            Self::Cryo => "cryo",
            Self::Anemo => "anemo",
            Self::Geo => "geo",
            Self::Physical | Self::Other(_) => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Move {
    /// Attack button pressed, whether or not a hit comes out.
    Press,
    /// Hit of an attack string, starting at 1.
    Normal(u8),
    Charged,
    Plunge,
    Skill,
    Burst,
    Dash,
    Jump,
}

/// What the player does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cast {
    pub at: i64,
    pub avatar: u64,
    pub kind: Move,
    /// A burst that costs energy: the press may have done nothing.
    pub paid: bool,
    /// The game's skill ID, for a button pressed.
    pub skill: Option<u64>,
    /// A skill proved to be held. Otherwise it was tapped, or it cannot be told.
    #[serde(default)]
    pub held: bool,
}

/// A reaction triggered on an enemy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Triggered {
    pub at: i64,
    pub source: Source,
    pub target: EntityId,
    pub reaction: Reaction,
}

/// An element put on an enemy, without a reaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub at: i64,
    pub source: Source,
    pub target: EntityId,
    pub element: Element,
}

/// How far a character is from the nearest enemy.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Distance {
    pub at: i64,
    pub avatar: u64,
    pub meters: f32,
}

/// The timer of a DPS test in the Miliastra Wonderland, which starts before the first
/// hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    /// Unix milliseconds.
    pub start: i64,
    /// `None` while it runs.
    pub stop: Option<Stop>,
    /// Last time it was seen running, hits or not.
    #[serde(skip)]
    pub now: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    /// Time counted by the game, in milliseconds.
    pub elapsed: i64,
    /// Last hit the game counted.
    pub last_hit: i64,
}

impl Timer {
    fn new(start: i64) -> Self {
        Self {
            start,
            stop: None,
            now: None,
        }
    }
}

/// What the figures on display count, as chosen in the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// What the enemies' shields took.
    pub shields: bool,
    /// The game's timer, for the fights that have one.
    pub timer: bool,
}

/// A fight: hits dealt to enemies, then hits taken by the team.
///
/// Written as it is by `fight_store`. A field added here is covered by
/// `serde(default)`; one added to `Hit`, `Cast`, `Entity` or `Distance` needs its own,
/// or the fights already saved can no longer be read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fight {
    pub hits: Vec<Hit>,
    pub taken: Vec<Hit>,
    /// Damage enemies deal to themselves, left out of the team's totals.
    pub self_inflicted: Vec<Hit>,
    /// What the enemies' shields took, as told by the packets: no HP was lost, so
    /// only `tally` counts it, on demand.
    pub absorbed: Vec<Hit>,
    /// Enemies hit, with up-to-date HP.
    pub enemies: BTreeMap<EntityId, Entity>,
    /// Game mode at the first hit.
    pub endgame: Option<Endgame>,
    /// Team characters at the first hit, in order.
    pub team: Vec<u64>,
    /// Actions performed, including just before the first hit.
    pub casts: Vec<Cast>,
    /// Distance from the active character to the nearest enemy, each time it
    /// changes.
    pub distances: Vec<Distance>,
    /// Reactions, as told by the player's client: without those of other players.
    pub reactions: Vec<Triggered>,
    /// Elements applied, told the same way.
    pub applications: Vec<Applied>,
    /// Effects that change the stats of the team and of the enemies, in order of start.
    pub buffs: Vec<Buff>,
    /// The character played, each time it changes.
    pub field: Vec<(i64, EntityId)>,
    /// The player's characters, by entity.
    pub own: BTreeMap<EntityId, u64>,
    /// The team's gear when the fight started: it may change later.
    pub gear: Option<Roster>,
    pub timer: Option<Timer>,
}

/// Totals for one source of damage.
#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub source: Source,
    pub damage: f64,
    pub hits: usize,
    pub crits: usize,
    pub best: f32,
    /// Damage by origin, highest first.
    pub origins: Vec<(Origin, f64)>,
}

impl Share {
    /// Without any damage yet.
    pub fn new(source: Source) -> Self {
        Self {
            source,
            damage: 0.0,
            hits: 0,
            crits: 0,
            best: 0.0,
            origins: Vec::new(),
        }
    }
}

impl Fight {
    pub fn total(&self) -> f64 {
        sum(&self.hits)
    }

    pub fn total_taken(&self) -> f64 {
        sum(&self.taken)
    }

    pub fn total_self_inflicted(&self) -> f64 {
        sum(&self.self_inflicted)
    }

    pub fn total_absorbed(&self) -> f64 {
        sum(&self.absorbed)
    }

    /// Milliseconds spent far from every enemy, between the first and last hit.
    /// `None` if positions were not recorded.
    pub fn away(&self) -> Option<i64> {
        let (start, end) = (self.hits.first()?.at, self.hits.last()?.at);
        self.distances.first()?;
        let next = self.distances.iter().skip(1).map(|d| d.at);
        let spans = self.distances.iter().zip(next.chain([end]));
        let far = spans.filter(|(d, _)| d.meters > FAR);
        Some(
            far.map(|(d, to)| (to.min(end) - d.at.max(start)).max(0))
                .sum(),
        )
    }

    /// Takes out everything from this moment on, as another fight. What was done just
    /// before belongs to both.
    fn split_off(&mut self, at: i64) -> Self {
        let from = |hits: &mut Vec<Hit>| hits.split_off(hits.partition_point(|h| h.at < at));
        let mut next = Self {
            hits: from(&mut self.hits),
            taken: from(&mut self.taken),
            self_inflicted: from(&mut self.self_inflicted),
            absorbed: from(&mut self.absorbed),
            enemies: self.enemies.clone(),
            endgame: self.endgame,
            team: self.team.clone(),
            casts: self.casts.clone(),
            distances: self.distances.clone(),
            reactions: self.reactions.clone(),
            applications: self.applications.clone(),
            buffs: self.buffs.clone(),
            field: self.field.clone(),
            own: self.own.clone(),
            gear: self.gear.clone(),
            timer: None,
        };
        next.casts.retain(|c| at - c.at <= OPENING_MS);
        // The last distance before still holds.
        let known = next.distances.partition_point(|d| d.at <= at);
        next.distances.drain(..known.saturating_sub(1));
        next.reactions.retain(|r| r.at >= at);
        next.applications.retain(|a| a.at >= at);
        next.buffs.retain(|b| b.end.is_none_or(|end| end > at));
        let known = next.field.partition_point(|(since, _)| *since <= at);
        next.field.drain(..known.saturating_sub(1));
        let hit: HashSet<EntityId> = [&next.hits, &next.absorbed, &next.self_inflicted]
            .into_iter()
            .flatten()
            .map(|h| h.target)
            .collect();
        next.enemies.retain(|id, _| hit.contains(id));
        self.casts.retain(|c| c.at < at);
        self.distances.retain(|d| d.at < at);
        self.reactions.retain(|r| r.at < at);
        self.applications.retain(|a| a.at < at);
        self.buffs.retain(|b| b.at < at);
        self.field.retain(|(since, _)| *since < at);
        next
    }

    pub fn started(&self) -> Option<i64> {
        self.hits.first().map(|h| h.at)
    }

    /// Totals per character, highest damage first.
    pub fn shares(&self) -> Vec<Share> {
        self.tally(Count::default()).shares()
    }

    /// The same for what the enemies' shields took.
    pub fn absorbed_shares(&self) -> Vec<Share> {
        shares(self.absorbed.iter())
    }

    pub fn tally(&self, count: Count) -> Tally<'_> {
        let timer = self.timer.filter(|_| count.timer);
        let last = timer.and_then(|t| t.stop).map_or(i64::MAX, |s| s.last_hit);
        let counted = |hits: &'_ [Hit]| hits.partition_point(|h| h.at <= last);
        let absorbed: &[Hit] = if count.shields { &self.absorbed } else { &[] };
        Tally {
            hits: &self.hits[..counted(&self.hits)],
            absorbed: &absorbed[..counted(absorbed)],
            timer,
        }
    }

    /// From the first to the last hit that took HP, at least one second.
    pub fn seconds(&self) -> f64 {
        self.tally(Count::default()).seconds()
    }

    pub fn dps(&self) -> f64 {
        self.tally(Count::default()).dps()
    }

    /// How many times each character triggered each reaction: team order, then the
    /// rest; most frequent reaction first.
    pub fn reaction_counts(&self) -> Vec<(Source, Vec<(Reaction, usize)>)> {
        let mut counts: Vec<(Source, Vec<(Reaction, usize)>)> = Vec::new();
        for triggered in &self.reactions {
            let index = counts.iter().position(|(s, _)| *s == triggered.source);
            let index = index.unwrap_or_else(|| {
                counts.push((triggered.source, Vec::new()));
                counts.len() - 1
            });
            let own = &mut counts[index].1;
            match own.iter_mut().find(|(r, _)| *r == triggered.reaction) {
                Some((_, count)) => *count += 1,
                None => own.push((triggered.reaction, 1)),
            }
        }
        for (_, own) in &mut counts {
            own.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        }
        counts.sort_by_key(|(source, _)| match source {
            Source::Avatar { avatar, .. } => {
                let place = self.team.iter().position(|a| a == avatar);
                place.unwrap_or(self.team.len())
            }
            _ => usize::MAX,
        });
        counts
    }

    /// Enemies hit, most recent first.
    pub fn targets(&self) -> Vec<EntityId> {
        let mut targets = Vec::new();
        for hit in self.hits.iter().rev() {
            if !targets.contains(&hit.target) {
                targets.push(hit.target);
            }
        }
        targets
    }

    /// First hit, dealt or taken.
    fn first_at(&self) -> Option<i64> {
        let lists = [
            &self.hits,
            &self.taken,
            &self.self_inflicted,
            &self.absorbed,
        ];
        lists.iter().filter_map(|hits| Some(hits.first()?.at)).min()
    }

    fn all_dead(&self) -> bool {
        !self.enemies.is_empty() && self.enemies.values().all(|e| e.hp == Some(0.0))
    }

    pub fn last_at(&self) -> Option<i64> {
        let last = |hits: &[Hit]| hits.last().map(|h| h.at);
        last(&self.hits)
            .max(last(&self.taken))
            .max(last(&self.self_inflicted))
            .max(last(&self.absorbed))
    }
}

/// What the team dealt in a fight, see `Fight::tally`.
#[derive(Clone, Copy)]
pub struct Tally<'a> {
    hits: &'a [Hit],
    /// Empty when what shields took does not count.
    absorbed: &'a [Hit],
    timer: Option<Timer>,
}

impl<'a> Tally<'a> {
    /// In no particular order.
    pub fn hits(self) -> impl Iterator<Item = &'a Hit> {
        self.hits.iter().chain(self.absorbed)
    }

    pub fn total(self) -> f64 {
        sum(self.hits) + sum(self.absorbed)
    }

    fn first_at(self) -> Option<i64> {
        let first = |hits: &[Hit]| hits.first().map(|h| h.at);
        let firsts = [first(self.hits), first(self.absorbed)];
        firsts.into_iter().flatten().min()
    }

    /// Counted on the game's timer rather than from the first to the last hit.
    pub fn timed(self) -> bool {
        self.timer.is_some()
    }

    pub fn start(self) -> Option<i64> {
        self.timer.map(|t| t.start).or_else(|| self.first_at())
    }

    fn last_at(self) -> Option<i64> {
        let last = |hits: &[Hit]| hits.last().map(|h| h.at);
        last(self.hits).max(last(self.absorbed))
    }

    /// From the first to the last hit dealt, or on the game's timer; at least one
    /// second.
    pub fn seconds(self) -> f64 {
        let stop = self.timer.and_then(|t| t.stop);
        let elapsed = match (stop, self.start(), self.last_at()) {
            (Some(stop), ..) => stop.elapsed,
            (None, Some(start), Some(last)) => {
                let now = self.timer.and_then(|t| t.now);
                now.map_or(last, |now| now.max(last)) - start
            }
            _ => return 0.0,
        };
        (elapsed as f64 / 1000.0).max(1.0)
    }

    pub fn dps(self) -> f64 {
        if self.first_at().is_none() {
            return 0.0;
        }
        self.total() / self.seconds()
    }

    pub fn best(self) -> Option<&'a Hit> {
        self.hits().max_by(|a, b| a.damage.total_cmp(&b.damage))
    }

    /// Damage grouped into slices of `step` milliseconds.
    pub fn timeline(self, step: i64) -> Vec<f64> {
        self.timeline_where(step, |_| true)
    }

    /// The same slices, with only the damage of some sources.
    pub fn timeline_where(self, step: i64, keep: impl Fn(Source) -> bool) -> Vec<f64> {
        let Some(start) = self.start() else {
            return Vec::new();
        };
        let mut slices = Vec::new();
        for hit in self.hits() {
            let slice = ((hit.at - start).max(0) / step.max(1)) as usize;
            if slices.len() <= slice {
                slices.resize(slice + 1, 0.0);
            }
            if keep(hit.source) {
                slices[slice] += f64::from(hit.damage);
            }
        }
        slices
    }

    /// Totals per character, highest damage first.
    pub fn shares(self) -> Vec<Share> {
        shares(self.hits())
    }

    /// DPS over the last `window` milliseconds before `now`.
    pub fn recent_dps(self, now: i64, window: i64) -> f64 {
        let recent = |hits: &[Hit]| -> f64 {
            let recent = hits.iter().rev().take_while(|h| now - h.at <= window);
            recent.map(|h| f64::from(h.damage)).sum()
        };
        let damage = recent(self.hits) + recent(self.absorbed);
        // At the very start, the window is not full yet.
        let elapsed = self.start().map_or(window, |at| now - at);
        damage * 1000.0 / elapsed.clamp(1000, window) as f64
    }
}

fn shares<'a>(hits: impl Iterator<Item = &'a Hit>) -> Vec<Share> {
    let mut shares: Vec<Share> = Vec::new();
    for hit in hits {
        let index = shares.iter().position(|s| s.source == hit.source);
        let index = index.unwrap_or_else(|| {
            shares.push(Share::new(hit.source));
            shares.len() - 1
        });
        let share = &mut shares[index];
        share.damage += f64::from(hit.damage);
        share.hits += 1;
        share.crits += usize::from(hit.crit);
        share.best = share.best.max(hit.damage);
        match share.origins.iter_mut().find(|(o, _)| *o == hit.origin) {
            Some((_, damage)) => *damage += f64::from(hit.damage),
            None => share.origins.push((hit.origin, f64::from(hit.damage))),
        }
    }
    for share in &mut shares {
        share.origins.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    shares.sort_by(|a, b| b.damage.total_cmp(&a.damage));
    shares
}

#[derive(Clone, Debug, Default)]
pub struct Combat {
    pub entities: HashMap<EntityId, Entity>,
    /// Team entities, in order.
    pub team: Vec<EntityId>,
    /// Character currently played.
    pub on_field: Option<u64>,
    /// Current game mode, to keep up to date from `Tracker`.
    pub endgame: Option<Endgame>,
    /// In the Wonderland's lobby, where the "team" is everyone around: the players'
    /// avatars, not their characters.
    lobby: bool,
    /// The Wonderland's DPS test the player is in.
    dps_test: Option<&'static DpsTest>,
    /// Start of that test's timer, until the first hit.
    timer: Option<i64>,
    /// Last entity to appear for each monster.
    latest: HashMap<u64, EntityId>,
    /// Every entity that has been in the team since login.
    own: HashSet<EntityId>,
    /// Hash of each effect, by caster and number.
    abilities: HashMap<(EntityId, u64), u64>,
    /// Amounts of these effects, by hash of their name.
    params: HashMap<(EntityId, u64), HashMap<u64, f32>>,
    /// Amounts shared by the effects of an entity, and when they were told.
    shared_params: HashMap<(EntityId, u64), (f32, i64)>,
    /// What is on characters and enemies now, in a fight or not.
    buffs: Vec<Buff>,
    /// Those of these effects that add something to the hits themselves.
    givers: Vec<Giver>,
    /// The account's characters, by the game's number for each one it owns.
    characters: HashMap<u64, u64>,
    /// Latest stats of these characters, buffs included, by the game's number.
    stats: HashMap<u64, HashMap<u64, f32>>,
    /// The entity played, and since when.
    active: Option<(i64, EntityId)>,
    /// For `analyze`, when set: effect, step, then what the packets say it changes and what
    /// the game's data gives.
    pub compared: Option<Vec<(u64, u64, Stats, Stats)>>,
    /// Origin of projectiles and summons.
    made_by: HashMap<EntityId, Made>,
    /// Who owns the damage of a reaction that lasts, by enemy.
    reaction_owners: HashMap<(EntityId, Reaction), EntityId>,
    /// The current or last fight is over.
    pub fights: VecDeque<Fight>,
    /// Actions performed outside a fight, for the next one.
    early_casts: VecDeque<Cast>,
    /// Last known position and state of each entity.
    places: HashMap<EntityId, ([f32; 3], u64)>,
    /// Last team character to have moved.
    mover: Option<EntityId>,
    end: End,
    engaged: Engaged,
    seen: VecDeque<Seen>,
}

/// A step of an effect whose bonuses can change while it runs.
#[derive(Clone, Copy, Debug)]
struct Giver {
    target: EntityId,
    /// The game's number for it on that target.
    number: u64,
    caster: EntityId,
    /// Number of the effect on its caster.
    ability: Option<u64>,
    source: Source,
    effect: u64,
    step: u64,
}

/// What created a projectile or a summon.
#[derive(Clone, Copy, Debug)]
struct Made {
    origin: Option<Origin>,
    /// Hash of the effect that created it.
    ability: Option<u64>,
    /// The game's type of object.
    kind: Option<u64>,
}

/// Whether the last fight is over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum End {
    #[default]
    Running,
    /// It goes on if the same enemy, or the next wave, turns up.
    Quiet,
    /// The next hit opens a new one.
    Final,
}

/// Whether enemies are fighting, as last told by the game.
#[derive(Clone, Copy, Debug, Default)]
enum Engaged {
    #[default]
    Unknown,
    Yes {
        at: i64,
    },
    No {
        since: i64,
    },
}

/// Identical in the hit sent and in the copy the server sends back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HitKey {
    attacker: EntityId,
    target: EntityId,
    stamp: Option<u64>,
    serial: Option<u64>,
    damage: u32,
}

/// A hit already counted, to recognize its copy and correct it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    key: HitKey,
    at: i64,
    damage: f32,
    absorbed: f32,
    /// The server sent it back.
    confirmed: bool,
}

impl Combat {
    /// True if the command is about combat: the display needs a refresh.
    pub fn command(&mut self, at: i64, id: u16, message: &[u8]) -> bool {
        self.settle(at);
        let Some(command) = protocol::current().identify(id) else {
            return false;
        };
        match command {
            Command::Scene => {
                // Entering, leaving or restarting: the next hit opens a fight.
                self.end = End::Final;
                self.engaged = Engaged::Unknown;
                self.early_casts.clear();
                self.places.clear();
                // Enemies stay behind. The team's go when it is sent again.
                self.forget_buffs(|_, kind| matches!(kind, Some(Kind::Monster(_))));
                self.mover = None;
                self.lobby = false;
                self.leave_stage();
                return false;
            }
            Command::Avatars => {
                let mut roster = Roster::default();
                if roster.command(at, id, message) {
                    let characters = &roster.characters;
                    self.characters = characters.iter().map(|c| (c.guid, c.avatar)).collect();
                    let stats = |c: &Character| {
                        let stats = c.stats.iter().map(|(id, v)| (u64::from(*id), *v));
                        (c.avatar, stats.collect())
                    };
                    self.stats = characters.iter().map(stats).collect();
                }
                return false;
            }
            Command::Wonderland => {
                let wonderland = &protocol::current().wonderland;
                let state = Message::new(message).and_then(|m| m.int(wonderland.state));
                self.lobby = state == Some(wonderland.lobby);
                self.leave_stage();
                // The next team comes at the end of the loading screen.
                self.team.clear();
                self.on_field = None;
                return true;
            }
            Command::Union
            | Command::Combat
            | Command::Engaged
            | Command::Appear
            | Command::LocalGadget
            | Command::Abilities
            | Command::Reaction
            | Command::Team
            | Command::Props
            | Command::Stats
            | Command::Stage
            | Command::Loading
            | Command::StageTimer
            | Command::Cast => {}
            _ => return false,
        }
        let Some(message) = Message::new(message) else {
            return false;
        };
        self.dispatch(at, command, message);
        true
    }

    /// Call when the game is closed: entity IDs are no longer valid.
    pub fn reset(&mut self) {
        self.leave_stage();
        self.split();
        *self = Self {
            fights: std::mem::take(&mut self.fights),
            ..Self::default()
        };
    }

    /// The last of these monsters to appear.
    pub fn latest(&self, monsters: &[u64]) -> Option<&Entity> {
        let ids = monsters.iter().filter_map(|m| self.latest.get(m));
        self.entities.get(ids.max()?)
    }

    /// Team characters, in order.
    pub fn team_avatars(&self) -> Vec<u64> {
        let avatar = |id: &EntityId| match self.kind(*id) {
            Some(Kind::Avatar(avatar)) => Some(avatar),
            _ => None,
        };
        self.team.iter().filter_map(avatar).collect()
    }

    /// Keeps the team's gear with the fight that just started. Call after each
    /// command.
    pub fn keep_gear(&mut self, roster: &Roster) {
        if let Some(fight) = self.fights.back_mut()
            && fight.gear.is_none()
            && fight.last_at().is_some()
            && !fight.team.is_empty()
        {
            fight.gear = Some(roster.only(&fight.team));
        }
    }

    /// Decides whether the current fight is over. Call regularly.
    pub fn settle(&mut self, at: i64) {
        // The game waits for the next hit as long as its timer runs.
        if let Some(timer) = self.running_timer() {
            timer.now = Some(at);
            return;
        }
        let Some(fight) = self.fights.back() else {
            return;
        };
        let (Some(first), Some(last)) = (fight.first_at(), fight.last_at()) else {
            return;
        };
        if self.end == End::Quiet && fight.endgame != self.endgame {
            self.end = End::Final;
        }
        if self.end != End::Running {
            return;
        }
        let idle = at - last;
        let over = match self.engaged {
            Engaged::Yes { at: listed } if at - listed <= LISTED_MS => idle > ENGAGED_GAP_MS,
            // Paused, as on a victory screen: the game only tells the end afterwards.
            Engaged::Yes { at: listed } if listed >= first && fight.all_dead() => {
                at - listed.max(last) > RELEASE_MS
            }
            Engaged::No { since } if since >= first => {
                at - since > RELEASE_MS || idle > FIGHT_GAP_MS
            }
            _ => idle > FIGHT_GAP_MS,
        };
        if over {
            self.end = End::Quiet;
        }
    }

    /// The timer of the DPS test going on.
    fn running_timer(&mut self) -> Option<&mut Timer> {
        self.dps_test?;
        let timer = self.fights.back_mut()?.timer.as_mut()?;
        timer.stop.is_none().then_some(timer)
    }

    /// A DPS test is on: its duration changes without any hit.
    pub fn timing(&self) -> bool {
        let timer = self.fights.back().and_then(|f| f.timer);
        self.dps_test.is_some() && timer.is_some_and(|t| t.stop.is_none())
    }

    /// The last fight is over, as of the last call to `settle`. It may still
    /// resume.
    pub fn over(&self) -> bool {
        self.end != End::Running
    }

    /// Continues a fight thought to be over, if one of these monsters was not
    /// done with, or if this is the next wave in the same place. `avatar`: who is
    /// fighting, if known.
    fn resume(&mut self, at: i64, monsters: &[EntityId], avatar: Option<u64>) {
        let team = self.team_avatars();
        let Some(fight) = self.fights.back() else {
            return;
        };
        let Some(last) = fight.last_at().filter(|_| self.end == End::Quiet) else {
            return;
        };
        let soon = at - last <= ENGAGED_GAP_MS;
        let mut back = monsters.iter().filter_map(|id| {
            let (then, now) = (fight.enemies.get(id)?, self.entities.get(id)?);
            (then.hp != Some(0.0) && then.kind == now.kind).then_some((then, now))
        });
        let same_enemy = back.clone().any(|(then, now)| !now.healed_since(then));
        // It gave up and went back to full HP: fighting it again is a new try.
        let new_try = !same_enemy && back.next().is_some();
        // Each half of an Abyss chamber has its own team.
        let same_team = fight.team == team && avatar.is_none_or(|a| team.contains(&a));
        let next_wave = !monsters.is_empty()
            && same_team
            && match self.endgame {
                Some(Endgame::Abyss { .. }) => true,
                Some(Endgame::Theater) => soon,
                _ => false,
            };
        if next_wave || (soon && same_enemy) {
            self.end = End::Running;
            // What the game said before is about the pause that just ended.
            self.engaged = Engaged::Unknown;
            let casts = std::mem::take(&mut self.early_casts);
            if let Some(fight) = self.fights.back_mut() {
                fight.casts.extend(casts);
            }
        } else if new_try {
            self.end = End::Final;
        }
    }

    /// Enemies are gone, even if the fight may still go on.
    fn released(&self) -> bool {
        let first = self.fights.back().and_then(Fight::first_at);
        let gone =
            matches!(self.engaged, Engaged::No { since } if first.is_some_and(|f| since >= f));
        self.end == End::Quiet || gone
    }

    /// What the player is doing now: the fight going on, or the actions that will
    /// open the next one.
    pub fn attempt(&self, now: i64) -> Option<Cow<'_, Fight>> {
        let last = self.fights.back();
        if let Some(fight) = last.filter(|f| !self.over() && f.last_at().is_some()) {
            return Some(Cow::Borrowed(fight));
        }
        let early = self.early_casts.iter();
        let casts: Vec<Cast> = early
            .filter(|c| now - c.at <= OPENING_MS)
            .copied()
            .collect();
        (!casts.is_empty()).then(|| {
            Cow::Owned(Fight {
                casts,
                ..Fight::default()
            })
        })
    }

    /// Fights that are over and dealt damage, latest first.
    pub fn finished(&self) -> impl Iterator<Item = &Fight> {
        let going_on = usize::from(!self.over());
        let newest = self.fights.iter().enumerate().rev();
        let last = self.fights.len();
        newest
            .filter(move |(i, _)| i + going_on < last)
            .map(|(_, fight)| fight)
            .filter(|f| !f.hits.is_empty())
    }

    /// Ends the current fight: the next hit opens a new one.
    pub fn split(&mut self) {
        if self.fights.back().is_some_and(|f| f.last_at().is_some()) {
            self.push_fight();
        }
    }

    #[expect(clippy::too_many_lines, reason = "older than the limit")]
    fn dispatch(&mut self, at: i64, command: Command, message: Message) {
        let p = protocol::current();
        match command {
            Command::Union => {
                for (id, body) in p.open(p.union.command, message.bytes()) {
                    if let (Some(inner), Some(body)) = (p.identify(id), Message::new(body)) {
                        self.dispatch(at, inner, body);
                    }
                }
            }
            Command::Combat => {
                for entry in message.messages(p.combat.entry) {
                    let Some(data) = entry.message(p.combat.data) else {
                        continue;
                    };
                    let kind = entry.int(p.combat.kind);
                    if kind == Some(p.combat.motion) {
                        self.motion(at, data);
                    } else if kind == Some(p.combat.hit)
                        && let Some(result) = data.message(p.hit.result)
                    {
                        self.hit(at, result);
                    }
                }
            }
            Command::Engaged => {
                let monsters = message.ints(p.engaged.monster);
                self.resume(at, &monsters, None);
                let any = !monsters.is_empty();
                self.engaged = match self.engaged {
                    _ if any => Engaged::Yes { at },
                    Engaged::No { since } => Engaged::No { since },
                    _ => Engaged::No { since: at },
                };
            }
            Command::Appear => {
                for entity in message.messages(p.appear.entity) {
                    let Some(id) = self.entity(entity) else {
                        continue;
                    };
                    // Only the active character appears; in co-op, other
                    // players' characters do too.
                    if !self.lobby
                        && let Some(Kind::Avatar(avatar)) = self.kind(id)
                        && (self.team.is_empty() || self.team_avatars().contains(&avatar))
                    {
                        self.on_field = Some(avatar);
                        self.active = Some((at, id));
                        if let Some(fight) = running(&mut self.fights, self.end) {
                            fight.field.push((at, id));
                        }
                    }
                }
            }
            Command::LocalGadget => self.local_gadget(at, message),
            Command::Abilities => {
                for entry in message.messages(p.abilities.entry) {
                    if let Some(entity) = entry.int(p.abilities.entity)
                        && let Some(data) = entry.message(p.abilities.data)
                        && let Some(added) = data.message(p.abilities.added)
                    {
                        self.ability(entity, added);
                    }
                }
            }
            Command::Reaction => {
                for entry in message.messages(p.reaction.entry) {
                    let Some(target) = entry.int(p.reaction.target) else {
                        continue;
                    };
                    let data = entry.message(p.reaction.data);
                    let kind = entry.int(p.reaction.kind);
                    if kind == Some(p.effect.kind) {
                        self.buff(at, target, entry, data);
                        self.effect_step(at, target, entry, data);
                    } else if kind.is_some_and(|kind| {
                        let a = &p.ability;
                        [a.changed_param, a.all_params, a.shared_param].contains(&kind)
                    }) {
                        self.change_params(at, target, kind, entry, data);
                    } else if let Some(data) = data {
                        if kind == Some(p.reaction.triggered) {
                            self.reaction(at, target, data);
                        } else if kind == Some(p.reaction.owned) {
                            self.own_reaction(target, data);
                        }
                    }
                }
            }
            Command::Cast => self.press(at, message),
            Command::Stage => {
                let id = message
                    .message(p.stage.info)
                    .and_then(|m| m.int(p.stage.id));
                self.enter_stage(id);
            }
            Command::Loading => {
                let id = p.loading.stage(message);
                if id.is_some() {
                    self.enter_stage(id);
                }
            }
            Command::StageTimer => self.stage_timer(at, message),
            Command::Team if self.lobby => {}
            Command::Team => {
                let team: Vec<EntityId> = message
                    .messages(p.team.member)
                    .filter_map(|m| self.entity(m.message(p.team.entity)?))
                    .collect();
                if !team.is_empty() {
                    let sorted = |mut team: Vec<u64>| {
                        team.sort_unstable();
                        team
                    };
                    let before = sorted(self.team_avatars());
                    self.own.extend(&team);
                    self.team = team;
                    // The game only allows it out of combat. While a fight goes on,
                    // it is the first news of the team, late.
                    let changed = !before.is_empty() && before != sorted(self.team_avatars());
                    if changed && self.released() {
                        self.end = End::Final;
                    }
                    // The game puts their effects back, without a word on the old ones.
                    self.forget_buffs(|_, kind| !matches!(kind, Some(Kind::Monster(_))));
                    self.claim_early_hits();
                }
            }
            Command::Props => self.changed_props(message),
            Command::Stats => self.changed_stats(message),
            _ => {}
        }
    }

    fn enter_stage(&mut self, id: Option<u64>) {
        let mut tests = protocol::current().stage.dps_tests.iter();
        let test = tests.find(|test| Some(test.id) == id);
        // Announced several times.
        if test.map(|t| t.id) != self.dps_test.map(|t| t.id) {
            self.leave_stage();
            self.dps_test = test;
        }
    }

    fn leave_stage(&mut self) {
        // Its stop will never come: back to the last hit.
        if let Some(timer) = self.running_timer() {
            timer.now = None;
        }
        self.dps_test = None;
        self.timer = None;
    }

    /// Each start of a DPS test's timer opens a new fight, with the hit that started
    /// it if there is one.
    fn stage_timer(&mut self, at: i64, message: Message) {
        let p = &protocol::current().stage_timer;
        let (Some(test), Some(timer)) = (self.dps_test, message.message(p.timer)) else {
            return;
        };
        let key = timer.message(p.key).and_then(|key| key.int(p.key_id));
        if key != Some(test.timer) || message.int(p.owner) != Some(p.stage) {
            return;
        }
        let state = timer.int(p.state);
        if state == Some(p.started) {
            let last = self.fights.back().and_then(|f| f.timer);
            // Otherwise it may only be the end of a pause, which was never seen.
            if last.is_none_or(|t| t.stop.is_some()) {
                let hit = self.last_confirmed().filter(|_| test.on_hit);
                let trigger = hit.filter(|hit| at - hit <= TRIGGER_MS);
                let timer = Timer::new(at);
                if !trigger.is_some_and(|hit| self.split_from(hit, timer)) {
                    self.split();
                    self.timer = Some(at);
                }
            }
        } else if state == Some(p.stopped) {
            self.timer = None;
            // The game only counts what the server confirmed before the stop.
            let last_hit = self.last_confirmed().unwrap_or(at);
            let last = self.fights.back_mut().and_then(|f| f.timer.as_mut());
            if let Some(running) = last.filter(|t| t.stop.is_none()) {
                let elapsed = timer.int(p.elapsed).map(u64::cast_signed);
                running.stop = Some(Stop {
                    elapsed: elapsed.unwrap_or(at - running.start),
                    last_hit,
                });
            }
        }
    }

    /// When the last hit confirmed by the server was dealt.
    fn last_confirmed(&self) -> Option<i64> {
        let seen = self.seen.iter().rev().find(|seen| seen.confirmed);
        seen.map(|seen| seen.at)
    }

    /// Times the hits dealt since then, in a fight of their own. False if there are
    /// none.
    fn split_from(&mut self, at: i64, timer: Timer) -> bool {
        let Some(fight) = self.fights.back_mut() else {
            return false;
        };
        if fight.last_at().is_none_or(|last| last < at) {
            return false;
        }
        if fight.first_at().is_some_and(|first| first >= at) {
            fight.timer = Some(timer);
            return true;
        }
        let mut next = fight.split_off(at);
        next.timer = Some(timer);
        self.fights.push_back(next);
        if self.fights.len() > KEPT_FIGHTS {
            self.fights.pop_front();
        }
        true
    }

    /// A projectile or summon created by the game itself.
    fn local_gadget(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        let Some(id) = message.int(p.local_gadget.id) else {
            return;
        };
        let owner = message.int(p.local_gadget.owner);
        let kind = message.int(p.local_gadget.kind);
        let ability = message
            .message(p.local_gadget.ability)
            .and_then(|name| name.int(p.ability.name_hash));
        // An object of unknown origin keeps its creator's.
        let origin = ability
            .and_then(origins::ability)
            .or_else(|| origins::gadget(kind?))
            .or_else(|| self.made_by.get(&owner?)?.origin);
        let made = Made {
            origin,
            ability,
            kind,
        };
        self.made_by.insert(id, made);
        let entity = Entity {
            kind: Kind::Gadget { owner },
            level: None,
            hp: None,
            max_hp: None,
            resists: None,
        };
        self.entities.insert(id, entity);
        if let Some(step) = steps::gadget(kind, ability) {
            self.step(at, owner, step);
        }
    }

    /// A talent button pressed.
    fn press(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        let skill = message.int(p.cast.skill);
        if skill.is_some_and(holds::is_release) {
            return;
        }
        if let Some(cast) = skill.and_then(gear::cast) {
            let team = self.team_avatars();
            if let Some(avatar) = cast.avatars.iter().find(|a| team.contains(a)) {
                let kind = match cast.kind {
                    Origin::Skill => Move::Skill,
                    Origin::Burst => Move::Burst,
                    _ => Move::Press,
                };
                self.cast(Cast {
                    at,
                    avatar: *avatar,
                    kind,
                    paid: kind == Move::Burst && skill.is_some_and(gear::is_main_burst),
                    skill,
                    held: false,
                });
            }
        }
    }

    /// Mostly HP.
    fn changed_stats(&mut self, message: Message) {
        let p = &protocol::current().stats;
        let owned = message.int(p.avatar_guid);
        let Some(avatar) = owned.and_then(|guid| self.characters.get(&guid)) else {
            return;
        };
        let changed = message.messages(p.entry).filter_map(|entry| {
            // A zero value may be omitted.
            Some((entry.int(p.id)?, entry.float(p.value).unwrap_or_default()))
        });
        self.stats.entry(*avatar).or_default().extend(changed);
    }

    fn changed_props(&mut self, message: Message) {
        let p = protocol::current();
        let id = message.int(p.props.entity);
        let released = self.released();
        if let Some(entity) = id.and_then(|id| self.entities.get_mut(&id)) {
            entity.props(message, p.props.prop);
            // It gave up and went home.
            let known = self.fights.back().and_then(|f| f.enemies.get(&id?));
            if released && known.is_some_and(|e| e.kind == entity.kind && entity.healed_since(e)) {
                self.end = End::Final;
            }
            // The game reuses the same ID for the next boss: a finished
            // fight, or a dead enemy, no longer changes.
            let fight = running(&mut self.fights, self.end);
            if let Some(enemy) = fight.and_then(|f| f.enemies.get_mut(&id?))
                && enemy.kind == entity.kind
                && enemy.hp != Some(0.0)
            {
                *enemy = entity.clone();
            }
        }
    }

    /// A hit or a move by the character itself, if it is in the team.
    fn step(&mut self, at: i64, entity: Option<EntityId>, kind: Move) {
        let Some(id) = entity.filter(|id| self.team.contains(id)) else {
            return;
        };
        if let Some(Kind::Avatar(avatar)) = self.kind(id) {
            self.cast(Cast {
                at,
                avatar,
                kind,
                paid: false,
                skill: None,
                held: false,
            });
        }
    }

    fn motion(&mut self, at: i64, data: Message) {
        let p = protocol::current();
        let (Some(id), Some(info)) = (data.int(p.motion.entity), data.message(p.motion.info))
        else {
            return;
        };
        let state = info.int(p.motion.state).unwrap_or_default();
        let before = self.places.get(&id).copied();
        // A zero coordinate is omitted; without a position, the old one still holds.
        let place = match info.message(p.motion.position) {
            Some(place) => [1, 2, 3].map(|axis| place.float(axis).unwrap_or_default()),
            None => match before {
                Some((place, _)) => place,
                None => return,
            },
        };
        self.places.insert(id, (place, state));
        if self.team.contains(&id) {
            self.mover = Some(id);
            if before.map(|(_, state)| state) != Some(state) {
                if state == p.motion.dash {
                    self.step(at, Some(id), Move::Dash);
                } else if state == p.motion.jump {
                    self.step(at, Some(id), Move::Jump);
                }
            }
        }
        self.measure(at);
    }

    /// Records the distance to the nearest enemy of the current fight.
    fn measure(&mut self, at: i64) {
        let Some((here, _)) = self.mover.and_then(|id| self.places.get(&id)).copied() else {
            return;
        };
        let Some(avatar) = self.mover.and_then(|id| match self.kind(id)? {
            Kind::Avatar(avatar) => Some(avatar),
            _ => None,
        }) else {
            return;
        };
        if let Some(fight) = running(&mut self.fights, self.end) {
            let alive = fight.enemies.iter().filter(|(_, e)| e.hp != Some(0.0));
            let distances = alive.filter_map(|(id, _)| {
                let (there, _) = self.places.get(id)?;
                // Height is ignored: some enemies fly.
                Some((here[0] - there[0]).hypot(here[2] - there[2]))
            });
            // Anything that moves gets here: only keep what changed.
            if let Some(nearest) = distances.min_by(f32::total_cmp)
                && nearest.is_finite()
                && fight
                    .distances
                    .last()
                    .is_none_or(|d| (d.avatar, d.meters) != (avatar, nearest))
            {
                fight.distances.push(Distance {
                    at,
                    avatar,
                    meters: nearest,
                });
            }
        }
    }

    fn cast(&mut self, mut cast: Cast) {
        if let Some(fight) = running(&mut self.fights, self.end) {
            cast.count(fight.casts.iter());
            fight.casts.push(cast);
            return;
        }
        cast.count(self.early_casts.iter());
        self.early_casts.push_back(cast);
        if self.early_casts.len() > KEPT_CASTS {
            self.early_casts.pop_front();
        }
    }

    /// An effect starts or ends on a character or an enemy.
    fn buff(&mut self, at: i64, target: EntityId, entry: Message, data: Option<Message>) {
        let p = &protocol::current().effect;
        let head = entry.message(p.head);
        let int = |message: Option<Message>, field| message.and_then(|m| m.int(field));
        let Some(number) = int(head, p.instance) else {
            return;
        };
        // Also when the end of the one before was missed.
        buffs::end(&mut self.buffs, target, number, at);
        self.buffs.retain(|b| b.end.is_none());
        let other = |g: &Giver| (g.target, g.number) != (target, number);
        self.givers.retain(other);
        if let Some(fight) = running(&mut self.fights, self.end) {
            buffs::end(&mut fight.buffs, target, number, at);
        }
        if int(data, p.ended) == Some(1) || !buffs::follows(self.kind(target)) {
            return;
        }
        let caster = int(head, p.caster).unwrap_or(target);
        let ability = int(head, p.number).map(|number| (caster, number));
        let effect = int(data.and_then(|d| d.message(p.effect)), p.effect_hash)
            .or_else(|| self.abilities.get(&ability?).copied());
        // The first step is left out.
        let step = int(head, p.step).unwrap_or_default();
        let told = data.into_iter().flat_map(|d| d.messages(p.property));
        let mut told = told
            .filter_map(|property| {
                let name = property.message(p.property_name)?.int(p.effect_hash)?;
                // A zero value is left out.
                Some((name, property.float(p.property_value).unwrap_or_default()))
            })
            .peekable();
        let computed = effect
            .and_then(|effect| buffs::computed(effect, step, |name| self.amount(ability?, name)));
        let stats = if told.peek().is_some() {
            let told = buffs::told(told);
            if let Some(compared) = &mut self.compared
                && let Some(effect) = effect
                && let Some(computed) = computed
            {
                compared.push((effect, step, told.clone(), computed));
            }
            told
        } else {
            computed.unwrap_or_default()
        };
        let source = if caster == target {
            self.source(target)
        } else {
            self.origin(caster, target).0
        };
        if let Some(effect) = effect.filter(|effect| buffs::has_bonuses(*effect, step)) {
            let giver = Giver {
                target,
                number,
                caster,
                ability: ability.map(|(_, number)| number),
                source,
                effect,
                step,
            };
            self.givers.push(giver);
            self.give(at, giver);
        }
        if stats.is_empty() {
            return;
        }
        let buff = Buff {
            at,
            end: None,
            target,
            number,
            source,
            effect,
            step,
            stats,
            bonus: None,
        };
        self.start_buff(buff);
    }

    fn start_buff(&mut self, buff: Buff) {
        if let Some(fight) = running(&mut self.fights, self.end) {
            buffs::start(&mut fight.buffs, buff.clone());
        }
        buffs::start(&mut self.buffs, buff);
    }

    fn forget_buffs(&mut self, gone: impl Fn(EntityId, Option<Kind>) -> bool) {
        let entities = &self.entities;
        let stays = |target| !gone(target, entities.get(&target).map(|e| e.kind));
        self.buffs.retain(|b| stays(b.target));
        self.givers.retain(|g| stays(g.target));
    }

    /// What an effect adds to the hits themselves, with the amounts known now.
    fn give(&mut self, at: i64, giver: Giver) {
        let Giver { effect, step, .. } = giver;
        let own = giver.caster == giver.target;
        for (stats, limits) in buffs::bonuses(effect, step, at, own, &(&*self, giver)) {
            self.start_buff(Buff {
                at,
                end: None,
                target: giver.target,
                number: giver.number,
                source: giver.source,
                effect: Some(effect),
                step,
                stats,
                bonus: Some(limits),
            });
        }
    }

    /// The same again, for the effects that depend on what has just changed.
    fn give_again(&mut self, at: i64, entity: EntityId, changed: &[u64]) {
        let concerned = |g: &&Giver| {
            let depends = |name: &u64| buffs::depends(g.effect, g.step, *name);
            [g.caster, g.target].contains(&entity) && changed.iter().any(depends)
        };
        let givers: Vec<Giver> = self.givers.iter().filter(concerned).copied().collect();
        for giver in givers {
            let (target, number) = (giver.target, giver.number);
            buffs::end_bonuses(&mut self.buffs, target, number, at);
            if let Some(fight) = running(&mut self.fights, self.end) {
                buffs::end_bonuses(&mut fight.buffs, target, number, at);
            }
            self.give(at, giver);
        }
        self.buffs.retain(|b| b.end.is_none());
    }

    /// An amount used by an effect, known by its caster and number, by hash of its name.
    fn amount(&self, ability: (EntityId, u64), name: u64) -> Option<f32> {
        let (caster, _) = ability;
        let own = self.params.get(&ability).and_then(|own| own.get(&name));
        own.copied()
            .or_else(|| self.shared(caster, name))
            .or_else(|| {
                let Some(Kind::Avatar(avatar)) = self.kind(caster) else {
                    return None;
                };
                let stats = self.stats.get(&avatar)?;
                stats.get(&buffs::fight_prop(name)?).copied()
            })
    }

    fn shared(&self, entity: EntityId, name: u64) -> Option<f32> {
        self.shared_params.get(&(entity, name)).map(|(v, _)| *v)
    }

    fn change_params(
        &mut self,
        at: i64,
        entity: EntityId,
        kind: Option<u64>,
        entry: Message,
        data: Option<Message>,
    ) {
        let p = protocol::current();
        let Some(data) = data else {
            return;
        };
        if kind == Some(p.ability.shared_param) {
            if let Some((name, value)) = param(data) {
                self.shared_params.insert((entity, name), (value, at));
                self.give_again(at, entity, &[name]);
            }
            return;
        }
        let head = entry.message(p.effect.head);
        let caster = head.and_then(|h| h.int(p.effect.caster));
        let Some(number) = head.and_then(|h| h.int(p.effect.number)) else {
            return;
        };
        let caster = caster.unwrap_or(entity);
        let changed: Vec<(u64, f32)> = if kind == Some(p.ability.all_params) {
            let all = data.messages(p.ability.all_params_list);
            all.filter_map(param).collect()
        } else {
            param(data).into_iter().collect()
        };
        let names: Vec<u64> = changed.iter().map(|(name, _)| *name).collect();
        let known = self.params.entry((caster, number)).or_default();
        known.extend(changed);
        self.give_again(at, caster, &names);
    }

    /// Some steps only follow a skill that is held.
    fn effect_step(&mut self, at: i64, target: EntityId, entry: Message, data: Option<Message>) {
        let p = &protocol::current().effect;
        let int = |message: Option<Message>, field| message.and_then(|m| m.int(field));
        let head = entry.message(p.head);
        if int(data, p.ended) == Some(1) {
            return;
        }
        let caster = int(head, p.caster).or_else(|| int(data, p.data_caster));
        let caster = caster.unwrap_or(target);
        let effect = int(data.and_then(|d| d.message(p.effect)), p.effect_hash);
        let effect = effect.or_else(|| {
            let number = int(head, p.number)?;
            self.abilities.get(&(caster, number)).copied()
        });
        // The first step is left out.
        let step = int(head, p.step).unwrap_or_default();
        if !effect.is_some_and(|effect| holds::proves(effect, step)) || !self.team.contains(&caster)
        {
            return;
        }
        let Some(Kind::Avatar(avatar)) = self.kind(caster) else {
            return;
        };
        let casts: &mut dyn Iterator<Item = &mut Cast> = match running(&mut self.fights, self.end) {
            Some(fight) => &mut fight.casts.iter_mut().rev(),
            None => &mut self.early_casts.iter_mut().rev(),
        };
        let press = casts
            .take_while(|c| at - c.at <= HOLD_MS)
            .find(|c| c.avatar == avatar && c.kind == Move::Skill);
        if let Some(press) = press {
            press.held = true;
        }
    }

    fn reaction(&mut self, at: i64, target: EntityId, data: Message) {
        let p = protocol::current();
        let element = |field| data.int(field).unwrap_or_default();
        let elements = (element(p.reaction.before), element(p.reaction.after));
        let Some(id) = data.int(p.reaction.id) else {
            return;
        };
        let reaction = Reaction::new(id, elements);
        let applied = Reaction::is_application(id)
            .then(|| Element::new(elements.1))
            .filter(|element| element.key().is_some());
        if reaction.is_none() && applied.is_none() {
            return;
        }
        // Characters get frozen too, and grass burns. As for hits, a target never
        // announced counts: Aaru may have started after it appeared.
        let counts = match self.kind(target) {
            Some(Kind::Monster(_)) | None => true,
            Some(Kind::Gadget { .. }) => reaction.is_some_and(Reaction::on_core),
            Some(Kind::Avatar(_)) => false,
        };
        let Some(trigger) = data.int(p.reaction.trigger).filter(|_| counts) else {
            return;
        };
        let (source, _) = self.origin(trigger, target);
        let Some(fight) = running(&mut self.fights, self.end) else {
            return;
        };
        if let Some(reaction) = reaction {
            fight.reactions.push(Triggered {
                at,
                source,
                target,
                reaction,
            });
        } else if let Some(element) = applied {
            fight.applications.push(Applied {
                at,
                source,
                target,
                element,
            });
        }
    }

    /// Whose damage a reaction deals from now on: each new trigger may change it. A
    /// burning enemy sometimes names itself: the last character then keeps the damage.
    fn own_reaction(&mut self, target: EntityId, data: Message) {
        let p = protocol::current();
        if let Some(owner) = data.int(p.reaction.owner)
            && owner != target
            && let Some(id) = data.int(p.reaction.owned_id)
            && let Some(reaction) = Reaction::new(id, (0, 0))
        {
            self.reaction_owners.insert((target, reaction), owner);
        }
    }

    /// The game does not name the character as the attacker when a reaction ticks, nor on
    /// the enemy that is swirled.
    fn reaction_owner(
        &self,
        target: EntityId,
        reaction: Option<Reaction>,
    ) -> Option<(Source, EntityId)> {
        let owner = self.reaction_owners.get(&(target, reaction?))?;
        let (source, owner) = self.origin(*owner, target);
        matches!(source, Source::Avatar { .. }).then_some((source, owner))
    }

    fn ability(&mut self, caster: EntityId, ability: Message) {
        let p = protocol::current();
        let name = ability.message(p.ability.name);
        if let Some(hash) = name.and_then(|n| n.int(p.ability.name_hash))
            && let Some(number) = ability.int(p.ability.number)
        {
            self.abilities.insert((caster, number), hash);
            let params = ability.messages(p.ability.param).filter_map(param);
            let params: HashMap<u64, f32> = params.collect();
            if params.is_empty() {
                self.params.remove(&(caster, number));
            } else {
                self.params.insert((caster, number), params);
            }
        }
    }

    fn entity(&mut self, message: Message) -> Option<EntityId> {
        let p = protocol::current();
        let id = message.int(p.entity.id)?;
        let state = message
            .message(p.entity.abilities)
            .and_then(|a| a.message(p.entity.abilities_state));
        if let Some(state) = state {
            for ability in state.messages(p.entity.ability) {
                self.ability(id, ability);
            }
        }
        let kind = if let Some(avatar) = message.message(p.entity.avatar) {
            Kind::Avatar(avatar.int(p.entity.avatar_id)?)
        } else if let Some(monster) = message.message(p.entity.monster) {
            Kind::Monster(monster.int(p.entity.monster_id)?)
        } else {
            let gadget = message.message(p.entity.gadget)?;
            Kind::Gadget {
                owner: gadget.int(p.entity.gadget_owner),
            }
        };
        if let Kind::Monster(monster) = kind {
            self.latest.insert(monster, id);
            self.forget_buffs(|target, _| target == id);
        }
        // The game reuses its numbers.
        self.reaction_owners.retain(|(target, _), _| *target != id);
        let mut entity = Entity {
            kind,
            level: tracker::level(message),
            hp: None,
            max_hp: None,
            resists: None,
        };
        entity.props(message, p.entity.prop);
        self.entities.insert(id, entity);
        Some(id)
    }

    #[expect(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "older than the limit"
    )]
    fn hit(&mut self, at: i64, result: Message) {
        let p = protocol::current();
        let (Some(attacker), Some(target)) = (result.int(p.hit.attacker), result.int(p.hit.target))
        else {
            return;
        };
        let positive = |field| {
            let value = result.float(field).unwrap_or_default();
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        };
        let damage = positive(p.hit.damage);
        // Only enemies' shields are followed.
        let absorbed = match self.kind(target) {
            Some(Kind::Avatar(_)) => 0.0,
            _ => positive(p.hit.absorbed),
        };
        let key = HitKey {
            attacker,
            target,
            stamp: result.int(p.hit.stamp),
            serial: result.int(p.hit.serial),
            damage: result.float(p.hit.sent_damage).unwrap_or(damage).to_bits(),
        };
        if key.serial == Some(p.hit.refused) {
            let sent = |seen: &&Seen| {
                let serial = seen.key.serial;
                seen.key == HitKey { serial, ..key }
            };
            if let Some(seen) = self.seen.iter().rev().find(sent).copied() {
                self.remove(seen);
            }
            return;
        }
        if let Some(seen) = self.seen.iter_mut().rev().find(|seen| seen.key == key) {
            // The copy holds what the enemy really lost, which the player's game
            // sometimes gets wrong.
            let before = *seen;
            seen.confirmed = true;
            if damage > 0.0 {
                seen.damage = damage;
            }
            if absorbed > 0.0 {
                seen.absorbed = absorbed;
            }
            let after = *seen;
            self.correct(before, after);
            return;
        }
        self.seen.push_back(Seen {
            key,
            at,
            damage,
            absorbed,
            confirmed: false,
        });
        if self.seen.len() > REMEMBERED_HITS {
            self.seen.pop_front();
        }

        let ability = result.message(p.hit.ability);
        let caster = ability.and_then(|a| a.int(p.hit.ability_caster));
        let number = ability.and_then(|a| a.int(p.hit.ability_number));
        // Even with no damage, as on an untouchable enemy, the attack was made.
        let event = result.int(p.hit.event).and_then(steps::event);
        let place = ability.and_then(|a| a.int(p.hit.ability_place));
        let step = event.or_else(|| {
            let name = self.abilities.get(&(caster?, number?))?;
            steps::ability(*name, place.unwrap_or_default())
        });
        if let Some(step) = step
            && attacker == caster.unwrap_or(attacker)
        {
            self.step(at, Some(attacker), step);
        }
        if damage == 0.0 && absorbed == 0.0 {
            return;
        }

        // Reactions also have the target as attacker, but the world as caster:
        // only an effect cast by the target itself is set apart.
        let self_inflicted = attacker == target
            && caster == Some(target)
            && matches!(self.kind(target), Some(Kind::Monster(_)));
        let element = Element::new(result.int(p.hit.element).unwrap_or_default());
        let swirl = number.is_some_and(|number| p.reaction.swirls.contains(&number));
        // A Swirl can also have the world as its attacker.
        let nobody = attacker == target || swirl && Some(attacker) == caster;
        let ticks = nobody && !matches!(self.kind(target), Some(Kind::Avatar(_)));
        let reaction = if swirl {
            Some(Reaction::Swirl)
        } else {
            Reaction::ticking(element)
        };
        let (source, owner) = if self_inflicted {
            (Source::SelfInflicted, attacker)
        } else if ticks && let Some(owner) = self.reaction_owner(target, reaction) {
            owner
        } else {
            self.origin(attacker, target)
        };
        let named = caster
            .zip(number)
            .and_then(|key| self.abilities.get(&key).copied());
        let made = self
            .made_by
            .get(&attacker)
            .or_else(|| self.made_by.get(&caster?));
        let hit = Hit {
            at,
            attacker,
            owner,
            source,
            indirect: owner != attacker && !nobody,
            target,
            damage,
            crit: result.int(p.hit.crit) == Some(1),
            element,
            origin: self.hit_origin(attacker, caster, number),
            ability: named.or_else(|| made?.ability),
            gadget: made.and_then(|made| made.kind),
        };
        let taken = matches!(self.kind(target), Some(Kind::Avatar(_)));
        // Crates, barrels and other props do not count.
        if !taken && matches!(self.kind(target), Some(Kind::Gadget { .. })) {
            return;
        }

        let avatar = match hit.source {
            Source::Avatar { avatar, .. } => Some(avatar),
            _ => None,
        };
        let enemy = if taken { owner } else { target };
        if matches!(self.kind(enemy), Some(Kind::Monster(_))) {
            self.resume(at, &[enemy], avatar);
        }
        let last = self.fights.back().map(Fight::last_at);
        if last.is_none_or(|last| last.is_some() && self.over()) {
            self.push_fight();
        }
        self.end = End::Running;
        let team = self.team_avatars();
        let own = self.own_avatars();
        if let Some(fight) = self.fights.back_mut() {
            if fight.last_at().is_none() {
                fight.own = own;
                fight.endgame = self.endgame;
                fight.team = team;
                let start = self.timer.take();
                fight.timer = start.map(Timer::new);
                let mut early = std::mem::take(&mut self.early_casts);
                early.retain(|c| at - c.at <= OPENING_MS);
                fight.casts.extend(early);
                let entities = &self.entities;
                let concerned = |b: &&Buff| {
                    let kind = entities.get(&b.target).map(|e| e.kind);
                    self.team.contains(&b.target) || matches!(kind, Some(Kind::Monster(_)))
                };
                fight.buffs = self.buffs.iter().filter(concerned).cloned().collect();
                fight.field.extend(self.active);
            }
            if taken {
                fight.taken.push(hit);
            } else {
                if let Some(enemy) = self.entities.get(&target) {
                    fight.enemies.insert(target, enemy.clone());
                }
                if absorbed > 0.0 {
                    fight.absorbed.push(Hit {
                        damage: absorbed,
                        ..hit.clone()
                    });
                }
                if damage == 0.0 {
                    // Nothing but the shield was hit.
                } else if self_inflicted {
                    fight.self_inflicted.push(hit);
                } else {
                    fight.hits.push(hit);
                }
            }
        }
        self.measure(at);
    }

    /// Takes back a hit the server refused.
    fn remove(&mut self, seen: Seen) {
        let refused = |hit: &Hit| {
            hit.at == seen.at
                && hit.attacker == seen.key.attacker
                && hit.target == seen.key.target
                && (hit.damage == seen.damage || hit.damage == seen.absorbed)
        };
        for fight in self.fights.iter_mut().rev() {
            for hits in [&mut fight.hits, &mut fight.absorbed] {
                if let Some(index) = hits.iter().position(refused) {
                    hits.remove(index);
                    return;
                }
            }
        }
    }

    /// Replaces the amounts of a hit already counted.
    fn correct(&mut self, before: Seen, after: Seen) {
        let same = |hit: &Hit, amount: f32| {
            hit.at == before.at
                && hit.attacker == before.key.attacker
                && hit.target == before.key.target
                && hit.damage == amount
        };
        if after.damage != before.damage {
            for fight in self.fights.iter_mut().rev() {
                let lists = [&mut fight.hits, &mut fight.taken, &mut fight.self_inflicted];
                let mut hits = lists.into_iter().flatten();
                if let Some(hit) = hits.find(|hit| same(hit, before.damage)) {
                    hit.damage = after.damage;
                    break;
                }
            }
        }
        if after.absorbed != before.absorbed {
            for fight in self.fights.iter_mut().rev() {
                let mut hits = fight.absorbed.iter_mut();
                if let Some(hit) = hits.find(|hit| same(hit, before.absorbed)) {
                    hit.damage = after.absorbed;
                    break;
                }
            }
        }
    }

    /// The team is sometimes announced just after its first hits.
    fn claim_early_hits(&mut self) {
        let team = self.team_avatars();
        let own = self.own_avatars();
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.own.extend(own);
            if fight.team.is_empty() {
                fight.team = team;
            }
        }
        if let Some(fight) = self.fights.back_mut() {
            let hits = fight.hits.iter_mut().chain(&mut fight.absorbed);
            let hits = hits.map(|h| &mut h.source);
            let reactions = fight.reactions.iter_mut().map(|r| &mut r.source);
            let applications = fight.applications.iter_mut().map(|a| &mut a.source);
            let buffs = fight.buffs.iter_mut().map(|b| &mut b.source);
            for source in hits.chain(reactions).chain(applications).chain(buffs) {
                if let Source::Avatar { entity, team, .. } = source {
                    *team |= self.own.contains(entity);
                }
            }
        }
    }

    fn own_avatars(&self) -> BTreeMap<EntityId, u64> {
        let avatar = |id: &EntityId| match self.kind(*id)? {
            Kind::Avatar(avatar) => Some((*id, avatar)),
            _ => None,
        };
        self.own.iter().filter_map(avatar).collect()
    }

    fn push_fight(&mut self) {
        self.fights.push_back(Fight::default());
        if self.fights.len() > KEPT_FIGHTS {
            self.fights.pop_front();
        }
    }

    pub fn kind(&self, id: EntityId) -> Option<Kind> {
        self.entities.get(&id).map(|e| e.kind)
    }

    fn hit_origin(
        &self,
        attacker: EntityId,
        caster: Option<EntityId>,
        number: Option<u64>,
    ) -> Origin {
        let named = caster
            .zip(number)
            .and_then(|key| origins::ability(*self.abilities.get(&key)?));
        let made_by = |id: EntityId| self.made_by.get(&id)?.origin;
        named
            .or_else(|| made_by(caster?))
            .or_else(|| made_by(attacker))
            .unwrap_or(Origin::Other)
    }

    /// Goes from a summon back to its owner.
    fn origin(&self, attacker: EntityId, target: EntityId) -> (Source, EntityId) {
        if attacker == target {
            return (Source::Unattributed, attacker);
        }
        let mut id = attacker;
        for _ in 0..5 {
            if let Some(Kind::Gadget { owner: Some(owner) }) = self.kind(id) {
                id = owner;
                continue;
            }
            match self.source(id) {
                Source::Unattributed => break,
                source => return (source, id),
            }
        }
        (Source::Unattributed, attacker)
    }

    fn source(&self, id: EntityId) -> Source {
        match self.kind(id) {
            Some(Kind::Avatar(avatar)) => Source::Avatar {
                entity: id,
                avatar,
                team: self.own.contains(&id),
            },
            Some(Kind::Monster(monster)) => Source::Monster(monster),
            _ => Source::Unattributed,
        }
    }
}

impl Cast {
    /// Numbers a shot that looks like the others of its string, after `before`.
    fn count<'a>(&mut self, before: impl DoubleEndedIterator<Item = &'a Self>) {
        if self.kind != Move::Normal(steps::NEXT) {
            return;
        }
        let last = before.rev().find(|c| c.kind != Move::Press);
        let step = match last {
            Some(last) if last.avatar == self.avatar && self.at - last.at < STRING_MS => {
                match last.kind {
                    Move::Normal(step) => step % STRING_STEPS,
                    _ => 0,
                }
            }
            _ => 0,
        };
        self.kind = Move::Normal(step + 1);
    }
}

/// An amount used by an effect: hash of its name, and value.
fn param(message: Message) -> Option<(u64, f32)> {
    let p = &protocol::current().ability;
    let name = message.message(p.param_name)?.int(p.name_hash)?;
    // A zero value may be omitted.
    let value = message.float(p.param_value).unwrap_or_default();
    Some((name, value))
}

/// The last fight, if it is still going on.
fn running(fights: &mut VecDeque<Fight>, end: End) -> Option<&mut Fight> {
    let last = fights.back_mut();
    last.filter(|fight| end == End::Running && fight.last_at().is_some())
}

impl buffs::Known for (&Combat, Giver) {
    fn param(&self, name: u64) -> Option<f32> {
        let (combat, giver) = self;
        let ability = giver.ability.map(|ability| (giver.caster, ability));
        ability.and_then(|ability| combat.amount(ability, name))
    }

    fn theirs(&self, name: u64) -> Option<f32> {
        let (combat, giver) = self;
        combat.shared(giver.target, name)
    }

    fn told_at(&self, name: u64) -> Option<i64> {
        let (combat, giver) = self;
        let told = combat.shared_params.get(&(giver.caster, name));
        told.map(|(_, at)| *at)
    }
}

impl Entity {
    /// Alive `then`, but not at full HP as it is now.
    fn healed_since(&self, then: &Self) -> bool {
        let full = |e: &Self| Some(e.hp? >= e.max_hp?);
        then.hp != Some(0.0) && full(then) == Some(false) && full(self) == Some(true)
    }

    fn props(&mut self, message: Message, field: u32) {
        let p = protocol::current();
        for prop in message.messages(field) {
            // A zero value may be omitted.
            let value = prop.float(p.prop.value).unwrap_or_default();
            match prop.int(p.prop.id) {
                Some(PROP_HP) => self.hp = Some(value),
                Some(PROP_MAX_HP) => self.max_hp = Some(value),
                Some(id) => {
                    if let Some(i) = PROP_RESISTS.iter().position(|known| *known == id) {
                        self.resists.get_or_insert_default()[i] = value;
                    }
                }
                None => {}
            }
        }
    }
}
