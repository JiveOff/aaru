//! HP, energy and Bond of Life of the team, HP of the enemies.

use std::collections::HashMap;

use super::{Cause, Combat, EntityId, Fight, Gauge, Heal, Kind, Source, Vital, running};
use crate::protocol::tree::{Message, Value};
use crate::protocol::{self, PROP_HP, PROP_MAX_HP};

/// Current energy, one property per element. Its maximum is `ENERGY_TO_MAX` below.
const PROP_ENERGY: std::ops::RangeInclusive<u64> = 1000..=1006;
/// What some characters have instead, such as Skirk or Mavuika.
const PROP_SPECIAL: u64 = 1007;
/// Bond of Life left, in HP.
const PROP_BOND: u64 = 2004;
const ENERGY_TO_MAX: u64 = 1000 - 70;

/// Latest known properties of each entity: those above and their maximums.
pub(super) type Gauges = HashMap<EntityId, HashMap<u64, f32>>;

impl Gauge {
    /// Of a property or of its maximum, and the property itself.
    fn of(prop: u64) -> Option<(Self, u64)> {
        let current = match prop {
            PROP_MAX_HP => PROP_HP,
            70..=77 => prop + ENERGY_TO_MAX,
            _ => prop,
        };
        let gauge = match current {
            PROP_HP => Self::Hp,
            PROP_SPECIAL => Self::Special,
            PROP_BOND => Self::Bond,
            id if PROP_ENERGY.contains(&id) => Self::Energy,
            _ => return None,
        };
        Some((gauge, current))
    }
}

impl Combat {
    /// Properties of an entity that were just told, all of them if it is `whole`.
    pub(super) fn told(
        &mut self,
        at: i64,
        id: EntityId,
        props: impl Iterator<Item = (u64, f32)>,
        whole: bool,
    ) {
        let kind = self.kind(id);
        if !matches!(kind, Some(Kind::Avatar(_) | Kind::Monster(_))) {
            return;
        }
        let known = self.gauges.entry(id).or_default();
        if whole {
            known.clear();
        }
        known.extend(props.filter(|(prop, value)| Gauge::of(*prop).is_some() && value.is_finite()));
        let team = self.team.contains(&id);
        if let Some(fight) = running(&mut self.fights, self.end) {
            let last = fight.vitals.iter().rev();
            let hp = last
                .filter(|v| v.entity == id)
                .find(|v| v.gauge == Gauge::Hp);
            // The game reuses the number of a dead enemy.
            let same = matches!(kind, Some(Kind::Monster(_)))
                && fight.enemies.get(&id).map(|e| e.kind) == kind
                && hp.is_none_or(|hp| hp.value > 0.0);
            if team && fight.fielded(id) || same {
                fight.note(at, id, &self.gauges);
            }
        }
    }
}

/// The reason of a change can come this long after the new value.
const LATE_REASON_MS: i64 = 50;

impl Combat {
    pub(super) fn heal(&mut self, at: i64, message: Message) {
        let p = &protocol::current().heal;
        let (Some(healer), Some(target)) = (message.int(p.source), message.int(p.target)) else {
            return;
        };
        let amount = message.float(p.amount).unwrap_or_default();
        let gained = message.float(p.gained).unwrap_or_default();
        let food = (p.tag, Value::Bytes(p.food.as_bytes()));
        let food = message.fields().any(|field| field == food);
        if !(amount.is_finite() && gained.is_finite() && amount > 0.0) {
            return;
        }
        let source = if food {
            Source::Unattributed
        } else if healer == target {
            self.source(healer)
        } else {
            self.origin(healer, target).0
        };
        // The game itself fills up the team with absurd amounts, as at the start of a stage.
        let amount = match source {
            _ if food => amount,
            Source::Unattributed if gained <= 0.0 => return,
            Source::Unattributed => gained,
            _ => amount,
        };
        let ability = self.heals_with(at, source, target, message);
        if let Some(fight) = running(&mut self.fights, self.end)
            && fight.fielded(target)
        {
            fight.heals.push(Heal {
                at,
                source,
                food,
                target,
                amount,
                gained,
                ability,
            });
        }
    }

