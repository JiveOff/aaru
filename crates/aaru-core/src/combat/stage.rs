//! The timer of the DPS tests in the Miliastra Wonderland.

use super::{Combat, Fight, KEPT_FIGHTS, Stop, Timer};
use crate::protocol;
use crate::protocol::tree::Message;

/// The hit that starts a DPS test's timer comes at most this long before it.
const TRIGGER_MS: i64 = 1_000;

impl Combat {
    /// The timer of the DPS test going on.
    pub(super) fn running_timer(&mut self) -> Option<&mut Timer> {
        if !self.timing() {
            return None;
        }
        self.fights.back_mut()?.timer.as_mut()
    }

    /// A DPS test is on: its duration changes without any hit.
    pub fn timing(&self) -> bool {
        let timer = self.fights.back().and_then(|f| f.timer);
        // A test left before its end never gets its stop: the next one is not its sequel.
        self.dps_test.is_some() && !self.over() && timer.is_some_and(|t| t.stop.is_none())
    }

    /// The fight of the last DPS test, while the player stays in its stage.
    pub fn last_test(&self) -> Option<&Fight> {
        let test = self.dps_test?;
        let last = self.fights.back()?;
        (last.stage == Some(test.id) && last.last_at().is_some()).then_some(last)
    }

    pub(super) fn enter_stage(&mut self, id: Option<u64>) {
        let mut tests = protocol::current().stage.dps_tests.iter();
        let test = tests.find(|test| Some(test.id) == id);
        // Announced several times.
        if test.map(|t| t.id) != self.dps_test.map(|t| t.id) {
            self.leave_stage();
            self.dps_test = test;
        }
    }

    pub(super) fn leave_stage(&mut self) {
        // Its stop will never come: back to the last hit.
        if let Some(timer) = self.running_timer() {
            timer.now = None;
        }
        self.dps_test = None;
        self.timer = None;
        self.timer_key = None;
    }

    /// Each start of a DPS test's timer opens a new fight, with the hit that started
    /// it if there is one.
    pub(super) fn stage_timer(&mut self, at: i64, message: Message) {
        let p = &protocol::current().stage_timer;
        let (Some(test), Some(timer)) = (self.dps_test, message.message(p.timer)) else {
            return;
        };
        let key = timer.message(p.key).and_then(|key| key.int(p.key_id));
        if key.is_none() || message.int(p.owner) != Some(p.stage) {
            return;
        }
        let state = timer.int(p.state);
        if state == Some(p.started) {
            // Otherwise it may only be the end of a pause, which was never seen.
            if !self.timing() {
                self.timer_key = key;
                let hit = self.last_confirmed().filter(|_| test.on_hit);
                let trigger = hit.filter(|hit| at - hit <= TRIGGER_MS);
                let timer = Timer::new(at);
                if !trigger.is_some_and(|hit| self.split_from(hit, timer)) {
                    self.split();
                    self.timer = Some(at);
                }
            }
        } else if state == Some(p.stopped) && key == self.timer_key {
            self.timer = None;
            // The game only counts what the server confirmed before the stop.
            let last_hit = self.last_confirmed().unwrap_or(at);
            if let Some(running) = self.running_timer() {
                let elapsed = timer.int(p.elapsed).map(u64::cast_signed);
                running.stop = Some(Stop {
                    elapsed: elapsed.unwrap_or(at - running.start),
                    last_hit,
                });
            }
        }
    }

    /// When the last hit confirmed by the server was dealt.
    fn last_confirmed(&self) -> Option<i64> {
        let seen = self.seen.iter().rev().find(|seen| seen.confirmed);
        seen.map(|seen| seen.at)
    }

    /// Times the hits dealt since then, in a fight of their own. False if there are
    /// none.
    fn split_from(&mut self, at: i64, timer: Timer) -> bool {
        let Some(fight) = self.fights.back_mut() else {
            return false;
        };
        if fight.last_at().is_none_or(|last| last < at) {
            return false;
        }
        if fight.first_at().is_some_and(|first| first >= at) {
            fight.timer = Some(timer);
            return true;
        }
        let mut next = fight.split_off(at);
        next.timer = Some(timer);
        self.fights.push_back(next);
        if self.fights.len() > KEPT_FIGHTS {
            self.fights.pop_front();
        }
        true
    }
}
