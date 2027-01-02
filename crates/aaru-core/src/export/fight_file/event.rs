//! The lines of the file.

use serde::Serialize;

use super::{action, element};
use crate::combat::origins::Origin;
use crate::combat::reactions::Reaction;
use crate::combat::{EntityId, Fight, Hit, Kind, Source, origins};

const ALLY: &str = "ally";

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Event {
    Hit(Blow),
    /// What a shield took. Not a `hit`: readers add those up to get the DPS.
    Absorbed(Blow),
    /// What a shield of the team stopped.
    Blocked(Blow),
    Reaction {
        from: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reaction: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reaction_id: Option<u64>,
    },
    Buff {
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
        from: Option<String>,
        to: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        origin: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        origin_id: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability_hash: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        on_field: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        hits: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stacks: Option<u32>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        on_cryo: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        only: Option<&'static str>,
        stats: Vec<Change>,
    },
    Press {
        by: String,
        action: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        skill: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        held: Option<bool>,
    },
    /// What was left of a cooldown changed, other than with time.
    Cooldown {
        of: String,
        action: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        skill: Option<u64>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        start: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        reset: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        share: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        seconds: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability_hash: Option<u64>,
    },
    Move {
        by: String,
        action: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        step: Option<u8>,
    },
    Distance {
        by: String,
        meters: f64,
    },
    /// Where someone was, as the game told it.
    Position {
        of: String,
        at: [f64; 3],
    },
    Motion {
        by: String,
        state: &'static str,
    },
    /// An element put on an enemy without a reaction.
    Application {
        from: Option<String>,
        to: String,
        element: &'static str,
    },
    /// What is left of an element on an enemy.
    Aura {
        of: String,
        aura: &'static str,
        left: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        rate: Option<f64>,
    },
    /// HP given, whether or not there was room for them.
    Heal {
        from: Option<String>,
        to: String,
        amount: f64,
        gained: f64,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        food: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability_hash: Option<u64>,
    },
    Shield {
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
        from: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability_hash: Option<u64>,
    },
    Particle {
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
        from: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        element: Option<&'static str>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        orb: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability_hash: Option<u64>,
    },
    /// Someone comes onto the field.
    Swap {
        to: String,
    },
    /// Frames per second of the player's game.
    Fps {
        value: f64,
    },
    /// In milliseconds.
    Ping {
        value: f64,
    },
    Hp(Level),
    Energy(Level),
    #[serde(rename = "special_energy")]
    SpecialEnergy(Level),
    /// Bond of Life.
    Bond(Level),
}

#[derive(Serialize)]
pub(super) struct Level {
    pub(super) of: String,
    pub(super) value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) change: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) cause: Option<&'static str>,
    /// Who made what was picked up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) element: Option<&'static str>,
}

#[derive(Serialize)]
pub struct Change {
    pub(super) stat: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) attacks: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) elements: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) reactions: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) value: Option<f64>,
}

#[derive(Serialize)]
pub(super) struct Blow {
    from: Option<String>,
    to: String,
    damage: f32,
    crit: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) element: Option<&'static str>,
    origin: Origin,
    summon: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    ability: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ability_hash: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gadget: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reaction: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    counts_as: Option<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) on_cryo: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    step: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    impact: Option<[f64; 3]>,
}

/// To the centimetre.
pub(super) fn point(point: [f32; 3]) -> [f64; 3] {
    point.map(|axis| (f64::from(axis) * 100.0).round() / 100.0)
}

#[derive(Serialize)]
pub(super) struct Timed {
    pub(super) t: i64,
    #[serde(flatten)]
    pub(super) event: Event,
}

pub(super) struct Refs<'a> {
    pub(super) fight: &'a Fight,
    pub(super) team: Vec<u64>,
    pub(super) enemies: Vec<(EntityId, u64)>,
}

impl<'a> Refs<'a> {
    pub(super) fn new(fight: &'a Fight) -> Self {
        Self {
            fight,
            team: fight.team.clone(),
            enemies: Vec::new(),
        }
    }

    pub(super) fn avatar(&mut self, avatar: u64) -> String {
        let index = self.team.iter().position(|a| *a == avatar);
        let index = index.unwrap_or_else(|| {
            self.team.push(avatar);
            self.team.len() - 1
        });
        format!("c{}", index + 1)
    }

    pub(super) fn enemy(&mut self, entity: EntityId, monster: u64) -> String {
        let enemy = (entity, monster);
        let index = self.enemies.iter().position(|e| *e == enemy);
        let index = index.unwrap_or_else(|| {
            self.enemies.push(enemy);
            self.enemies.len() - 1
        });
        format!("e{}", index + 1)
    }

    /// `None` for a target that is neither an enemy nor one of the player's
    /// characters.
    pub(super) fn target(&mut self, entity: EntityId) -> Option<String> {
        if let Some(avatar) = self.fight.own.get(&entity) {
            return Some(self.avatar(*avatar));
        }
        match self.fight.enemies.get(&entity)?.kind {
            Kind::Monster(monster) => Some(self.enemy(entity, monster)),
            _ => None,
        }
    }

    /// `None` if it is not a character.
    pub(super) fn character(&mut self, source: Source) -> Option<String> {
        match source {
            Source::Avatar { team: false, .. } => Some(ALLY.into()),
            Source::Avatar { avatar, .. } => Some(self.avatar(avatar)),
            _ => None,
        }
    }

    pub(super) fn blow(&mut self, hit: &Hit) -> Option<Blow> {
        let to = self.target(hit.target)?;
        let from = match hit.source {
            Source::Monster(monster) => Some(self.enemy(hit.owner, monster)),
            Source::SelfInflicted => Some(to.clone()),
            source => self.character(source),
        };
        let ability = hit.ability.and_then(origins::name);
        let (action, step) = hit.step.map(action).unzip();
        Some(Blow {
            from,
            to,
            damage: hit.damage,
            crit: hit.crit,
            element: element(hit.element),
            origin: hit.origin,
            summon: hit.is_summon(),
            ability,
            ability_hash: hit.ability.filter(|_| ability.is_none()),
            gadget: hit.gadget,
            reaction: hit.boost.and_then(Reaction::key),
            counts_as: self.fight.counts_as(hit).and_then(Reaction::key),
            on_cryo: hit.on_cryo,
            action,
            step: step.flatten(),
            impact: hit.impact.map(point),
        })
    }
}