    pub(super) fn explain(&mut self, at: i64, message: Message) {
        let p = &protocol::current().change;
        let gauge = message.int(p.prop).and_then(Gauge::of);
        let (Some(id), Some((gauge, _))) = (message.int(p.entity), gauge) else {
            return;
        };
        let amount = message.float(p.amount).unwrap_or_default();
        if !self.team.contains(&id) || !amount.is_finite() {
            return;
        }
        let cause = if gauge == Gauge::Hp {
            message.int(p.hp_reason).and_then(|reason| match reason {
                r if r == p.healed => Some(Cause::Healing),
                r if r == p.drained => Some(Cause::Drain),
                r if r == p.fallen => Some(Cause::Fall),
                r if r == p.statue => Some(Cause::Statue),
                _ => None,
            })
        } else if gauge == Gauge::Bond {
            message.int(p.bond_reason).and_then(|reason| match reason {
                r if r == p.bond_given => Some(Cause::Talent),
                r if r == p.bond_taken => Some(Cause::Drain),
                r if r == p.bond_paid => Some(Cause::Paid),
                _ => None,
            })
        } else {
            message.int(p.energy_reason).and_then(|r| match r {
                r if r == p.burst => Some(Cause::Burst),
                r if r == p.talent => Some(Cause::Talent),
                r if r == p.picked => message.ints(p.items).first().copied().and_then(Cause::item),
                _ => None,
            })
        };
        let Some(fight) = running(&mut self.fights, self.end) else {
            return;
        };
        if !fight.fielded(id) {
            return;
        }
        let vitals = fight.levels(gauge);
        let mut told = vitals.iter_mut().rev();
        let mut same = told.by_ref().filter(|v| (v.entity, v.gauge) == (id, gauge));
        let Some(last) = same.next() else {
            return;
        };
        let max = last.max.unwrap_or(f32::MAX);
        let counted = last.at == at
            || at - last.at <= LATE_REASON_MS
                && same.next().is_some_and(|before| {
                    let value = (before.value + amount).clamp(0.0, max);
                    (value - last.value).abs() <= 0.01 + last.value * 1e-6
                });
        let explained = Vital {
            change: Some(amount),
            cause,
            maker: None,
            ..*last
        };
        if counted && last.change.is_none() && amount != 0.0 {
            *last = explained;
        } else {
            // Without the new value, which should have come just before.
            let value = (last.value + amount).clamp(0.0, max);
            vitals.push(Vital {
                at,
                value,
                ..explained
            });
        }
    }
}

impl Fight {
    /// Whether this is one of the player's characters in this fight. On leaving a stage,
    /// the usual team is back before the fight is declared over.
    pub fn fielded(&self, id: EntityId) -> bool {
        let avatar = self.own.get(&id);
        avatar.is_some_and(|avatar| self.team.is_empty() || self.team.contains(avatar))
    }

    fn levels(&mut self, gauge: Gauge) -> &mut Vec<Vital> {
        match gauge {
            Gauge::Bond => &mut self.bonds,
            _ => &mut self.vitals,
        }
    }

    /// The most HP this enemy could have while it was being hit: a test dummy goes back to
    /// fewer once the test is over.
    pub fn max_hp(&self, enemy: EntityId) -> Option<f32> {
        let hits = self.hits.iter().chain(&self.absorbed);
        let last = hits.filter(|h| h.target == enemy).map(|h| h.at).max();
        let told = self.vitals.iter().filter(|v| {
            (v.entity, v.gauge) == (enemy, Gauge::Hp) && last.is_some_and(|last| v.at <= last)
        });
        let most = told.filter_map(|v| v.max).max_by(f32::total_cmp);
        most.or_else(|| self.enemies.get(&enemy)?.max_hp)
    }

