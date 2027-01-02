//! The stats of a character when one of their hits landed: those of their page, plus the
//! buffs of that moment.

use super::stat::{Bonus, Stat};
use super::{Buff, Limits};
use crate::account::roster::{self, Character};
use crate::combat::{Element, EntityId, Fight, Gauge, Hit, Source};

/// What the game adds at times to the base HP, ATK and DEF of a character: in the Stygian
/// Onslaught, and for a reason still unknown elsewhere. Only their HP tell.
const BOOST: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figure {
    pub stat: Stat,
    pub value: f32,
    /// What the fight added, in `value` already.
    pub added: f32,
    /// A buff changes it by an amount we do not know, left out of `value`.
    pub partial: bool,
}

/// The stats of a character at a hit.
#[derive(Clone, Debug)]
pub struct Figures {
    pub stats: Vec<Figure>,
    /// The game gave 20% of the base HP, ATK and DEF without telling: no buff explains it.
    pub untold: bool,
}

/// What the buffs add to one stat.
#[derive(Clone, Copy, Default)]
struct Extra {
    amount: f32,
    partial: bool,
}

impl Extra {
    fn of(buffs: &[&Buff], counts: impl Fn(Stat) -> bool) -> Self {
        let mut extra = Self::default();
        let stats = buffs.iter().flat_map(|b| &b.stats);
        for (_, value) in stats.filter(|(stat, _)| counts(*stat)) {
            match value {
                Some(value) => extra.amount += value,
                None => extra.partial = true,
            }
        }
        extra
    }
}

/// HP, ATK or DEF: a base, a share of it, and points.
struct Main {
    stat: Stat,
    ratio: Stat,
    base: u32,
    total: u32,
}

const HP: Main = Main {
    stat: Stat::Hp,
    ratio: Stat::HpRatio,
    base: roster::BASE_HP,
    total: roster::MAX_HP,
};
const ATK: Main = Main {
    stat: Stat::Atk,
    ratio: Stat::AtkRatio,
    base: roster::BASE_ATTACK,
    total: roster::ATTACK,
};
const DEF: Main = Main {
    stat: Stat::Def,
    ratio: Stat::DefRatio,
    base: roster::BASE_DEFENSE,
    total: roster::DEFENSE,
};

impl Main {
    /// `boost`: a share of the base that no buff tells.
    fn figure(&self, sheet: &Character, buffs: &[&Buff], boost: f32) -> Figure {
        let ratio = Extra::of(buffs, |stat| stat == self.ratio);
        let points = Extra::of(buffs, |stat| stat == self.stat);
        let mut added = (ratio.amount + boost) * sheet.stat(self.base) + points.amount;
        if self.stat == Stat::Atk {
            // Points of base ATK are raised by the ATK% of the character too.
            let raised = buffs.iter().filter(|b| b.raises_base());
            let raised = raised
                .flat_map(|b| &b.stats)
                .filter_map(|(_, value)| *value);
            let share = sheet.stat(roster::ATTACK_RATIO) + ratio.amount + boost;
            added += raised.sum::<f32>() * share;
        }
        Figure {
            stat: self.stat,
            value: sheet.stat(self.total) + added,
            added,
            partial: ratio.partial || points.partial,
        }
    }
}

