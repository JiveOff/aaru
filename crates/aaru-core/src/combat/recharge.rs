//! How far each character's skill is from being ready again. The game does not tell it: it
//! comes from the uses, the length in the game's data, and what resets or shortens it.

use super::cooldowns::{length, name};
use super::{Cast, CooldownChange, Fight, Move, Shift};
use crate::account::gear;
use crate::export::gcsim::{rotation, rotation_start};

/// A use sooner than this part of the cooldown is another stage of the same skill.
/// Otherwise, something not counted here made it ready sooner.
const STAGE: f32 = 0.7;

#[derive(Clone, Debug, PartialEq)]
pub struct Recharge {
    pub avatar: u64,
    pub uses: Vec<i64>,
    /// When something made it ready again.
    pub resets: Vec<Reset>,
    /// Empty if its cooldown is not known to start with the skill. Otherwise the first one
    /// holds from the start.
    levels: Vec<Level>,
    charges: f32,
    /// The uses were told by the game, not worked out from the presses.
    pub told: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reset {
    pub at: i64,
    /// By the character's weapon, as those of the Sacrificial series.
    pub by_weapon: bool,
}

/// From this time to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Level {
    at: i64,
    /// Uses ready, with the part of the next one that is already back.
    stock: f32,
    /// Milliseconds for one use.
    length: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slope {
    pub from: i64,
    pub to: i64,
    /// How full it is at both ends: 1 when every use is ready.
    pub levels: (f32, f32),
    pub ready: bool,
}

impl Level {
    fn stock_at(self, at: i64, charges: f32) -> f32 {
        let back = (at - self.at).max(0) as f32 / self.length;
        (self.stock + back).min(charges)
    }

    fn when(self, stock: f32) -> i64 {
        self.at + ((stock - self.stock).max(0.0) * self.length).ceil() as i64
    }
}

impl Recharge {
    pub fn is_known(&self) -> bool {
        !self.levels.is_empty()
    }

    /// Seconds left before the skill can be used: 0 when it is ready.
    pub fn left(&self, at: i64) -> Option<f32> {
        let next = self.levels.partition_point(|l| l.at <= at);
        let level = self.levels.get(next.max(1) - 1)?;
        let missing = 1.0 - level.stock_at(at, self.charges);
        Some((missing * level.length / 1000.0).max(0.0))
    }

    pub fn slopes(&self, start: i64, end: i64) -> Vec<Slope> {
        let mut slopes = Vec::new();
        for (i, level) in self.levels.iter().enumerate() {
            let from = if i == 0 { start } else { level.at };
            let to = self.levels.get(i + 1).map_or(end, |next| next.at);
            let mut times = vec![from, level.when(1.0), level.when(self.charges), to];
            times.retain(|t| (from..=to).contains(t));
            times.sort_unstable();
            times.dedup();
            for pair in times.windows(2) {
                let [from, to] = [pair[0], pair[1]];
                let stock = [from, to].map(|t| level.stock_at(t, self.charges));
                slopes.push(Slope {
                    from,
                    to,
                    levels: (stock[0] / self.charges, stock[1] / self.charges),
                    ready: stock[0] >= 0.999,
                });
            }
        }
        slopes
    }
}

impl Fight {
    /// One per character who used their skill, in the order of the team. Nothing for the
    /// fights saved before the resets were kept: a second use would look impossible.
    pub fn recharges(&self) -> Vec<Recharge> {
        let Some(changes) = &self.cooldowns else {
            return Vec::new();
        };
        let pressed = self.skills_pressed();
        let team = self.team.iter();
        team.filter_map(|avatar| {
            let changes = changes.iter().filter(|c| c.avatar == *avatar);
            recharge(*avatar, changes.filter(|c| c.kind == Move::Skill), &pressed)
        })
        .collect()
    }