    pub(super) fn note(&mut self, at: i64, id: EntityId, gauges: &Gauges) {
        let Some(known) = gauges.get(&id) else {
            return;
        };
        let mut found: Vec<(Gauge, f32, Option<f32>)> = Vec::new();
        for (prop, value) in known {
            let Some((gauge, _)) = Gauge::of(*prop).filter(|(_, current)| current == prop) else {
                continue;
            };
            let max = match gauge {
                Gauge::Hp => Some(PROP_MAX_HP),
                Gauge::Energy | Gauge::Special => Some(prop - ENERGY_TO_MAX),
                Gauge::Bond => None,
            };
            let max = max
                .and_then(|max| known.get(&max).copied())
                .filter(|max| *max > 0.0);
            // Skirk also has an energy that she does not use, without a maximum.
            let whole = match gauge {
                Gauge::Hp => true,
                Gauge::Bond => self.own.contains_key(&id),
                _ => max.is_some(),
            };
            if whole {
                found.push((gauge, *value, max));
            }
        }
        found.sort_by_key(|(gauge, ..)| *gauge);
        for (gauge, value, max) in found {
            let vitals = self.levels(gauge);
            let mut last = vitals.iter().rev();
            let last = last.find(|v| (v.entity, v.gauge) == (id, gauge));
            if last.is_none_or(|v| (v.value, v.max) != (value, max)) {
                vitals.push(Vital {
                    at,
                    entity: id,
                    gauge,
                    value,
                    max,
                    change: None,
                    cause: None,
                    maker: None,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::origins::Origin;
    use crate::combat::{Element, End, Entity, Hit, Source};

    const HERO: EntityId = 1;
    const ENEMY: EntityId = 2;

    fn entity(kind: Kind) -> Entity {
        Entity {
            kind,
            level: None,
            hp: None,
            max_hp: None,
            resists: None,
        }
    }

    fn hit(at: i64) -> Hit {
        Hit {
            at,
            attacker: HERO,
            owner: HERO,
            source: Source::Unattributed,
            indirect: false,
            target: ENEMY,
            damage: 1.0,
            crit: false,
            element: Element::Physical,
            origin: Origin::Attack,
            ability: None,
            gadget: None,
            boost: None,
            direct: None,
            on_cryo: false,
            event: None,
            step: None,
            impact: None,
        }
    }

    #[test]
    fn a_fight_cut_in_two_keeps_the_last_amounts() {
        let hero = Kind::Avatar(10_000_089);
        let mut combat = Combat {
            entities: [
                (HERO, entity(hero)),
                (ENEMY, entity(Kind::Monster(20_011_001))),
            ]
            .into(),
            team: vec![HERO],
            end: End::Running,
            ..Combat::default()
        };
        combat.fights.push_back(Fight {
            hits: vec![hit(0), hit(1000)],
            own: [(HERO, 10_000_089)].into(),
            enemies: [(ENEMY, entity(Kind::Monster(20_011_001)))].into(),
            ..Fight::default()
        });
        let mut told = |at, id, props: &[(u64, f32)]| {
            combat.told(at, id, props.iter().copied(), false);
        };
        told(10, HERO, &[(72, 60.0), (1002, 5.0)]);
        told(20, ENEMY, &[(PROP_HP, 50.0)]);
        told(30, HERO, &[(1002, 6.0), (4, 900.0)]);
        told(1010, ENEMY, &[(PROP_HP, 49.0)]);
        told(1020, HERO, &[(1002, f32::NAN)]);
        let next = combat.fights[0].split_off(1000);
        let seen = |fight: &Fight| -> Vec<_> {
            let vitals = fight.vitals.iter();
            vitals.map(|v| (v.at, v.entity, v.value)).collect()
        };
        let before = [(10, HERO, 5.0), (20, ENEMY, 50.0), (30, HERO, 6.0)];
        assert_eq!(seen(&combat.fights[0]), before);
        let after = [(1000, HERO, 6.0), (1000, ENEMY, 50.0), (1010, ENEMY, 49.0)];
        assert_eq!(seen(&next), after);
    }
}
