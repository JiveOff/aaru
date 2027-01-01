//! How the elements come, go and change places.

use std::time::{Duration, Instant};

use gpui_kit::*;

use super::buffs::Buffs;
use super::content::{Damage, Display, Log, Member, Training};
use super::guide::Lead;
use super::nearby::Nearby;
use super::node::Node;
use super::pity::Pity;
use super::{NEW_STEP, pity};
use crate::view::motion::{glide, smooth};

/// Lengths in seconds. The action to play never waits for the end of one.
const APPEAR: f32 = 0.22;

const DISAPPEAR: f32 = 0.25;

/// The chests and the guide, from their place to the one they have in fights.
pub(super) const CROSS: f32 = 0.45;

/// A character's bar on display, on its way to where it should be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bar {
    pub(super) avatar: u64,
    pub(super) row: f32,
    /// Length, from 0 to 1.
    pub(super) length: f32,
}

#[derive(Default)]
pub(super) struct Bars {
    pub(super) shown: Vec<Bar>,
    /// Last time they moved. `None`: they are in place.
    pub(super) moved: Option<Instant>,
}

impl Bars {
    pub(super) fn update(&mut self, team: &[Member], animated: bool) {
        let step = self
            .moved
            .map_or(1. / 60., |at| at.elapsed().as_secs_f32().min(0.1));
        let share = if animated {
            1. - (-step * 14.).exp()
        } else {
            1.
        };
        self.moved = (!self.approach(team, share)).then(Instant::now);
    }

    /// Goes this share of the way. True once in place.
    pub(super) fn approach(&mut self, team: &[Member], share: f32) -> bool {
        let most = team.first().map_or(1., |m| m.dps.max(1.));
        let mut settled = true;
        let bars = team.iter().enumerate().map(|(i, member)| {
            let target = Bar {
                avatar: member.avatar,
                row: i as f32,
                length: (member.dps / most) as f32,
            };
            let known = self.shown.iter().find(|b| b.avatar == member.avatar);
            let from = known.copied().unwrap_or(Bar {
                length: 0.,
                ..target
            });
            let bar = Bar {
                row: from.row + (target.row - from.row) * share,
                length: from.length + (target.length - from.length) * share,
                ..target
            };
            // Less than half a pixel.
            if (bar.row - target.row).abs() < 0.015 && (bar.length - target.length).abs() < 0.003 {
                target
            } else {
                settled = false;
                bar
            }
        });
        self.shown = bars.collect();
        settled
    }
}

/// When things appeared or left. `None`: long ago.
#[derive(Default)]
pub(super) struct Motion {
    pub(super) damage: Fade<Damage>,
    pub(super) log: Fade<Log>,
    pub(super) buffs: Fade<Buffs>,
    pub(super) pity: Fade<Pity>,
    /// The counts before, while they roll to the new ones.
    pub(super) rolled: Option<(Pity, Instant)>,
    /// A lucky wish, see `Pity::lucky`.
    pub(super) gamba: Option<Instant>,
    /// It leaves when nothing is left to take, or when a fight begins.
    pub(super) nearby: Fade<Nearby>,
    /// These two leave at once.
    pub(super) training: Fade<Training>,
    pub(super) lead: Fade<Lead>,
    pub(super) crossing: Option<Crossing>,
    pub(super) turn: Option<Instant>,
    pub(super) step: Option<Instant>,
    pub(super) bars: Bars,
}

/// The chests and the guide, between their two places.
#[derive(Clone, Copy)]
pub(super) struct Crossing {
    /// Where they were when it began: 0 at their usual place, 1 at the one of fights.
    pub(super) from: f32,
    pub(super) at: Instant,
}

pub(super) struct Fade<T> {
    came: Option<Instant>,
    /// What it showed last, and when it left.
    gone: Option<(T, Instant)>,
}

impl<T> Default for Fade<T> {
    fn default() -> Self {
        Self {
            came: None,
            gone: None,
        }
    }
}

impl<T> Fade<T> {
    /// For something that came this many seconds ago.
    pub(super) fn since(seconds: f32) -> Self {
        let came = Duration::from_secs_f32(seconds.max(0.));
        Self {
            came: Instant::now().checked_sub(came),
            gone: None,
        }
    }
}

impl<T: Clone> Fade<T> {
    pub(super) fn change(&mut self, before: Option<&T>, after: Option<&T>, now: Instant) -> bool {
        match (before, after) {
            (None, Some(_)) => {
                *self = Self {
                    came: Some(now),
                    gone: None,
                };
                true
            }
            (Some(gone), None) => {
                self.gone = Some((gone.clone(), now));
                false
            }
            _ => false,
        }
    }

