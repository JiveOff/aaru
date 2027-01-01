//! What the player does: buttons pressed, hits of a string, dashes, distance.

use super::{Cast, Combat, Distance, EntityId, Gait, Kind, Motion, Move, running};
use crate::account::gear;
use crate::combat::holds;
use crate::combat::origins::Origin;
use crate::combat::steps;
use crate::protocol;
use crate::protocol::tree::Message;

/// Shots further apart than this do not belong to the same string.
const STRING_MS: i64 = 1_000;
/// Shots in a string, for those that have to be counted: Clorinde's.
const STRING_STEPS: u8 = 3;
const KEPT_CASTS: usize = 128;
const KEPT_MOTIONS: usize = 128;

impl Combat {
    pub(super) fn press(&mut self, at: i64, message: Message) {
        let p = protocol::current();
        let skill = message.int(p.cast.skill);
        if skill.is_some_and(holds::is_release) {
            return;
        }
        if let Some(cast) = skill.and_then(gear::cast) {
            let team = self.team_avatars();
            if let Some(avatar) = cast.avatars.iter().find(|a| team.contains(a)) {
                let (kind, paid) = button(cast.kind, skill);
                self.cast(Cast {
                    at,
                    avatar: *avatar,
                    kind,
                    paid,
                    skill,
                    held: false,
                });
            }
        }
    }

    /// A hit or a move by the character itself, if it is in the team: which one, once
    /// numbered.
    pub(super) fn step(&mut self, at: i64, entity: Option<EntityId>, kind: Move) -> Option<Move> {
        let id = entity.filter(|id| self.team.contains(id))?;
        let Some(Kind::Avatar(avatar)) = self.kind(id) else {
            return None;
        };
        Some(self.cast(Cast {
            at,
            avatar,
            kind,
            paid: false,
            skill: None,
            held: false,
        }))
    }

    pub(super) fn motion(&mut self, at: i64, data: Message) {
        let p = protocol::current();
        let (Some(id), Some(info)) = (data.int(p.motion.entity), data.message(p.motion.info))
        else {
            return;
        };
        let state = info.int(p.motion.state).unwrap_or_default();
        let before = self.places.get(&id).copied();
        // A zero coordinate is omitted; without a position, the old one still holds.
        let place = match info.message(p.motion.position) {
            Some(place) => [1, 2, 3].map(|axis| place.float(axis).unwrap_or_default()),
            None => match before {
                Some((place, _)) => place,
                None => return,
            },
        };
        self.places.insert(id, (place, state));
        if self.team.contains(&id) {
            self.mover = Some(id);
            self.moved(at, id);
            if before.map(|(_, state)| state) != Some(state) {
                if state == p.motion.dash {
                    self.step(at, Some(id), Move::Dash);
                } else if state == p.motion.jump {
                    self.step(at, Some(id), Move::Jump);
                }
                self.gait(at, id, gait(state));
            }
        }
        self.measure(at);
    }

    fn gait(&mut self, at: i64, id: EntityId, gait: Gait) {
        let Some(Kind::Avatar(avatar)) = self.kind(id) else {
            return;
        };
        let motion = Motion { at, avatar, gait };
        let same = |m: &Motion| (m.avatar, m.gait) == (avatar, gait);
        if let Some(fight) = running(&mut self.fights, self.end) {
            if !fight.motions.last().is_some_and(same) {
                fight.motions.push(motion);
            }
        } else if !self.early_motions.back().is_some_and(same) {
            self.early_motions.push_back(motion);
            if self.early_motions.len() > KEPT_MOTIONS {
                self.early_motions.pop_front();
            }
        }
    }

    pub(super) fn measure(&mut self, at: i64) {
        let Some((here, _)) = self.mover.and_then(|id| self.places.get(&id)).copied() else {
            return;
        };
        let Some(avatar) = self.mover.and_then(|id| match self.kind(id)? {
            Kind::Avatar(avatar) => Some(avatar),
            _ => None,
        }) else {
            return;
        };
        if let Some(fight) = running(&mut self.fights, self.end) {
            let alive = fight.enemies.iter().filter(|(_, e)| e.hp != Some(0.0));
            let distances = alive.filter_map(|(id, _)| {
                let (there, _) = self.places.get(id)?;
                // Height is ignored: some enemies fly.
                Some((here[0] - there[0]).hypot(here[2] - there[2]))
            });
            // Anything that moves gets here: only keep what changed.
            if let Some(nearest) = distances.min_by(f32::total_cmp)
                && nearest.is_finite()
                && fight
                    .distances
                    .last()
                    .is_none_or(|d| (d.avatar, d.meters) != (avatar, nearest))
            {
                fight.distances.push(Distance {
                    at,
                    avatar,
                    meters: nearest,
                });
            }
        }
    }

    fn cast(&mut self, mut cast: Cast) -> Move {
        if let Some(fight) = running(&mut self.fights, self.end) {
            cast.count(fight.casts.iter());
            fight.casts.push(cast);
            return cast.kind;
        }
        cast.count(self.early_casts.iter());
        self.early_casts.push_back(cast);
        if self.early_casts.len() > KEPT_CASTS {
            self.early_casts.pop_front();
        }
        cast.kind
    }
}

fn gait(state: u64) -> Gait {
    let p = &protocol::current().motion;
    match state {
        s if s == p.still => Gait::Still,
        s if s == p.walk => Gait::Walk,
        s if s == p.run => Gait::Run,
        s if s == p.sprint => Gait::Sprint,
        s if s == p.dash => Gait::Dash,
        s if s == p.jump => Gait::Jump,
        s if s == p.busy || s == p.paused => Gait::Busy,
        _ => Gait::Other,
    }
}

/// What a button does, and whether it costs energy.
fn button(origin: Origin, skill: Option<u64>) -> (Move, bool) {
    match origin {
        Origin::Skill => (Move::Skill, false),
        Origin::Burst => (Move::Burst, skill.is_some_and(gear::is_main_burst)),
        _ => (Move::Press, false),
    }
}

impl Cast {
    /// Reads the button again from its number: fights saved up to 0.1.6 have the skill and
    /// the burst of the Cryo and Dendro Travelers swapped.
    pub(super) fn reread(&mut self) {
        if let Some(cast) = self.skill.and_then(gear::cast) {
            (self.kind, self.paid) = button(cast.kind, self.skill);
        }
    }

    /// Numbers a shot that looks like the others of its string, after `before`.
    fn count<'a>(&mut self, before: impl DoubleEndedIterator<Item = &'a Self>) {
        if self.kind != Move::Normal(steps::NEXT) {
            return;
        }
        let last = before.rev().find(|c| c.kind != Move::Press);
        let step = match last {
            Some(last) if last.avatar == self.avatar && self.at - last.at < STRING_MS => {
                match last.kind {
                    Move::Normal(step) => step % STRING_STEPS,
                    _ => 0,
                }
            }
            _ => 0,
        };
        self.kind = Move::Normal(step + 1);
    }
}