    fn skills_pressed(&self) -> Vec<Cast> {
        let start = rotation_start(self, i64::MAX).unwrap_or_default();
        let actions = rotation(self).into_iter();
        let skills = actions.filter(|a| a.kind == Move::Skill).filter_map(|a| {
            let mut casts = self.casts.iter();
            casts.find(|c| (c.at, c.avatar, c.kind) == (a.at + start, a.avatar, a.kind))
        });
        let own = |c: &&Cast| {
            let cast = c.skill.and_then(gear::cast);
            cast.is_some_and(|cast| !cast.follows)
        };
        skills.filter(own).copied().collect()
    }
}

fn recharge<'a>(
    avatar: u64,
    changes: impl Iterator<Item = &'a CooldownChange>,
    pressed: &[Cast],
) -> Option<Recharge> {
    let (starts, changes): (Vec<&CooldownChange>, Vec<_>) =
        changes.partition(|c| c.shift == Shift::Start);
    let told = !starts.is_empty();
    let mut uses: Vec<(i64, u64)> = if told {
        let starts = starts.iter();
        starts.filter_map(|c| Some((c.at, c.skill?))).collect()
    } else {
        let own = pressed.iter().filter(|c| c.avatar == avatar);
        own.filter_map(|c| Some((c.at, c.skill?))).collect()
    };
    // Two skills that share the button start together.
    uses.dedup_by_key(|(at, _)| *at);
    let (_, skill) = *uses.first()?;
    let seconds = length(skill, !told);
    let charges = gear::cast(skill).map_or(1, |cast| cast.charges) as f32;
    let mut recharge = Recharge {
        avatar,
        uses: Vec::new(),
        resets: Vec::new(),
        levels: Vec::new(),
        charges,
        told,
    };
    let length = seconds.map(|seconds| seconds * 1000.0);
    let mut now = Level {
        at: i64::MIN / 2,
        stock: charges,
        length: length.unwrap_or(1.0),
    };
    recharge.levels.push(now);

    let uses = uses.into_iter().map(|(at, _)| (at, Shift::Start, 0));
    let changes = changes.into_iter().map(|c| (c.at, c.shift, c.ability));
    let mut events: Vec<_> = uses.chain(changes).collect();
    events.sort_by_key(|(at, ..)| *at);
    for (at, shift, ability) in events {
        let stock = now.stock_at(at, charges);
        let stock = match shift {
            Shift::Start if !told && length.is_some() && stock < STAGE => continue,
            Shift::Start => {
                recharge.uses.push(at);
                stock.max(1.0) - 1.0
            }
            Shift::Reset => {
                let by_weapon = name(ability).is_some_and(|name| name.starts_with("Weapon_"));
                recharge.resets.push(Reset { at, by_weapon });
                stock + 1.0
            }
            Shift::Share(share) => stock - share,
            Shift::Seconds(seconds) => stock - seconds.unwrap_or_default() * 1000.0 / now.length,
        };
        now = Level {
            at,
            stock: stock.clamp(0.0, charges),
            ..now
        };
        recharge.levels.push(now);
    }
    if length.is_none() {
        recharge.levels.clear();
    }
    Some(recharge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::origins::hash;

    const XINGQIU: u64 = 10000025;
    const RAIN: u64 = 10382;

    fn change(at: i64, shift: Shift) -> CooldownChange {
        CooldownChange {
            at,
            avatar: XINGQIU,
            kind: Move::Skill,
            skill: (shift == Shift::Start).then_some(RAIN),
            shift,
            ability: hash("Weapon_Sword_ResetCDWhenSkillHit"),
        }
    }

    fn press(at: i64, avatar: u64, skill: u64) -> Cast {
        Cast {
            at,
            avatar,
            kind: Move::Skill,
            paid: false,
            skill: Some(skill),
            held: false,
        }
    }

    #[test]
    fn a_reset_makes_the_skill_ready_even_unused() {
        let changes = [
            change(1000, Shift::Start),
            change(1300, Shift::Reset),
            change(30_000, Shift::Start),
            change(40_000, Shift::Share(-0.5)),
        ];
        let found = recharge(XINGQIU, changes.iter(), &[]).unwrap();
        assert!(found.told && found.is_known());
        assert_eq!(found.uses, [1000, 30_000]);
        let reset = Reset {
            at: 1300,
            by_weapon: true,
        };
        assert_eq!(found.resets, [reset]);
        assert_eq!(found.left(0), Some(0.0));
        assert!((found.left(1200).unwrap() - 20.8).abs() < 0.01);
        assert_eq!(found.left(1300), Some(0.0));
        assert!((found.left(31_000).unwrap() - 20.0).abs() < 0.01);
        assert!((found.left(40_000).unwrap() - 0.5).abs() < 0.01);
        let ready: Vec<_> = found.slopes(0, 45_000).iter().map(|s| s.ready).collect();
        assert_eq!(ready, [true, false, true, false, false, true]);
    }

    #[test]
    fn works_out_the_uses_that_are_not_told() {
        const RAIDEN: u64 = 10000052;
        // The second one comes too soon to be another use.
        let presses = [0, 3000, 9000].map(|at| press(at, RAIDEN, 10522));
        let found = recharge(RAIDEN, [].into_iter(), &presses).unwrap();
        assert!(!found.told);
        assert_eq!(found.uses, [0, 9000]);
        // Three uses in a row, one every 4 s.
        let presses = [0, 500, 1000].map(|at| press(at, 10000058, 10582));
        let yae = recharge(10000058, [].into_iter(), &presses).unwrap();
        assert_eq!(yae.uses, [0, 500, 1000]);
        assert!((yae.left(1000).unwrap() - 3.0).abs() < 0.01);
        // Its cooldown depends on how it was used.
        let wanderer = [press(0, 10000075, 10752)];
        let wanderer = recharge(10000075, [].into_iter(), &wanderer).unwrap();
        assert!(!wanderer.is_known() && wanderer.left(0).is_none());
        assert_eq!(wanderer.uses, [0]);
    }
}
