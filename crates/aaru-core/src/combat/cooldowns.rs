//! What starts, resets or shortens the cooldown of a skill or a burst. The game does not tell
//! the cooldown itself: only the effects that come with its start, or that change it.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use super::buffs::{Token, evaluate};
use super::{Combat, CooldownChange, EntityId, Move, OPENING_MS, Shift, Source, running};
use crate::account::gear;
use crate::combat::origins::{Origin, hash};

type Steps = HashMap<u64, Vec<Given>>;

#[derive(Deserialize)]
struct File {
    effects: HashMap<String, Steps>,
    /// Seconds, and whether the whole cooldown starts as soon as the skill does.
    skills: HashMap<u64, (f32, bool)>,
}

struct Table {
    /// By hash of the effect's name.
    effects: HashMap<u64, (String, Steps)>,
    skills: HashMap<u64, (f32, bool)>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let file: File = serde_json::from_str(include_str!("../../../../data/cooldowns.json"))
        .expect("data/cooldowns.json");
    let effects = file.effects.into_iter();
    Table {
        effects: effects
            .map(|(name, steps)| (hash(&name), (name, steps)))
            .collect(),
        skills: file.skills,
    }
});

/// The cooldown of a skill, in seconds, without what shortens it. `pressed`: only when it is
/// known to start, whole, as soon as the skill does.
pub(super) fn length(skill: u64, pressed: bool) -> Option<f32> {
    let (seconds, at_once) = TABLE.skills.get(&skill)?;
    (*at_once || !pressed).then_some(*seconds)
}

/// What a step of an effect changes as it starts.
#[derive(Deserialize)]
struct Given {
    skill: Option<u64>,
    #[serde(default)]
    slots: Vec<Slot>,
    /// For who made the effect, and not for who has it.
    #[serde(default)]
    caster: bool,
    /// The skill is used: its whole cooldown starts.
    #[serde(default)]
    start: bool,
    /// Share of the whole cooldown added to what is left: -1 for one that is over.
    ratio: Option<f32>,
    #[serde(default)]
    seconds: Vec<Token>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Slot {
    Skill,
    Burst,
}

impl Combat {
    pub(super) fn cooldown_changes(
        &mut self,
        (at, target): (i64, EntityId),
        caster: EntityId,
        ability: Option<(EntityId, u64)>,
        (effect, step): (u64, u64),
    ) {
        let Some(given) = TABLE
            .effects
            .get(&effect)
            .and_then(|(_, steps)| steps.get(&step))
        else {
            return;
        };
        for given in given {
            if given.start && caster != target {
                continue;
            }
            let holder = if given.caster { caster } else { target };
            let source = match self.source(holder) {
                Source::Unattributed => self.origin(holder, 0).0,
                source => source,
            };
            let Source::Avatar {
                avatar, team: true, ..
            } = source
            else {
                continue;
            };
            let shift = match given.ratio {
                _ if given.start => Shift::Start,
                Some(ratio) if ratio <= -1.0 => Shift::Reset,
                Some(ratio) => Shift::Share(ratio),
                None => {
                    let amount = |name: &str| self.amount(ability?, hash(name));
                    match evaluate(&given.seconds, amount) {
                        Some(0.0) => continue,
                        seconds => Shift::Seconds(seconds),
                    }
                }
            };
            for (kind, skill) in given.buttons(avatar) {
                self.cooldown_change(CooldownChange {
                    at,
                    avatar,
                    kind,
                    skill,
                    shift,
                    ability: effect,
                });
            }
        }
    }

    fn cooldown_change(&mut self, change: CooldownChange) {
        if let Some(fight) = running(&mut self.fights, self.end) {
            fight.cooldowns.get_or_insert_default().push(change);
        } else {
            self.early_cooldowns.push_back(change);
            self.early_cooldowns
                .retain(|c| change.at - c.at <= OPENING_MS);
        }
    }
}

impl Given {
    /// Nothing if the skill is another character's.
    fn buttons(&self, avatar: u64) -> Vec<(Move, Option<u64>)> {
        let Some(skill) = self.skill else {
            let slots = self.slots.iter().map(|slot| match slot {
                Slot::Skill => (Move::Skill, None),
                Slot::Burst => (Move::Burst, None),
            });
            return slots.collect();
        };
        let cast = gear::cast(skill).filter(|cast| cast.avatars.contains(&avatar));
        let kind = cast.and_then(|cast| match cast.kind {
            Origin::Skill => Some(Move::Skill),
            Origin::Burst => Some(Move::Burst),
            _ => None,
        });
        kind.map(|kind| (kind, Some(skill))).into_iter().collect()
    }
}

/// The game's internal name for an effect that changes a cooldown.
pub(crate) fn name(effect: u64) -> Option<&'static str> {
    TABLE.effects.get(&effect).map(|(name, _)| name.as_str())
}
