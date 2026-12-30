//! A fight as it is kept, and the figures drawn from it.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::OPENING_MS;
use super::pauses::paused;
use crate::account::roster::Roster;
use crate::combat::buffs::Buff;
use crate::combat::endgame::Endgame;
use crate::combat::origins::Origin;
use crate::combat::reactions::Reaction;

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
    /// As told by the server, in `gear::RESISTS` order: 0.1 is 10%. See `Fight::resists`
    /// for what changes during the fight.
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
    /// The reaction that raised its damage.
    #[serde(default)]
    pub boost: Option<Reaction>,
    /// Cryo or Frozen was already on the target.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_cryo: bool,
    /// Hash of the animation that dealt it, only when a bonus goes by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<u64>,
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
    pub(super) fn new(id: u64) -> Self {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Gauge {
    Hp,
    Energy,
    /// What Skirk and Mavuika use instead of energy, see `Special`.
    Special,
}

/// What a character's burst uses instead of energy. Its maximum is in `Vital`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Special {
    /// As in the fight format.
    pub key: &'static str,
    /// The burst can be used from this amount, and takes everything.
    pub needed: u32,
}

impl Special {
    /// From the game's data, where no other character has one in 7.3
    /// (`SPECIAL_ENERGY_*` in `AvatarSkillExcelConfigData`).
    pub fn of(avatar: u64) -> Option<Self> {
        let (key, needed) = match avatar {
            10_000_106 => ("fighting_spirit", 100),
            10_000_114 => ("serpents_subtlety", 50),
            _ => return None,
        };
        Some(Self { key, needed })
    }
}

/// HP or energy of a character, HP of an enemy, each time it changes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vital {
    pub at: i64,
    pub entity: EntityId,
    pub gauge: Gauge,
    /// After the change.
    pub value: f32,
    pub max: Option<f32>,
    /// What was really gained or lost, when the game says it. Zero for energy that a full
    /// character could not take: the value is then the same as before.
    #[serde(default)]
    pub change: Option<f32>,
    #[serde(default)]
    pub cause: Option<Cause>,
}

/// Why HP or energy changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    /// Energy spent.
    Burst,
    /// Energy given by a talent, without a particle.
    Talent,
    /// `None`: without an element.
    Particle(Option<Element>),
    /// Worth three particles.
    Orb(Option<Element>),
    /// HP given by an effect, whose is in `Fight::heals`, or by food.
    Healing,
    /// HP taken by an effect of the team, such as Furina's.
    Drain,
    /// HP lost by falling.
    Fall,
    /// HP given by a Statue of The Seven.
    Statue,
}

/// HP given to a character of the team.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heal {
    pub at: i64,
    /// Whoever gives it, or placed what does. Nobody for food.
    pub source: Source,
    pub food: bool,
    pub target: EntityId,
    /// What was given, whether or not there was room for it.
    pub amount: f32,
    /// What was really gained.
    pub gained: f32,
}

/// Totals for one source of healing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Healing {
    pub source: Source,
    pub food: bool,
    pub gained: f64,
    /// Given without any HP gained: they were full, or the character makes something else
    /// of it, as Clorinde and Arlecchino do with their Bond of Life.
    pub excess: f64,
    pub times: usize,
}

impl Cause {
    /// The game's numbers for what is picked up, the same in every version.
    pub(super) fn item(id: u64) -> Option<Self> {
        let element = |rank| {
            Some(match rank {
                0 => Some(Element::Pyro),
                1 => Some(Element::Hydro),
                2 => Some(Element::Dendro),
                3 => Some(Element::Electro),
                4 => Some(Element::Anemo),
                5 => Some(Element::Cryo),
                6 => Some(Element::Geo),
                7 => None,
                _ => return None,
            })
        };
        match id {
            2001..=2008 => element(id - 2001).map(Self::Orb),
            2017..=2024 => element(id - 2017).map(Self::Particle),
            _ => None,
        }
    }
}

/// How far a character is from the nearest enemy.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Distance {
    pub at: i64,
    pub avatar: u64,
    pub meters: f32,
}

/// How a character moves, as the game tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gait {
    Still,
    Walk,
    Run,
    Sprint,
    /// Only its start: another one follows.
    Dash,
    Jump,
    /// In an animation: an attack, a skill, or what they do when left alone.
    Busy,
    /// Falling, swimming, arriving on the field…
    Other,
}

