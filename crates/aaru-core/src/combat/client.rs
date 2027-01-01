//! The frame rate and the ping of the player's game during a fight.

use super::{Combat, Fight, running};
use crate::protocol;
use crate::protocol::tree::Message;

/// A value this old says nothing of the first hit: both come at least every 5 s.
const STALE_MS: i64 = 10_000;

/// Frames per second, or milliseconds, and when the game told them.
type Told = Option<(i64, u32)>;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Client {
    fps: Told,
    ping: Told,
}

impl Combat {
    pub(super) fn heartbeat(&mut self, at: i64, message: Message) {
        let Some(fps) = small(message.int(protocol::current().heartbeat.fps)) else {
            return;
        };
        self.client.fps = Some((at, fps));
        if let Some(fight) = running(&mut self.fights, self.end) {
            note(&mut fight.fps, at, fps);
        }
    }

    pub(super) fn pings(&mut self, at: i64, message: Message) {
        let p = &protocol::current().pings;
        // With other players around, nothing here tells which one is the player.
        let mut players = message.messages(p.player);
        let (Some(player), None) = (players.next(), players.next()) else {
            self.client.ping = None;
            return;
        };
        let Some(ping) = small(player.int(p.ping)) else {
            return;
        };
        self.client.ping = Some((at, ping));
        if let Some(fight) = running(&mut self.fights, self.end) {
            note(&mut fight.pings, at, ping);
        }
    }
}

impl Client {
    pub(super) fn open(self, fight: &mut Fight, at: i64) {
        let fresh = |told: Told| told.filter(|(since, _)| at - since <= STALE_MS);
        fight.fps.extend(fresh(self.fps).map(|(_, fps)| (at, fps)));
        let ping = fresh(self.ping).map(|(_, ping)| (at, ping));
        fight.pings.extend(ping);
    }
}

fn small(value: Option<u64>) -> Option<u32> {
    value?.try_into().ok()
}

fn note(values: &mut Vec<(i64, u32)>, at: i64, value: u32) {
    if values.last().is_none_or(|(_, last)| *last != value) {
        values.push((at, value));
    }
}

/// Takes out what came from this moment on. The last value before still holds then.
pub(super) fn split(values: &mut Vec<(i64, u32)>, at: i64) -> Vec<(i64, u32)> {
    let mut next = values.split_off(values.partition_point(|(since, _)| *since < at));
    if next.first().is_none_or(|(since, _)| *since > at)
        && let Some((_, last)) = values.last()
    {
        next.insert(0, (at, *last));
    }
    next
}

impl Fight {
    /// Average frames per second between the first and last hit. `None` if not recorded.
    pub fn mean_fps(&self) -> Option<u32> {
        self.mean(&self.fps)
    }

    /// Average ping in milliseconds, likewise.
    pub fn mean_ping(&self) -> Option<u32> {
        self.mean(&self.pings)
    }

    fn mean(&self, values: &[(i64, u32)]) -> Option<u32> {
        let (start, end) = self.dealt()?;
        let first = values.first()?.1;
        let next = values.iter().skip(1).map(|(at, _)| *at).chain([end]);
        let (mut sum, mut time) = (0.0, 0.0);
        for ((from, value), to) in values.iter().zip(next) {
            let held = (to.min(end) - from.max(&start)).max(0) as f64;
            sum += held * f64::from(*value);
            time += held;
        }
        // A single hit lasts no time.
        Some(if time > 0.0 {
            (sum / time).round() as u32
        } else {
            first
        })
    }
}
