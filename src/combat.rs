//! Follows fights: who hits, who gets hit, how hard.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::endgame::Endgame;
use crate::gear;
use crate::origins::{self, Origin};
use crate::protocol::*;
use crate::steps;
use crate::tracker;
use crate::tree::Message;

/// After this long without a hit, the next one opens a new fight.
const FIGHT_GAP_MS: i64 = 10_000;
const KEPT_FIGHTS: usize = 20;
const REMEMBERED_HITS: usize = 512;
/// An action this shortly before the first hit belongs to the fight.
const OPENING_MS: i64 = 8_000;
const KEPT_CASTS: usize = 128;
/// Beyond this, in metres, the character is far from the enemy.
const FAR: f32 = 8.0;

fn sum(hits: &[Hit]) -> f64 {
    hits.iter().fold(0.0, |sum, h| sum + f64::from(h.damage))
}

pub type EntityId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Avatar(u64),
    Monster(u64),
    /// Summon, projectile, trap… and the entity that placed it.
    Gadget {
        owner: Option<EntityId>,
    },
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub kind: Kind,
    pub level: Option<u64>,
    pub hp: Option<f32>,
    pub max_hp: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Hit {
    /// Unix milliseconds.
    pub at: i64,
    pub attacker: EntityId,
    pub source: Source,
    /// Dealt by one of the character's summons.
    pub indirect: bool,
    pub target: EntityId,
    pub damage: f32,
    pub crit: bool,
    pub element: Element,
    pub origin: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// Some reactions and the environment: the game then names the world or the
    /// target itself, without saying which character caused it.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

    pub fn name(self) -> &'static str {
        match self {
            Self::Physical => "Physique",
            Self::Pyro => "Pyro",
            Self::Hydro => "Hydro",
            Self::Dendro => "Dendro",
            Self::Electro => "Électro",
            Self::Cryo => "Cryo",
            Self::Anemo => "Anémo",
            Self::Geo => "Géo",
            Self::Other(_) => "Autre",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cast {
    pub at: i64,
    pub avatar: u64,
    pub kind: Move,
    /// A burst that costs energy: the press may have done nothing.
    pub paid: bool,
}

/// A fight: hits dealt to enemies, then hits taken by the team.
#[derive(Clone, Debug, Default)]
pub struct Fight {
    pub hits: Vec<Hit>,
    pub taken: Vec<Hit>,
    /// Damage enemies deal to themselves, left out of the team's totals.
    pub self_inflicted: Vec<Hit>,
    /// Enemies hit, with up-to-date HP.
    pub enemies: BTreeMap<EntityId, Entity>,
    /// Game mode at the first hit.
    pub endgame: Option<Endgame>,
    /// Team characters at the first hit, in order.
    pub team: Vec<u64>,
    /// Actions performed, including just before the first hit.
    pub casts: Vec<Cast>,
    /// Distance from the active character to the nearest enemy, in metres.
    pub distances: Vec<(i64, f32)>,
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

    /// Milliseconds spent far from every enemy, between the first and last hit.
    /// `None` if positions were not recorded.
    pub fn away(&self) -> Option<i64> {
        let (start, end) = (self.hits.first()?.at, self.hits.last()?.at);
        self.distances.first()?;
        let next = self.distances.iter().skip(1).map(|(at, _)| *at);
        let spans = self.distances.iter().zip(next.chain([end]));
        let far = spans.filter(|((_, distance), _)| *distance > FAR);
        Some(
            far.map(|((from, _), to)| (to.min(end) - (*from).max(start)).max(0))
                .sum(),
        )
    }

    pub fn started(&self) -> Option<i64> {
        self.hits.first().map(|h| h.at)
    }

    /// Damage grouped into slices of `step` milliseconds.
    pub fn timeline(&self, step: i64) -> Vec<f64> {
        let Some(start) = self.started() else {
            return Vec::new();
        };
        let mut slices = Vec::new();
        for hit in &self.hits {
            let slice = ((hit.at - start).max(0) / step.max(1)) as usize;
            if slices.len() <= slice {
                slices.resize(slice + 1, 0.0);
            }
            slices[slice] += f64::from(hit.damage);
        }
        slices
    }

    pub fn best(&self) -> Option<&Hit> {
        self.hits
            .iter()
            .max_by(|a, b| a.damage.total_cmp(&b.damage))
    }

    /// From the first to the last hit dealt, at least one second.
    pub fn seconds(&self) -> f64 {
        match (self.hits.first(), self.hits.last()) {
            (Some(first), Some(last)) => ((last.at - first.at) as f64 / 1000.0).max(1.0),
            _ => 0.0,
        }
    }

    pub fn dps(&self) -> f64 {
        if self.hits.is_empty() {
            return 0.0;
        }
        self.total() / self.seconds()
    }

    /// Totals per character, highest damage first.
    pub fn shares(&self) -> Vec<Share> {
        let mut shares: Vec<Share> = Vec::new();
        for hit in &self.hits {
            let index = shares.iter().position(|s| s.source == hit.source);
            let index = index.unwrap_or_else(|| {
                shares.push(Share {
                    source: hit.source,
                    damage: 0.0,
                    hits: 0,
                    crits: 0,
                    best: 0.0,
                    origins: Vec::new(),
                });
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

    /// DPS over the last `window` milliseconds before `now`.
    pub fn recent_dps(&self, now: i64, window: i64) -> f64 {
        let recent = self.hits.iter().rev().take_while(|h| now - h.at <= window);
        let damage: f64 = recent.map(|h| f64::from(h.damage)).sum();
        // At the very start, the window is not full yet.
        let elapsed = self.started().map_or(window, |at| now - at);
        damage * 1000.0 / elapsed.clamp(1000, window) as f64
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

    pub fn last_at(&self) -> Option<i64> {
        let last = |hits: &[Hit]| hits.last().map(|h| h.at);
        last(&self.hits)
            .max(last(&self.taken))
            .max(last(&self.self_inflicted))
    }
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
    /// Last entity to appear for each monster.
    latest: HashMap<u64, EntityId>,
    /// Every entity that has been in the team since login.
    own: HashSet<EntityId>,
    /// Hash of each effect, by caster and number.
    abilities: HashMap<(EntityId, u64), u64>,
    /// Origin of projectiles and summons.
    made_by: HashMap<EntityId, Origin>,
    /// The current or last fight is over.
    pub fights: VecDeque<Fight>,
    /// Actions performed outside a fight, for the next one.
    early_casts: VecDeque<Cast>,
    /// Last known position and state of each entity.
    places: HashMap<EntityId, ([f32; 3], u64)>,
    /// Last team character to have moved.
    mover: Option<EntityId>,
    /// A loading screen has happened since the last hit.
    ended: bool,
    seen: VecDeque<HitKey>,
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

impl Combat {
    /// True if the command is about combat: the display needs a refresh.
    pub fn command(&mut self, at: i64, id: u16, message: &[u8]) -> bool {
        if id == SCENE {
            // Entering, leaving or restarting: the next hit opens a fight.
            self.ended = true;
            self.early_casts.clear();
            self.places.clear();
            self.mover = None;
            return false;
        }
        if ![
            UNION,
            COMBAT,
            APPEAR,
            LOCAL_GADGET,
            ABILITIES,
            TEAM,
            PROPS,
            CAST,
        ]
        .contains(&id)
        {
            return false;
        }
        let Some(message) = Message::new(message) else {
            return false;
        };
        self.dispatch(at, id, message);
        true
    }

    /// Call when the game is closed: entity IDs are no longer valid.
    pub fn reset(&mut self) {
        self.split();
        self.entities.clear();
        self.team.clear();
        self.on_field = None;
        self.endgame = None;
        self.latest.clear();
        self.own.clear();
        self.abilities.clear();
        self.made_by.clear();
        self.early_casts.clear();
        self.places.clear();
        self.mover = None;
        self.seen.clear();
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

    /// Ends the current fight: the next hit opens a new one.
    pub fn split(&mut self) {
        if self.fights.back().is_some_and(|f| f.last_at().is_some()) {
            self.push_fight();
        }
    }

    fn dispatch(&mut self, at: i64, id: u16, message: Message) {
        match id {
            UNION => {
                for item in message.messages(UNION_ITEM) {
                    let inner = item
                        .int(UNION_ITEM_ID)
                        .and_then(|id| u16::try_from(id).ok());
                    if let (Some(inner), Some(body)) = (inner, item.message(UNION_ITEM_BODY))
                        && inner != UNION
                    {
                        self.dispatch(at, inner, body);
                    }
                }
            }
            COMBAT => {
                for entry in message.messages(COMBAT_ENTRY) {
                    let Some(data) = entry.message(COMBAT_ENTRY_DATA) else {
                        continue;
                    };
                    match entry.int(COMBAT_ENTRY_KIND) {
                        Some(COMBAT_KIND_HIT) => {
                            if let Some(result) = data.message(HIT_RESULT) {
                                self.hit(at, result);
                            }
                        }
                        Some(COMBAT_KIND_MOTION) => self.motion(at, data),
                        _ => {}
                    }
                }
            }
            APPEAR => {
                for entity in message.messages(APPEAR_ENTITY) {
                    let Some(id) = self.entity(entity) else {
                        continue;
                    };
                    // Only the active character appears; in co-op, other
                    // players' characters do too.
                    if let Some(Kind::Avatar(avatar)) = self.kind(id)
                        && (self.team.is_empty() || self.team_avatars().contains(&avatar))
                    {
                        self.on_field = Some(avatar);
                    }
                }
            }
            LOCAL_GADGET => {
                if let Some(id) = message.int(LOCAL_GADGET_ID) {
                    let owner = message.int(LOCAL_GADGET_OWNER);
                    let kind = message.int(LOCAL_GADGET_TYPE);
                    let ability = message
                        .message(LOCAL_GADGET_ABILITY)
                        .and_then(|name| name.int(ABILITY_NAME_HASH));
                    // An object of unknown origin keeps its creator's.
                    let origin = ability
                        .and_then(origins::ability)
                        .or_else(|| origins::gadget(kind?))
                        .or_else(|| self.made_by.get(&owner?).copied());
                    match origin {
                        Some(origin) => self.made_by.insert(id, origin),
                        None => self.made_by.remove(&id),
                    };
                    let entity = Entity {
                        kind: Kind::Gadget { owner },
                        level: None,
                        hp: None,
                        max_hp: None,
                    };
                    self.entities.insert(id, entity);
                    if let Some(step) = steps::gadget(kind, ability) {
                        self.step(at, owner, step);
                    }
                }
            }
            ABILITIES => {
                for entry in message.messages(ABILITIES_ENTRY) {
                    if let Some(entity) = entry.int(ABILITIES_ENTRY_ENTITY)
                        && let Some(data) = entry.message(ABILITIES_ENTRY_DATA)
                        && let Some(added) = data.message(ABILITIES_ENTRY_ADDED)
                    {
                        self.ability(entity, added);
                    }
                }
            }
            CAST => {
                let skill = message.int(CAST_SKILL);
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
                        });
                    }
                }
            }
            TEAM => {
                let team: Vec<EntityId> = message
                    .messages(TEAM_MEMBER)
                    .filter_map(|m| self.entity(m.message(TEAM_MEMBER_ENTITY)?))
                    .collect();
                if !team.is_empty() {
                    self.own.extend(&team);
                    self.team = team;
                    self.claim_early_hits();
                }
            }
            PROPS => {
                let id = message.int(PROPS_ENTITY);
                if let Some(entity) = id.and_then(|id| self.entities.get_mut(&id)) {
                    entity.props(message, PROPS_PROP);
                    // The game reuses the same ID for the next boss: a finished
                    // fight, or a dead enemy, no longer changes.
                    let ended = self.ended;
                    let fight = self.fights.back_mut().filter(|fight| {
                        !ended
                            && fight
                                .last_at()
                                .is_some_and(|last| at - last <= FIGHT_GAP_MS)
                    });
                    if let Some(enemy) = fight.and_then(|f| f.enemies.get_mut(&id?))
                        && enemy.kind == entity.kind
                        && enemy.hp != Some(0.0)
                    {
                        *enemy = entity.clone();
                    }
                }
            }
            _ => {}
        }
    }

    fn running(&mut self, at: i64) -> Option<&mut Fight> {
        let ended = self.ended;
        self.fights.back_mut().filter(|f| {
            let last = f.last_at();
            !ended && last.is_some_and(|last| at - last <= FIGHT_GAP_MS)
        })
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
            });
        }
    }

    fn motion(&mut self, at: i64, data: Message) {
        let (Some(id), Some(info)) = (data.int(MOTION_ENTITY), data.message(MOTION_INFO)) else {
            return;
        };
        let state = info.int(MOTION_STATE).unwrap_or_default();
        let before = self.places.get(&id).copied();
        // A zero coordinate is omitted; without a position, the old one still holds.
        let place = match info.message(MOTION_POSITION) {
            Some(p) => [1, 2, 3].map(|axis| p.float(axis).unwrap_or_default()),
            None => match before {
                Some((place, _)) => place,
                None => return,
            },
        };
        self.places.insert(id, (place, state));
        if self.team.contains(&id) {
            self.mover = Some(id);
            if before.map(|(_, state)| state) != Some(state) {
                match state {
                    MOTION_DASH => self.step(at, Some(id), Move::Dash),
                    MOTION_JUMP => self.step(at, Some(id), Move::Jump),
                    _ => {}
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
        let places = std::mem::take(&mut self.places);
        if let Some(fight) = self.running(at) {
            let alive = fight.enemies.iter().filter(|(_, e)| e.hp != Some(0.0));
            let distances = alive.filter_map(|(id, _)| {
                let (there, _) = places.get(id)?;
                // Height is ignored: some enemies fly.
                Some((here[0] - there[0]).hypot(here[2] - there[2]))
            });
            if let Some(nearest) = distances.min_by(f32::total_cmp) {
                fight.distances.push((at, nearest));
            }
        }
        self.places = places;
    }

    fn cast(&mut self, cast: Cast) {
        if let Some(fight) = self.running(cast.at) {
            fight.casts.push(cast);
            return;
        }
        self.early_casts.push_back(cast);
        if self.early_casts.len() > KEPT_CASTS {
            self.early_casts.pop_front();
        }
    }

    fn ability(&mut self, caster: EntityId, ability: Message) {
        let name = ability.message(ABILITY_NAME);
        if let Some(hash) = name.and_then(|n| n.int(ABILITY_NAME_HASH))
            && let Some(number) = ability.int(ABILITY_NUMBER)
        {
            self.abilities.insert((caster, number), hash);
        }
    }

    fn entity(&mut self, message: Message) -> Option<EntityId> {
        let id = message.int(ENTITY_ID)?;
        let state = message
            .message(ENTITY_ABILITIES)
            .and_then(|a| a.message(ENTITY_ABILITIES_STATE));
        if let Some(state) = state {
            for ability in state.messages(ENTITY_ABILITY) {
                self.ability(id, ability);
            }
        }
        let kind = if let Some(avatar) = message.message(ENTITY_AVATAR) {
            Kind::Avatar(avatar.int(ENTITY_AVATAR_ID)?)
        } else if let Some(monster) = message.message(ENTITY_MONSTER) {
            Kind::Monster(monster.int(ENTITY_MONSTER_ID)?)
        } else {
            let gadget = message.message(ENTITY_GADGET)?;
            Kind::Gadget {
                owner: gadget.int(ENTITY_GADGET_OWNER),
            }
        };
        if let Kind::Monster(monster) = kind {
            self.latest.insert(monster, id);
        }
        let mut entity = Entity {
            kind,
            level: tracker::level(message),
            hp: None,
            max_hp: None,
        };
        entity.props(message, ENTITY_PROP);
        self.entities.insert(id, entity);
        Some(id)
    }

    fn hit(&mut self, at: i64, result: Message) {
        let (Some(attacker), Some(target)) = (result.int(HIT_ATTACKER), result.int(HIT_TARGET))
        else {
            return;
        };
        let damage = result.float(HIT_DAMAGE).unwrap_or_default();
        let key = HitKey {
            attacker,
            target,
            stamp: result.int(HIT_STAMP),
            serial: result.int(HIT_SERIAL),
            damage: result.float(HIT_SENT_DAMAGE).unwrap_or(damage).to_bits(),
        };
        if self.seen.contains(&key) {
            return;
        }
        self.seen.push_back(key);
        if self.seen.len() > REMEMBERED_HITS {
            self.seen.pop_front();
        }

        let ability = result.message(HIT_ABILITY);
        let caster = ability.and_then(|a| a.int(HIT_ABILITY_CASTER));
        let number = ability.and_then(|a| a.int(HIT_ABILITY_NUMBER));
        // Even with no damage, as on an untouchable enemy, the attack was made.
        let event = result.int(HIT_EVENT).and_then(steps::event);
        let place = ability.and_then(|a| a.int(HIT_ABILITY_PLACE));
        let step = event.or_else(|| {
            let name = self.abilities.get(&(caster?, number?))?;
            steps::ability(*name, place.unwrap_or_default())
        });
        if let Some(step) = step
            && attacker == caster.unwrap_or(attacker)
        {
            self.step(at, Some(attacker), step);
        }
        if !(damage > 0.0 && damage.is_finite()) {
            return;
        }

        // Reactions also have the target as attacker, but the world as caster:
        // only an effect cast by the target itself is set apart.
        let self_inflicted = attacker == target
            && caster == Some(target)
            && matches!(self.kind(target), Some(Kind::Monster(_)));
        let (source, indirect) = if self_inflicted {
            (Source::SelfInflicted, false)
        } else {
            self.origin(attacker, target)
        };
        let hit = Hit {
            at,
            attacker,
            source,
            indirect,
            target,
            damage,
            crit: result.int(HIT_CRIT) == Some(1),
            element: Element::new(result.int(HIT_ELEMENT).unwrap_or_default()),
            origin: self.hit_origin(attacker, caster, number),
        };
        let taken = matches!(self.kind(target), Some(Kind::Avatar(_)));
        // Crates, barrels and other props do not count.
        if !taken && matches!(self.kind(target), Some(Kind::Gadget { .. })) {
            return;
        }

        let last = self.fights.back().and_then(Fight::last_at);
        let over = last.is_some_and(|last| self.ended || at - last > FIGHT_GAP_MS);
        if self.fights.is_empty() || over {
            self.push_fight();
        }
        self.ended = false;
        let team = self.team_avatars();
        if let Some(fight) = self.fights.back_mut() {
            if fight.last_at().is_none() {
                fight.endgame = self.endgame;
                fight.team = team;
                let mut early = std::mem::take(&mut self.early_casts);
                early.retain(|c| at - c.at <= OPENING_MS);
                fight.casts.extend(early);
            }
            if taken {
                fight.taken.push(hit);
            } else {
                if let Some(enemy) = self.entities.get(&target) {
                    fight.enemies.insert(target, enemy.clone());
                }
                if self_inflicted {
                    fight.self_inflicted.push(hit);
                } else {
                    fight.hits.push(hit);
                }
            }
        }
        self.measure(at);
    }

    /// The team is sometimes announced just after its first hits.
    fn claim_early_hits(&mut self) {
        for hit in self.fights.back_mut().into_iter().flat_map(|f| &mut f.hits) {
            if let Source::Avatar { entity, team, .. } = &mut hit.source {
                *team |= self.own.contains(entity);
            }
        }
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
        let made_by = |id: EntityId| self.made_by.get(&id).copied();
        named
            .or_else(|| made_by(caster?))
            .or_else(|| made_by(attacker))
            .unwrap_or(Origin::Other)
    }

    /// Goes from a summon back to its owner.
    fn origin(&self, attacker: EntityId, target: EntityId) -> (Source, bool) {
        if attacker == target {
            return (Source::Unattributed, false);
        }
        let mut id = attacker;
        for depth in 0..5 {
            let source = match self.kind(id) {
                Some(Kind::Avatar(avatar)) => Source::Avatar {
                    entity: id,
                    avatar,
                    team: self.own.contains(&id),
                },
                Some(Kind::Monster(monster)) => Source::Monster(monster),
                Some(Kind::Gadget { owner: Some(owner) }) => {
                    id = owner;
                    continue;
                }
                _ => break,
            };
            return (source, depth > 0);
        }
        (Source::Unattributed, false)
    }
}

impl Entity {
    fn props(&mut self, message: Message, field: u32) {
        for prop in message.messages(field) {
            // A zero value may be omitted.
            let value = prop.float(PROP_VALUE).unwrap_or_default();
            match prop.int(PROP_ID) {
                Some(PROP_HP) => self.hp = Some(value),
                Some(PROP_MAX_HP) => self.max_hp = Some(value),
                _ => {}
            }
        }
    }
}