/// The way a character moves from this moment on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Motion {
    pub at: i64,
    pub avatar: u64,
    pub gait: Gait,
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
    pub(super) fn new(start: i64) -> Self {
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
    /// How the characters move, each time it changes, including just before the first hit.
    /// Empty for the fights saved before this was kept.
    pub motions: Vec<Motion>,
    /// Reactions, as told by the player's client: without those of other players.
    pub reactions: Vec<Triggered>,
    /// Elements applied, told the same way.
    pub applications: Vec<Applied>,
    /// Effects that change the stats of the team and of the enemies, in order of start.
    pub buffs: Vec<Buff>,
    /// The character played, each time it changes.
    pub field: Vec<(i64, EntityId)>,
    /// HP and energy: what they were at the first hit, then each change.
    pub vitals: Vec<Vital>,
    /// Empty for the fights saved before this was kept.
    pub heals: Vec<Heal>,
    /// The player's characters, by entity.
    pub own: BTreeMap<EntityId, u64>,
    /// The team's gear when the fight started: it may change later.
    pub gear: Option<Roster>,
    pub timer: Option<Timer>,
    /// Start and end of each pause of the game, when it is sure that it stopped. The other
    /// times still count them: see `played`.
    pub pauses: Vec<(i64, i64)>,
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
        let (start, end) = self.dealt()?;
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
    pub(super) fn split_off(&mut self, at: i64) -> Self {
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
            motions: self.motions.clone(),
            reactions: self.reactions.clone(),
            applications: self.applications.clone(),
            buffs: self.buffs.clone(),
            field: self.field.clone(),
            vitals: self.vitals.clone(),
            heals: self.heals.clone(),
            own: self.own.clone(),
            gear: self.gear.clone(),
            timer: None,
            pauses: self.pauses.clone(),
        };
        next.pauses.retain(|(_, end)| *end > at);
        self.pauses.retain(|(start, _)| *start < at);
        next.casts.retain(|c| at - c.at <= OPENING_MS);
        next.motions.retain(|m| at - m.at <= OPENING_MS);
        // The last distance before still holds.
        let known = next.distances.partition_point(|d| d.at <= at);
        next.distances.drain(..known.saturating_sub(1));
        next.reactions.retain(|r| r.at >= at);
        next.applications.retain(|a| a.at >= at);
        next.buffs.retain(|b| b.end.is_none_or(|end| end > at));
        next.keep_opening_field(at);
        let hit: HashSet<EntityId> = [&next.hits, &next.absorbed, &next.self_inflicted]
            .into_iter()
            .flatten()
            .map(|h| h.target)
            .collect();
        next.enemies.retain(|id, _| hit.contains(id));
        // The last amounts before still hold.
        let known = next.vitals.partition_point(|v| v.at < at);
        let after = next.vitals.split_off(known);
        let mut before: BTreeMap<_, Vital> = BTreeMap::new();
        for vital in next.vitals.drain(..) {
            before.insert((vital.entity, vital.gauge), Vital { at, ..vital });
        }
        next.vitals.extend(before.into_values().chain(after));
        next.vitals
            .retain(|v| hit.contains(&v.entity) || next.own.contains_key(&v.entity));
        self.vitals.retain(|v| v.at < at);
        next.heals.retain(|h| h.at >= at);
        self.heals.retain(|h| h.at < at);
        self.casts.retain(|c| c.at < at);
        self.motions.retain(|m| m.at < at);
        self.distances.retain(|d| d.at < at);
        self.reactions.retain(|r| r.at < at);
        self.applications.retain(|a| a.at < at);
        self.buffs.retain(|b| b.at < at);
        self.field.retain(|(since, _)| *since < at);
        next
    }

    /// Forgets who was played too long before the first hit: only the last one still was
    /// when the opening began.
    pub(super) fn keep_opening_field(&mut self, first_hit: i64) {
        let opening = first_hit - OPENING_MS;
        let known = self.field.partition_point(|(since, _)| *since <= opening);
        self.field.drain(..known.saturating_sub(1));
    }

    /// When the player began, up to `OPENING_MS` before the first hit dealt: with an action
    /// or a change of character. Nothing is counted from there, neither time nor damage.
    pub fn opening(&self) -> Option<i64> {
        let (first, _) = self.dealt()?;
        let during = |at: &i64| (first - OPENING_MS..first).contains(at);
        // Running to the enemy is not part of it.
        let moves = |c: &&Cast| matches!(c.kind, Move::Dash | Move::Jump);
        let casts = self.casts.iter().filter(|c| !moves(c)).map(|c| c.at);
        let avatar = |id| self.own.get(&id);
        let swaps = self.field.windows(2).filter_map(|pair| {
            let [(_, before), (at, after)] = *pair else {
                return None;
            };
            // Also sent for the same character, after a loading screen.
            (avatar(before) != avatar(after)).then_some(at)
        });
        casts.chain(swaps).filter(during).min().or(Some(first))
    }

    pub fn started(&self) -> Option<i64> {
        self.hits.first().map(|h| h.at)
    }

    /// Totals per character, highest damage first.
    pub fn shares(&self) -> Vec<Share> {
        self.tally(Count::default()).shares()
    }

    /// Healing per character, and by food, most HP gained first.
    pub fn healing(&self) -> Vec<Healing> {
        let mut totals: Vec<Healing> = Vec::new();
        for heal in &self.heals {
            let same = |t: &Healing| (t.source, t.food) == (heal.source, heal.food);
            let index = totals.iter().position(same);
            let index = index.unwrap_or_else(|| {
                totals.push(Healing {
                    source: heal.source,
                    food: heal.food,
                    gained: 0.0,
                    excess: 0.0,
                    times: 0,
                });
                totals.len() - 1
            });
            let total = &mut totals[index];
            total.gained += f64::from(heal.gained);
            total.excess += f64::from((heal.amount - heal.gained).max(0.0));
            total.times += 1;
        }
        totals.sort_by(|a, b| b.gained.total_cmp(&a.gained));
        totals
    }

    /// Totals per character for what the enemies' shields took.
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
            pauses: &self.pauses,
            first: self.started(),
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
        let mut hits: Vec<&Hit> = self.hits.iter().chain(&self.absorbed).collect();
        hits.sort_by_key(|h| h.at);
        let mut targets = Vec::new();
        for hit in hits.into_iter().rev() {
            if !targets.contains(&hit.target) {
                targets.push(hit.target);
            }
        }
        targets
    }

    /// First hit, dealt or taken.
    pub(super) fn first_at(&self) -> Option<i64> {
        let lists = [
            &self.hits,
            &self.taken,
            &self.self_inflicted,
            &self.absorbed,
        ];
        lists.iter().filter_map(|hits| Some(hits.first()?.at)).min()
    }

    pub(super) fn all_dead(&self) -> bool {
        !self.enemies.is_empty() && self.enemies.values().all(|e| e.hp == Some(0.0))
    }

    /// First and last hits dealt, whether the enemy or its shield took them: a shield can
    /// take nearly all of a fight.
    pub fn dealt(&self) -> Option<(i64, i64)> {
        let lists = [&self.hits, &self.absorbed].into_iter();
        let ends = lists.filter_map(|hits| Some((hits.first()?.at, hits.last()?.at)));
        ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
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
    pauses: &'a [(i64, i64)],
    /// `Fight::started`: the pauses before it still count.
    first: Option<i64>,
}

impl<'a> Tally<'a> {
    /// In no particular order.
    pub fn hits(self) -> impl Iterator<Item = &'a Hit> {
        self.hits.iter().chain(self.absorbed)
    }

    pub fn total(self) -> f64 {
        sum(self.hits) + sum(self.absorbed)
    }

    pub(super) fn first_at(self) -> Option<i64> {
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

    /// From the first to the last hit dealt without the pauses, or on the game's timer; at
    /// least one second.
    pub fn seconds(self) -> f64 {
        let stop = self.timer.and_then(|t| t.stop);
        let elapsed = match (stop, self.start(), self.last_at()) {
            (Some(stop), ..) => stop.elapsed,
            (None, Some(start), Some(last)) => {
                let now = self.timer.and_then(|t| t.now);
                let end = now.map_or(last, |now| now.max(last));
                let from = self.first.unwrap_or(end).max(start);
                end - start - paused(self.pauses, from, end)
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
        let start = self.start().unwrap_or_default();
        self.timeline_where(start, step, |_| true)
    }

    /// The same slices, from a given time and with only the damage of some sources.
    pub fn timeline_where(self, start: i64, step: i64, keep: impl Fn(Source) -> bool) -> Vec<f64> {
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