impl Fight {
    /// `None` without the character's page, as for another player's. Bonuses for some
    /// attacks only are not stats: they stay with the buffs.
    pub fn figures(&self, hit: &Hit) -> Option<Figures> {
        let Source::Avatar { avatar, .. } = hit.source else {
            return None;
        };
        let sheet = self.gear.as_ref()?.character(avatar)?;
        if sheet.stat(roster::BASE_ATTACK) <= 0.0 {
            return None;
        }
        let buffs = self.raising(hit);
        let mut hp = HP.figure(sheet, &buffs, 0.0);
        let mut boost = 0.0;
        // The game counts the buffs in the HP that it sends, and in no other stat.
        if let Some(told) = self.told_max_hp(hit.owner, hit.at) {
            let untold = (told - hp.value) / sheet.stat(roster::BASE_HP);
            if !hp.partial && (untold - BOOST).abs() < 0.002 {
                boost = BOOST;
            }
            hp = Figure {
                stat: Stat::Hp,
                value: told,
                added: told - sheet.stat(roster::MAX_HP),
                partial: false,
            };
        }
        let plain = |stat, id, extra: Extra| Figure {
            stat,
            value: sheet.stat(id) + extra.amount,
            added: extra.amount,
            partial: extra.partial,
        };
        let simple = |stat, id| plain(stat, id, Extra::of(&buffs, |s| s == stat));
        let crit = |bonus: Bonus, id| {
            let stat = bonus.stat();
            plain(stat, id, Extra::of(&buffs, |s| gives(s, bonus, hit)))
        };
        let element = match hit.element {
            Element::Other(_) => None,
            element => roster::DAMAGE_BONUSES.iter().find(|(e, _)| *e == element),
        };
        let damage = element.map(|(element, id)| {
            let own = Stat::ElementDamage(*element);
            let counts = |s| s == own || gives(s, Bonus::Damage, hit);
            plain(own, *id, Extra::of(&buffs, counts))
        });
        let figures = [
            hp,
            ATK.figure(sheet, &buffs, boost),
            DEF.figure(sheet, &buffs, boost),
            simple(Stat::Mastery, roster::ELEMENTAL_MASTERY),
            crit(Bonus::CritRate, roster::CRIT_RATE),
            crit(Bonus::CritDamage, roster::CRIT_DAMAGE),
            simple(Stat::Recharge, roster::ENERGY_RECHARGE),
        ];
        Some(Figures {
            stats: figures.into_iter().chain(damage).collect(),
            untold: boost > 0.0,
        })
    }

    /// The buffs of the attacker that count for this hit and for any other like it.
    fn raising(&self, hit: &Hit) -> Vec<&Buff> {
        let on = self.buffs.iter().filter(|b| b.target == hit.owner);
        let on = on.filter(|b| match b.bonus {
            Some(Limits { only, stacks, .. }) => {
                only.is_none() && stacks.is_none() && self.gives(b, hit)
            }
            None => b.is_active(hit.at),
        });
        on.collect()
    }

    fn told_max_hp(&self, id: EntityId, at: i64) -> Option<f32> {
        let told = self.vitals.iter().filter(|v| v.at <= at);
        let hp = |v: &&super::super::Vital| (v.entity, v.gauge) == (id, Gauge::Hp);
        told.filter(hp).filter_map(|v| v.max).next_back()
    }
}

