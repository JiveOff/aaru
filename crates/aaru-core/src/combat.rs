//! Follows fights: who hits, who gets hit, how hard.

mod active;
mod auras;
pub mod buffs;
mod client;
pub(crate) mod cooldowns;
mod direct;
mod effects;
pub mod endgame;
mod entities;
mod fight;
pub mod fight_store;
mod heals;
pub mod history;
mod hits;
pub(crate) mod holds;
mod locked;
pub mod marks;
mod moves;
pub mod origins;
mod particles;
mod pauses;
pub mod reactions;
pub mod recharge;
mod shields;
mod stage;
pub mod steps;
pub mod training;
mod vitals;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};

pub use active::{Active, Left};
pub use fight::*;

use crate::account::roster::{Character, Roster};
use crate::combat::buffs::{Buff, Lasts, OwnEffects, Stats};
use crate::combat::endgame::Endgame;
use crate::combat::origins::Origin;
use crate::combat::reactions::Reaction;
use crate::protocol::tree::Message;
use crate::protocol::{self, Command, DpsTest};

/// Without news from the game, a fight is over after this long without a hit.
const FIGHT_GAP_MS: i64 = 10_000;
/// The same while enemies are still fighting, as a boss can be out of reach, or
/// when one of them comes back.
const ENGAGED_GAP_MS: i64 = 60_000;
/// Enemies may come back, or the next wave appear, this soon after the last one left.
const RELEASE_MS: i64 = 5_000;
/// The last hits, the HP left and the energy still come this soon after the end of a domain, or
/// of the first half of an Abyss chamber.
const DOMAIN_END_MS: i64 = 1_000;
/// The game lists the enemies fighting every second: beyond this, it has stopped.
const LISTED_MS: i64 = 3_000;
const KEPT_FIGHTS: usize = 20;
const KEPT_SWAPS: usize = 64;
/// An action this shortly before the first hit belongs to the fight.
pub(crate) const OPENING_MS: i64 = 8_000;

/// Effect, step, the amounts that the packets gave, and those worked out.
pub type Compared = (u64, u64, Stats, Stats);

#[derive(Clone, Debug, Default)]
pub struct Combat {
    pub entities: HashMap<EntityId, Entity>,
    pub team: Vec<EntityId>,
    pub on_field: Option<u64>,
    /// Current game mode, to keep up to date from `Tracker`.
    pub endgame: Option<Endgame>,
    /// The Miliastra's stage where the player is. Also given by the tracker.
    pub stage: Option<u64>,
    /// In the Wonderland's lobby, where the "team" is everyone around: the players'
    /// avatars, not their characters.
    lobby: bool,
    dps_test: Option<&'static DpsTest>,
    /// Start of that test's timer, until the first hit.
    timer: Option<i64>,
    /// The key of the timer started last: only its own stop counts.
    timer_key: Option<u64>,
    /// Last entity to appear for each monster.
    latest: HashMap<u64, EntityId>,
    /// Every entity that has been in the team since login.
    own: HashSet<EntityId>,
    abilities: HashMap<(EntityId, u64), u64>,
    /// The enemies that can change their own resistances.
    own_effects: HashMap<EntityId, OwnEffects>,
    /// Amounts of these effects, by hash of their name.
    params: HashMap<(EntityId, u64), HashMap<u64, f32>>,
    /// Amounts shared by the effects of an entity, and when they were told.
    shared_params: HashMap<(EntityId, u64), (f32, i64)>,
    /// What is on characters and enemies now, in a fight or not.
    buffs: Vec<Buff>,
    /// Cryo and Frozen on enemies: the game's numbers for them.
    cryo: HashMap<EntityId, Vec<u64>>,
    auras: auras::Auras,
    /// When each step of an effect was last put on someone, by caster and effect.
    started: HashMap<(EntityId, u64, u64), Started>,
    /// Since when a menu stops the game.
    stopped: Option<i64>,
    ended: Vec<Buff>,
    givers: Vec<Giver>,
    /// The account's characters, by the game's number for each one it owns.
    characters: HashMap<u64, u64>,
    /// Latest stats of these characters, by the game's number. Only the HP follow the buffs.
    stats: HashMap<u64, HashMap<u64, f32>>,
    gauges: vitals::Gauges,
    energy: particles::Energy,
    /// By the effects that heal, lately.
    acted: Vec<heals::Acted>,
    /// Those there now, by who has the effect and its number on them.
    shields: HashMap<(EntityId, u64), Shield>,
    /// The entities played lately and since when: the last one still is.
    played: VecDeque<(i64, EntityId)>,
    /// For `analyze`, when set: effect, step, then what the packets say it changes and what
    /// the game's data gives.
    pub compared: Option<Vec<Compared>>,
    /// Origin of projectiles and summons.
    made_by: HashMap<EntityId, Made>,
    /// Who owns the damage of a reaction that lasts, by enemy.
    reaction_owners: HashMap<(EntityId, Reaction), EntityId>,
    pub fights: VecDeque<Fight>,
    early_casts: VecDeque<Cast>,
    early_motions: VecDeque<Motion>,
    early_cooldowns: VecDeque<CooldownChange>,
    places: HashMap<EntityId, Place>,
    mover: Option<EntityId>,
    end: End,
    engaged: Engaged,
    /// When the game said that the domain is over.
    domain_end: Option<i64>,
    /// When the second team of an Abyss chamber took over.
    half_end: Option<i64>,
    seen: VecDeque<Seen>,
    locked: locked::Locked,
    client: client::Client,
}

