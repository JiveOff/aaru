//! A fight as it is kept, and the figures drawn from it.

mod aura;
mod hit;
mod motion;
mod tally;
mod vital;

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

pub use self::aura::{Aura, AuraLevel};
pub use self::hit::{Applied, Cast, CooldownChange, Element, Hit, Move, Shift, Source, Triggered};
pub use self::motion::{Count, Distance, Gait, Motion, Position, Stop, Timer};
use self::tally::shares;
pub use self::tally::{Share, Tally};
pub use self::vital::{Cause, Gauge, Particle, Shield, Special, Vital};
use super::{OPENING_MS, client};
use crate::account::roster::Roster;
use crate::combat::buffs::{self, Buff};
use crate::combat::endgame::Endgame;
use crate::combat::reactions::Reaction;

/// The damage of a reaction came up to 143 ms after it, on 300 of them.
const REACTION_MS: i64 = 200;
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
    Gadget { owner: Option<EntityId> },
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

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heal {
    pub at: i64,
    pub source: Source,
    pub food: bool,
    pub target: EntityId,
    /// What was given, whether or not there was room for it.
    pub amount: f32,
    /// What was really gained.
    pub gained: f32,
    /// The effect that heals, when the game says it.
    #[serde(default)]
    pub ability: Option<u64>,
}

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
    pub self_inflicted: Vec<Hit>,
    /// What the enemies' shields took, as told by the packets: no HP was lost, so
    /// only `tally` counts it, on demand.
    pub absorbed: Vec<Hit>,
    pub enemies: BTreeMap<EntityId, Entity>,
    pub endgame: Option<Endgame>,
    /// The Miliastra Wonderland's stage.
    pub stage: Option<u64>,
    pub team: Vec<u64>,
    pub casts: Vec<Cast>,
    /// What started, reset or shortened a cooldown. `None` for the fights saved before this was kept.
    pub cooldowns: Option<Vec<CooldownChange>>,
    /// Distance from the active character to the nearest enemy, each time it
    /// changes.
    pub distances: Vec<Distance>,
    /// Where the character played and the enemies were, each time the game told it. The last
    /// one from before the fight comes with its own time. Empty for the fights saved before
    /// this was kept.
    pub positions: Vec<Position>,
    /// How the characters move, each time it changes, including just before the first hit.
    /// Empty for the fights saved before this was kept.
    pub motions: Vec<Motion>,
    /// Reactions, as told by the player's client: without those of other players.
    pub reactions: Vec<Triggered>,
    pub applications: Vec<Applied>,
    /// What is left of the elements on the enemies: what was there at the first hit, then each
    /// change that time alone does not explain. Empty for the fights saved before this was kept.
    pub auras: Vec<AuraLevel>,
    /// Effects that change the stats of the team and of the enemies, in order of start.
    pub buffs: Vec<Buff>,
    pub field: Vec<(i64, EntityId)>,
    /// HP and energy: what they were at the first hit, then each change.
    pub vitals: Vec<Vital>,
    /// Bond of Life, apart from `vitals`: an older Aaru can still open the fight.
    pub bonds: Vec<Vital>,
    /// Empty for the fights saved before this was kept.
    pub heals: Vec<Heal>,
    /// Empty for the fights saved before this was kept.
    pub particles: Vec<Particle>,
    /// Those of the team, in order of start. Empty for the fights saved before this was kept.
    pub shields: Vec<Shield>,
    /// What they stopped of the enemies' hits. Empty for the fights saved before this was kept.
    pub blocked: Vec<Hit>,
    pub own: BTreeMap<EntityId, u64>,
    /// The team's gear when the fight started: it may change later.
    pub gear: Option<Roster>,
    pub timer: Option<Timer>,
    /// Start and end of each pause of the game, when it is sure that it stopped. The other
    /// times still count them: see `played`.
    pub pauses: Vec<(i64, i64)>,
    /// Frames per second that the game told, each time they change. Empty for the fights
    /// saved before this was kept.
    pub fps: Vec<(i64, u32)>,
    /// Ping in milliseconds, likewise. Not known with other players.
    pub pings: Vec<(i64, u32)>,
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
            stage: self.stage,
            team: self.team.clone(),
            casts: self.casts.clone(),
            cooldowns: self.cooldowns.clone(),
            distances: self.distances.clone(),
            positions: self.positions.clone(),
            motions: self.motions.clone(),
            reactions: self.reactions.clone(),
            applications: self.applications.clone(),
            auras: self.auras.clone(),
            buffs: self.buffs.clone(),
            field: self.field.clone(),
            vitals: self.vitals.clone(),
            bonds: self.bonds.clone(),
            heals: self.heals.clone(),
            particles: self.particles.clone(),
            shields: self.shields.clone(),
            blocked: from(&mut self.blocked),
            own: self.own.clone(),
            gear: self.gear.clone(),
            timer: None,
            pauses: self.pauses.clone(),
            fps: client::split(&mut self.fps, at),
            pings: client::split(&mut self.pings, at),
        };
        next.pauses.retain(|(_, end)| *end > at);
        self.pauses.retain(|(start, _)| *start < at);
        next.casts.retain(|c| at - c.at <= OPENING_MS);
        next.motions.retain(|m| at - m.at <= OPENING_MS);
        if let Some(cooldowns) = &mut next.cooldowns {
            cooldowns.retain(|c| at - c.at <= OPENING_MS);
        }
        // The last distance before still holds.
        let known = next.distances.partition_point(|d| d.at <= at);
        next.distances.drain(..known.saturating_sub(1));
        // Not in order: the first one of each can be older.
        let (before, after): (Vec<_>, Vec<_>) = next.positions.drain(..).partition(|p| p.at <= at);
        let before: BTreeMap<_, _> = before.into_iter().map(|p| (p.entity, p)).collect();
        next.positions.extend(before.into_values().chain(after));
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
        for vitals in [&mut next.vitals, &mut next.bonds] {
            let known = vitals.partition_point(|v| v.at < at);
            let after = vitals.split_off(known);
            let mut before: BTreeMap<_, Vital> = BTreeMap::new();
            for vital in vitals.drain(..) {
                before.insert((vital.entity, vital.gauge), Vital { at, ..vital });
            }
            vitals.extend(before.into_values().chain(after));
        }
        next.vitals
            .retain(|v| hit.contains(&v.entity) || next.own.contains_key(&v.entity));
        next.positions
            .retain(|p| hit.contains(&p.entity) || next.own.contains_key(&p.entity));
        self.positions.retain(|p| p.at < at);
        next.bonds.retain(|v| next.own.contains_key(&v.entity));
        self.vitals.retain(|v| v.at < at);
        let after = next
            .auras
            .split_off(next.auras.partition_point(|a| a.at < at));
        let mut before = BTreeMap::new();
        for level in next.auras.drain(..) {
            before.insert((level.target, level.aura), level.later(at));
        }
        let before = before.into_values().filter(|a| a.left > 0.0);
        next.auras.extend(before.chain(after));
        next.auras.retain(|a| hit.contains(&a.target));
        self.auras.retain(|a| a.at < at);
        self.bonds.retain(|v| v.at < at);
        next.heals.retain(|h| h.at >= at);
        self.heals.retain(|h| h.at < at);
        next.particles.retain(|p| p.at >= at);
        self.particles.retain(|p| p.at < at);
        next.shields.retain(|s| s.end.is_none_or(|end| end > at));
        self.shields.retain(|s| s.at < at);
        self.casts.retain(|c| c.at < at);
        self.motions.retain(|m| m.at < at);
        if let Some(cooldowns) = &mut self.cooldowns {
            cooldowns.retain(|c| c.at < at);
        }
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

    /// The second team of an Abyss chamber is there before the first fight is over.
    pub(super) fn leave_out_next_half(&mut self) {
        let (own, team) = (&self.own, &self.team);
        let stays = |id: &EntityId| own.get(id).is_none_or(|avatar| team.contains(avatar));
        self.field.retain(|(_, id)| stays(id));
        self.buffs.retain(|buff| stays(&buff.target));
    }

    /// When the player began, up to `OPENING_MS` before the first hit dealt: with an action, or
    /// a buff that they gave and that still counts for that hit. A change of character alone is
    /// not enough. Nothing is counted from there, neither time nor damage.
    pub fn opening(&self) -> Option<i64> {
        let (first, _) = self.dealt()?;
        let during = |at: &i64| (first - OPENING_MS..first).contains(at);
        // Running to the enemy is not part of it.
        let moves = |c: &&Cast| matches!(c.kind, Move::Dash | Move::Jump);
        let casts = self.casts.iter().filter(|c| !moves(c)).map(|c| c.at);
        let given = |b: &&Buff| {
            use buffs::Origin::{Benediction, LeyLine, Moonsign, Reaction, Resonance};
            let from = b.origin();
            let nobody = matches!(
                from,
                None | Some(Benediction(_) | LeyLine | Moonsign | Reaction | Resonance)
            );
            !nobody && b.end.is_none_or(|end| end > first)
        };
        let buffs = self.buffs.iter().filter(given).map(|b| b.at);
        casts.chain(buffs).filter(during).min().or(Some(first))
    }

    pub fn started(&self) -> Option<i64> {
        self.hits.first().map(|h| h.at)
    }

    pub fn shares(&self) -> Vec<Share> {
        self.tally(Count::default()).shares()
    }

    /// The shares of a tally of this fight, with the damage of the reactions told apart.
    pub fn shares_of(&self, tally: Tally) -> Vec<Share> {
        let mut shares = tally.shares();
        for hit in tally.hits() {
            let Some(reaction) = self.reaction_behind(hit) else {
                continue;
            };
            let Some(share) = shares.iter_mut().find(|s| s.source == hit.source) else {
                continue;
            };
            let damage = f64::from(hit.damage);
            if let Some((_, left)) = share.origins.iter_mut().find(|(o, _)| *o == hit.origin) {
                *left -= damage;
            }
            match share.reactions.iter_mut().find(|(r, _)| *r == reaction) {
                Some((_, dealt)) => *dealt += damage,
                None => share.reactions.push((reaction, damage)),
            }
        }
        for share in &mut shares {
            share.origins.retain(|(_, left)| *left >= 0.5);
        }
        shares
    }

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

    /// The reactions that this hit triggered. The packets only give the same time to both: when
    /// several hits share it, the first one gets the reaction, or the one that it raised.
    pub fn triggered_by(&self, hit: &Hit) -> Vec<Reaction> {
        let place = |h: &Hit| (h.at, h.target, h.source);
        let own = |r: &&Triggered| {
            let hits = self.hits.iter().chain(&self.absorbed);
            let mut hits = hits.filter(|h| {
                place(h) == (r.at, r.target, r.source)
                    && match r.reaction.raises() {
                        true => h.boost == Some(r.reaction),
                        false => self.reaction_behind(h).is_none(),
                    }
            });
            hits.next() == Some(hit)
        };
        let here = |r: &&Triggered| (r.at, r.target, r.source) == place(hit);
        let triggered = self.reactions.iter().filter(here).filter(own);
        triggered.map(|r| r.reaction).collect()
    }

    /// The reaction whose damage this is. The packets do not tell: it has no effect of the
    /// character, and comes just after the reaction, or again and again from the enemy itself.
    /// Burgeon is under the name of the Pyro attack that made the core burst.
    pub fn reaction_behind(&self, hit: &Hit) -> Option<Reaction> {
        if let Some(reaction) = hit.ability.and_then(Reaction::of_effect) {
            return Some(reaction);
        }
        if matches!(hit.source, Source::Monster(_) | Source::SelfInflicted) {
            return None;
        }
        let named = hit.ability.is_some() || hit.gadget.is_some() || hit.step.is_some();
        // Nobody owns the damage of Shatter, nor that of some Swirls.
        let by = |r: &Triggered| match hit.source {
            Source::Unattributed => r.target == hit.target,
            source => r.source == source,
        };
        let end = self.reactions.partition_point(|r| r.at <= hit.at);
        let before = self.reactions[..end].iter().rev();
        let recent = before.take_while(|r| hit.at - r.at <= REACTION_MS);
        let mut recent = recent.filter(|r| by(r));
        let found = recent.find_map(|r| {
            let fits = !named || r.reaction == Reaction::Burgeon;
            (fits && r.reaction.deals_at_once(hit.element)).then_some(r.reaction)
        });
        if named {
            return found;
        }
        // The enemy hurts itself, one tick after another.
        let ticks = || Reaction::ticking(hit.element).filter(|_| hit.attacker == hit.target);
        found.or_else(ticks)
    }

    /// The reaction that this damage counts as, dealt by the reaction itself or by an attack
    /// such as Nefer's shadows.
    pub fn counts_as(&self, hit: &Hit) -> Option<Reaction> {
        self.reaction_behind(hit).or(hit.direct)
    }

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