/// Whether a stat is this bonus, for every kind of attack.
fn gives(stat: Stat, bonus: Bonus, hit: &Hit) -> bool {
    match stat {
        Stat::Limited(own, scope) => {
            // A reaction may not be this hit: see `Scope::includes`.
            let broad = scope.attacks().next().is_none() && scope.reactions().next().is_none();
            own == bonus && broad && stat.concerns(hit)
        }
        plain => plain == bonus.stat(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::account::roster::Roster;
    use crate::combat::Vital;
    use crate::combat::buffs::Scope;
    use crate::combat::origins::{Origin, hash};

    const HERO: EntityId = 1;
    const AVATAR: u64 = 10_000_046;

    fn hit() -> Hit {
        Hit {
            at: 1000,
            attacker: HERO,
            owner: HERO,
            source: Source::Avatar {
                entity: HERO,
                avatar: AVATAR,
                team: true,
            },
            indirect: false,
            target: 2,
            damage: 1.0,
            crit: false,
            element: Element::Pyro,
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

    fn buff(stats: &[(Stat, Option<f32>)]) -> Buff {
        Buff {
            at: 0,
            end: Some(2000),
            target: HERO,
            number: 1,
            source: Source::Unattributed,
            effect: None,
            step: 0,
            stats: stats.to_vec(),
            bonus: None,
            lasts: None,
        }
    }

    fn fight(buffs: Vec<Buff>) -> Fight {
        let mut sheet = Character::newcomer(AVATAR);
        sheet.stats = BTreeMap::from([
            (roster::BASE_HP, 10_000.0),
            (roster::MAX_HP, 15_000.0),
            (roster::BASE_ATTACK, 1000.0),
            (roster::ATTACK_RATIO, 0.5),
            (roster::ATTACK, 1800.0),
            (roster::CRIT_RATE, 0.6),
            (40, 0.466),
        ]);
        let mut gear = Roster::default();
        gear.characters.push(sheet);
        Fight {
            buffs,
            gear: Some(gear),
            ..Fight::default()
        }
    }

    fn told(max: f32) -> Vital {
        Vital {
            at: 500,
            entity: HERO,
            gauge: Gauge::Hp,
            value: 1.0,
            max: Some(max),
            change: None,
            cause: None,
            maker: None,
        }
    }

    fn figure(fight: &Fight, stat: Stat) -> (f32, f32, bool) {
        let figures = fight.figures(&hit()).unwrap().stats;
        let figure = figures.iter().find(|f| f.stat == stat).unwrap();
        (figure.value.round(), figure.added.round(), figure.partial)
    }

    #[test]
    fn adds_the_buffs_of_the_moment() {
        let over = Buff {
            end: Some(900),
            ..buff(&[(Stat::Atk, Some(5000.0))])
        };
        let fight = fight(vec![
            buff(&[(Stat::AtkRatio, Some(0.2)), (Stat::Atk, Some(400.0))]),
            buff(&[(Stat::Mastery, Some(120.0))]),
            over,
        ]);
        assert_eq!(figure(&fight, Stat::Atk), (2400.0, 600.0, false));
        assert_eq!(figure(&fight, Stat::Mastery), (120.0, 120.0, false));
        assert_eq!(figure(&fight, Stat::Hp), (15_000.0, 0.0, false));
    }

    #[test]
    fn says_when_an_amount_is_unknown() {
        let fight = fight(vec![buff(&[(Stat::Atk, None)])]);
        assert_eq!(figure(&fight, Stat::Atk), (1800.0, 0.0, true));
    }

    #[test]
    fn only_counts_what_is_for_every_attack() {
        let scope = |key| Scope::from_key(key).unwrap();
        let limited = |key, value| (Stat::Limited(Bonus::Damage, scope(key)), Some(value));
        let bonus = |stats: &[_]| Buff {
            bonus: Some(Limits::default()),
            ..buff(stats)
        };
        let fight = fight(vec![
            buff(&[(Stat::ElementDamage(Element::Pyro), Some(0.2))]),
            buff(&[(Stat::ElementDamage(Element::Hydro), Some(3.0))]),
            bonus(&[limited(":pyro", 0.1)]),
            bonus(&[limited("normal+charged+plunge:", 5.0)]),
            bonus(&[limited("::swirl", 7.0)]),
        ]);
        let figures = fight.figures(&hit()).unwrap().stats;
        let damage = figures.last().unwrap();
        assert!((damage.value - 0.766).abs() < 1e-4, "{damage:?}");
    }

    #[test]
    fn believes_the_hp_that_the_game_tells() {
        let mut fight = fight(vec![buff(&[(Stat::HpRatio, Some(0.25))])]);
        fight.vitals = vec![told(19_500.0)];
        assert_eq!(figure(&fight, Stat::Hp), (19_500.0, 4500.0, false));
        // 20% of the base more than the buffs give: ATK has them too.
        assert_eq!(figure(&fight, Stat::Atk), (2000.0, 200.0, false));
        assert!(fight.figures(&hit()).unwrap().untold);
        fight.vitals = vec![told(17_500.0)];
        assert_eq!(figure(&fight, Stat::Atk), (1800.0, 0.0, false));
        assert!(!fight.figures(&hit()).unwrap().untold);
    }

    #[test]
    fn the_buff_behind_the_recharge_is_listed() {
        let fight = fight(vec![buff(&[(Stat::Recharge, Some(0.2274))])]);
        let [lines, _] = fight.hit_buffs(&hit());
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn base_atk_is_raised_by_the_ratio() {
        let mavuika = Buff {
            effect: Some(hash("Avatar_Mavuika_Constellation_2")),
            step: 1,
            ..buff(&[(Stat::Atk, Some(200.0))])
        };
        assert_eq!(figure(&fight(vec![mavuika]), Stat::Atk).0, 2100.0);
    }
}