/// Where an entity was last told to be.
#[derive(Clone, Copy, Debug)]
struct Place {
    at: i64,
    here: [f32; 3],
    /// Unknown when it has only appeared.
    state: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
struct Started {
    at: i64,
    /// On whom, and the game's number for it there. `None` once that number is another's.
    place: Option<(EntityId, u64)>,
    timer: Option<Lasts>,
}

/// A step of an effect whose bonuses can change while it runs.
#[derive(Clone, Copy, Debug)]
struct Giver {
    target: EntityId,
    number: u64,
    caster: EntityId,
    ability: Option<u64>,
    source: Source,
    effect: u64,
    step: u64,
    lasts: Option<Lasts>,
}

#[derive(Clone, Copy, Debug)]
struct Made {
    origin: Option<Origin>,
    ability: Option<u64>,
    kind: Option<u64>,
    step: Option<Move>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum End {
    #[default]
    Running,
    /// It goes on if the same enemy, or the next wave, turns up.
    Quiet,
    /// The next hit opens a new one.
    Final,
}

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

impl Seen {
    fn made(&self, hit: &Hit) -> bool {
        hit.at == self.at
            && hit.attacker == self.key.attacker
            && hit.target == self.key.target
            && hit.damage == self.damage
    }
}

impl Combat {
    /// True if the command is about combat: the display needs a refresh.
    pub fn command(&mut self, at: i64, id: u16, message: &[u8]) -> bool {
        self.settle(at);
        self.set_locked_apart(at);
        self.count_unanswered(at);
        let Some(command) = protocol::current().identify(id) else {
            return false;
        };
        match command {
            Command::Scene => {
                // A menu closed by this says nothing of when it was.
                self.play_on(at);
                // Entering, leaving or restarting: the next hit opens a fight.
                self.end = End::Final;
                self.engaged = Engaged::Unknown;
                self.domain_end = None;
                self.half_end = None;
                self.early_casts.clear();
                self.played.drain(..self.played.len().saturating_sub(1));
                self.early_motions.clear();
                self.early_cooldowns.clear();
                self.places.clear();
                self.energy.clear();
                self.acted.clear();
                self.shields.clear();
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
            Command::Menu => {
                self.menu(at, message);
                return true;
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
            | Command::DomainEnd
            | Command::Appear
            | Command::Disappear
            | Command::LocalGadget
            | Command::FirstEffects
            | Command::Abilities
            | Command::Reaction
            | Command::Team
            | Command::Props
            | Command::Stats
            | Command::Change
            | Command::Stage
            | Command::Loading
            | Command::StageTimer
            | Command::Heartbeat
            | Command::Pings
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

    pub fn latest(&self, monsters: &[u64]) -> Option<&Entity> {
        self.entities.get(&self.latest_id(monsters)?)
    }

    pub fn latest_id(&self, monsters: &[u64]) -> Option<EntityId> {
        let ids = monsters.iter().filter_map(|m| self.latest.get(m));
        ids.max().copied()
    }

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
        if let Some(half) = self.half_end {
            if at - half > DOMAIN_END_MS {
                self.half_end = None;
                self.end = End::Final;
                if let Some(fight) = self.fights.back_mut() {
                    fight.leave_out_next_half();
                }
            }
            return;
        }
        let idle = at - last;
        let over = match self.engaged {
            _ if let Some(end) = self.domain_end => at - end > DOMAIN_END_MS,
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
            self.domain_end = None;
            let casts = std::mem::take(&mut self.early_casts);
            let motions = std::mem::take(&mut self.early_motions);
            let buffs = self.concerning_buffs();
            if let Some(fight) = self.fights.back_mut() {
                fight.casts.extend(casts);
                fight.motions.extend(motions);
                let known = fight.field.last().map_or(i64::MIN, |(since, _)| *since);
                let missed = self.played.iter().filter(|(since, _)| *since > known);
                fight.field.extend(missed);
                buffs::catch_up(&mut fight.buffs, buffs);
            }
        } else if new_try {
            self.end = End::Final;
        }
    }

    /// Enemies are gone, even if the fight may still go on.
    fn released(&self) -> bool {
        if self.timing() {
            return false;
        }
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
        let recent = |at: i64| now - at <= OPENING_MS;
        let early = self.early_casts.iter().filter(|c| recent(c.at));
        let casts: Vec<Cast> = early.copied().collect();
        let early = self.early_motions.iter().filter(|m| recent(m.at));
        let motions = early.copied().collect();
        (!casts.is_empty()).then(|| {
            Cow::Owned(Fight {
                casts,
                motions,
                ..Fight::default()
            })
        })
    }

    pub fn finished(&self) -> impl Iterator<Item = &Fight> {
        let going_on = usize::from(!self.over());
        let newest = self.fights.iter().enumerate().rev();
        let last = self.fights.len();
        newest
            .filter(move |(i, _)| i + going_on < last)
            .map(|(_, fight)| fight)
            .filter(|f| !f.hits.is_empty())
    }

    pub fn split(&mut self) {
        if self.fights.back().is_some_and(|f| f.last_at().is_some()) {
            self.push_fight();
        }
    }

    fn dispatch(&mut self, at: i64, command: Command, message: Message) {
        match command {
            Command::Union => {
                let p = protocol::current();
                for (id, body) in p.open(p.union.command, message.bytes()) {
                    if let (Some(inner), Some(body)) = (p.identify(id), Message::new(body)) {
                        self.dispatch(at, inner, body);
                    }
                }
            }
            Command::Combat => self.actions(at, message),
            Command::Engaged => self.engaged(at, message),
            Command::DomainEnd => self.domain_end = Some(at),
            Command::Appear => self.appear(at, message),
            Command::Disappear => self.picked_up(at, message),
            Command::LocalGadget => self.local_gadget(at, message),
            Command::FirstEffects => self.first_effects(at, message),
            Command::Abilities => self.added_abilities(at, message),
            Command::Reaction => self.reports(at, message),
            Command::Cast => {
                self.never_stopped(at);
                self.press(at, message);
            }
            Command::Stage => {
                let p = &protocol::current().stage;
                self.enter_stage(message.message(p.info).and_then(|m| m.int(p.id)));
            }
            Command::Loading => {
                let id = protocol::current().loading.stage(message);
                if id.is_some() {
                    self.enter_stage(id);
                }
            }
            Command::StageTimer => self.stage_timer(at, message),
            Command::Heartbeat => self.heartbeat(at, message),
            Command::Pings => self.pings(at, message),
            Command::Team if self.lobby => {}
            Command::Team => self.new_team(at, message),
            Command::Props => self.changed_props(at, message),
            Command::Stats => self.changed_stats(at, message),
            Command::Change => self.explain(at, message),
            _ => {}
        }
    }

    fn actions(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        for entry in message.messages(p.combat.entry) {
            let Some(data) = entry.message(p.combat.data) else {
                continue;
            };
            let kind = entry.int(p.combat.kind);
            if kind == Some(p.combat.motion) {
                self.motion(at, data);
            } else if kind == Some(p.combat.heal) {
                self.heal(at, data);
            } else if kind == Some(p.combat.hit)
                && let Some(result) = data.message(p.hit.result)
            {
                self.hit(at, result);
            }
        }
    }

    fn engaged(&mut self, at: i64, message: Message) {
        let monsters = message.ints(protocol::current().engaged.monster);
        self.resume(at, &monsters, None);
        let any = !monsters.is_empty();
        if any {
            self.never_stopped(at);
        }
        self.engaged = match self.engaged {
            _ if any => Engaged::Yes { at },
            Engaged::No { since } => Engaged::No { since },
            _ => Engaged::No { since: at },
        };
    }

    fn push_fight(&mut self) {
        self.fights.push_back(Fight::default());
        if self.fights.len() > KEPT_FIGHTS {
            self.fights.pop_front();
        }
    }
}

/// The last fight, going on or able to resume: what is put on characters in between
/// still ends there.
fn unfinished(fights: &mut VecDeque<Fight>, end: End) -> Option<&mut Fight> {
    let last = fights.back_mut();
    last.filter(|fight| end != End::Final && fight.last_at().is_some())
}

fn running(fights: &mut VecDeque<Fight>, end: End) -> Option<&mut Fight> {
    let last = fights.back_mut();
    last.filter(|fight| end == End::Running && fight.last_at().is_some())
}