    /// Forgets what is over. True as long as it moves.
    pub(super) fn settle(&mut self) -> bool {
        let over = |at: Instant, length| at.elapsed().as_secs_f32() >= length;
        self.came.take_if(|at| over(*at, APPEAR));
        self.gone.take_if(|(_, at)| over(*at, DISAPPEAR));
        self.came.is_some() || self.gone.is_some()
    }

    /// How much of it has come into place, from 0 to 1.
    pub(super) fn shown(&self) -> f32 {
        progress(self.came, APPEAR)
    }

    /// What is on display, or was until now.
    pub(super) fn last<'a>(&'a self, item: Option<&'a T>) -> Option<&'a T> {
        item.or(self.gone.as_ref().map(|(gone, _)| gone))
    }

    /// `draw` is given how much of it has come into place. What left fades where it was.
    pub(super) fn draw(&self, item: Option<&T>, draw: impl Fn(&T, f32) -> Node) -> Option<Node> {
        match (item, &self.gone) {
            (Some(item), _) => Some(draw(item, self.shown())),
            (None, Some((gone, at))) => {
                let left = 1. - progress(Some(*at), DISAPPEAR);
                Some(draw(gone, 1.).opacity(left))
            }
            (None, None) => None,
        }
    }
}

impl Motion {
    pub(super) fn change(&mut self, before: &Display, after: &Display) {
        let now = Instant::now();
        let (b, a) = (before, after);
        if self
            .damage
            .change(b.damage.as_ref(), a.damage.as_ref(), now)
        {
            self.bars = Bars::default();
        }
        self.log.change(b.log.as_ref(), a.log.as_ref(), now);
        self.buffs.change(b.buffs.as_ref(), a.buffs.as_ref(), now);
        self.pity.change(b.pity.as_ref(), a.pity.as_ref(), now);
        if let (Some(a), Some(b)) = (&before.pity, &after.pity)
            && a != b
        {
            let lucky = b.lucky.is_some() && a.lucky != b.lucky;
            if lucky {
                self.gamba = Some(now);
            }
            // Out of sight under the emote, the counts wait until it goes.
            let wait = if lucky { pity::GAMBA_HIDES } else { 0. };
            self.rolled = Some((a.clone(), now + Duration::from_secs_f32(wait)));
        }
        self.nearby
            .change(b.nearby.as_ref(), a.nearby.as_ref(), now);
        self.training
            .change(b.training.as_ref(), a.training.as_ref(), now);
        self.lead.change(b.lead.as_ref(), a.lead.as_ref(), now);
        self.training.gone = None;
        self.lead.gone = None;
        if let (Some(a), Some(b)) = (&before.log, &after.log)
            && a.newest() < b.newest()
        {
            self.turn = Some(now);
        }
        if let (Some(a), Some(b)) = (&before.training, &after.training)
            && (&a.now, &a.next) != (&b.now, &b.next)
        {
            self.step = Some(now);
        }
    }

    /// Where the chests and the guide are between their two places, as in `Crossing`.
    pub(super) fn crossed(&self, in_fight: bool) -> f32 {
        let to = f32::from(u8::from(in_fight));
        self.crossing.map_or(to, |Crossing { from, at }| {
            from + (to - from) * glide(at.elapsed().as_secs_f32() / CROSS)
        })
    }

    /// Forgets what is over. True as long as something moves.
    pub(super) fn settle(&mut self) -> bool {
        self.crossing
            .take_if(|crossing| crossing.at.elapsed().as_secs_f32() >= CROSS);
        for step in [&mut self.turn, &mut self.step] {
            step.take_if(|at| at.elapsed().as_secs_f32() >= NEW_STEP);
        }
        self.rolled
            .take_if(|(_, at)| at.elapsed().as_secs_f32() >= pity::CHANGE);
        self.gamba
            .take_if(|at| at.elapsed().as_secs_f32() >= pity::GAMBA);
        // All of them, even once one is found to move.
        let elements = [
            self.damage.settle(),
            self.log.settle(),
            self.buffs.settle(),
            self.pity.settle(),
            self.rolled.is_some(),
            self.gamba.is_some(),
            self.nearby.settle(),
            self.training.settle(),
            self.lead.settle(),
        ];
        elements.contains(&true)
            || self.crossing.is_some()
            || self.turn.is_some()
            || self.step.is_some()
            || self.bars.moved.is_some()
    }
}

/// Progress from 0 to 1.
pub(super) fn progress(since: Option<Instant>, length: f32) -> f32 {
    since.map_or(1., |at| smooth(at.elapsed().as_secs_f32(), (0., length)))
}
