//! How much of each element is left on the enemies.

use std::collections::HashMap;

use super::{AuraLevel, Combat, EntityId, Fight, Kind, unfinished};
use crate::combat::fight::Aura;
use crate::combat::origins::hash;
use crate::protocol;
use crate::protocol::tree::Message;

/// The game counts 25 for what players call 1U.
const UNIT: f32 = 25.0;
/// Two levels closer than this, in U, are the same.
const SAME: f32 = 0.005;

/// An aura on an enemy, by the game's number for it there. Without a level until one is told.
pub(super) type Auras = HashMap<(EntityId, u64), (Aura, Option<AuraLevel>)>;

impl Aura {
    /// What a step of an effect of the world puts on an enemy. Electro-Charged has none of
    /// its own: both elements stay there.
    fn of(effect: u64, step: u64) -> Option<Self> {
        let all = [
            ("Fire", Self::Pyro, 0..=0),
            ("StickWater", Self::Hydro, 0..=0),
            ("Ice", Self::Cryo, 0..=0),
            ("StickElectric", Self::Electro, 0..=0),
            ("StickGrass", Self::Dendro, 0..=0),
            ("Overdose_ApplyModifier", Self::Quicken, 0..=0),
            ("Freeze", Self::Frozen, 1..=2),
            ("Burning", Self::Burning, 0..=5),
            ("Burning_Fuel", Self::BurningFuel, 0..=0),
        ];
        let found = all.into_iter().find(|(name, _, steps)| {
            steps.contains(&step) && hash(&format!("ElementAbility_{name}")) == effect
        });
        found.map(|(_, aura, _)| aura)
    }

    /// The value shared by the enemy's effects that says how much it starts with.
    fn start(self) -> Option<&'static str> {
        Some(match self {
            Self::Pyro => "Ability_Fire_Durability",
            Self::Hydro => "Ability_StickWater_Durability",
            Self::Cryo => "Ability_Ice_Durability",
            Self::Electro => "Ability_StickElectric_Durability",
            Self::Dendro => "Ability_StickGrass_Durability",
            Self::Quicken => "Ability_Overdose_Durability",
            Self::Frozen => "Ability_Freeze_Durability",
            Self::BurningFuel => "Ability_Burning_Fuel_Durability",
            Self::Burning => return None,
        })
    }

    /// How much goes away each second at first, from the durations of the game's data. The
    /// game then tells when it changes.
    fn rate(self, left: f32) -> f32 {
        match self {
            Self::Burning => 0.0,
            Self::Frozen => 0.4,
            Self::Quicken => left / (6.0 + 5.0 * left),
            _ => left / (7.0 + 3.125 * left),
        }
    }
}

impl AuraLevel {
    /// The same aura later, if nothing touches it.
    #[must_use]
    pub fn later(self, at: i64) -> Self {
        let seconds = (at - self.at).max(0) as f32 / 1000.0;
        let left = (self.left - self.rate * seconds).max(0.0);
        Self { at, left, ..self }
    }
}

impl Fight {
    pub(super) fn note_aura(&mut self, level: AuraLevel) {
        let same = |l: &&AuraLevel| (l.target, l.aura) == (level.target, level.aura);
        let known = self.auras.iter().rev().find(same);
        let expected = known.map_or((0.0, 0.0), |known| (known.later(level.at).left, known.rate));
        let close = |a: f32, b: f32| (a - b).abs() < SAME;
        // Something gone by itself is not told again, whatever its rate was.
        let gone = level.left == 0.0 && expected.0 == 0.0;
        if !gone && !(close(level.left, expected.0) && close(level.rate, expected.1)) {
            self.auras.push(level);
        }
    }
}

impl Combat {
    pub(super) fn aura_starts(&mut self, at: i64, place: (EntityId, u64), effect: u64, step: u64) {
        let (target, _) = place;
        let Some(aura) = Aura::of(effect, step) else {
            return;
        };
        if !matches!(self.kind(target), Some(Kind::Monster(_))) {
            return;
        }
        // Only told when it changes: the last one still holds.
        let told = aura.start().and_then(|name| {
            let (left, _) = self.shared_params.get(&(target, hash(name)))?;
            Some(left / UNIT)
        });
        let left = match aura {
            Aura::Burning => Some(2.0),
            _ => told.filter(|left| left.is_finite() && *left > 0.0),
        };
        let level = left.map(|left| AuraLevel {
            at,
            target,
            aura,
            left,
            rate: aura.rate(left),
        });
        // One of each kind at a time.
        let other = |on: EntityId, kind: Aura| (on, kind) != (target, aura);
        self.auras.retain(|(on, _), (kind, _)| other(*on, *kind));
        self.auras.insert(place, (aura, level));
        self.note_aura(level);
    }

    pub(super) fn aura_ends(&mut self, at: i64, place: (EntityId, u64)) {
        if let Some((aura, _)) = self.auras.remove(&place) {
            self.note_aura(Some(AuraLevel {
                at,
                target: place.0,
                aura,
                left: 0.0,
                rate: 0.0,
            }));
        }
    }

    /// The game tells what is left: the element was put again, a reaction took some, or hits
    /// slow it down.
    pub(super) fn aura_told(
        &mut self,
        at: i64,
        target: EntityId,
        entry: Message,
        data: Option<Message>,
    ) {
        let p = &protocol::current().effect;
        let number = entry.message(p.head).and_then(|h| h.int(p.instance));
        let Some((aura, level)) = number.and_then(|n| self.auras.get_mut(&(target, n))) else {
            return;
        };
        // Zero is left out.
        let value = |field| data.and_then(|d| d.float(field)).unwrap_or_default();
        let (left, rate) = (value(p.left) / UNIT, value(p.rate) / UNIT);
        if !(left.is_finite() && rate.is_finite()) {
            return;
        }
        *level = Some(AuraLevel {
            at,
            target,
            aura: *aura,
            left: left.max(0.0),
            rate: rate.max(0.0),
        });
        let level = *level;
        self.note_aura(level);
    }

    fn note_aura(&mut self, level: Option<AuraLevel>) {
        if let Some(level) = level
            && let Some(fight) = unfinished(&mut self.fights, self.end)
        {
            fight.note_aura(level);
        }
    }

    /// Those already there on the first hit.
    pub(super) fn auras_at(&self, at: i64) -> Vec<AuraLevel> {
        let levels = self.auras.values().filter_map(|(_, level)| *level);
        let mut levels: Vec<_> = levels
            .map(|level| level.later(at))
            .filter(|level| level.left > 0.0)
            .collect();
        levels.sort_by_key(|level| (level.target, level.aura));
        levels
    }
}
