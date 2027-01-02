//! The Unusual Hilichurl: one at a time in the world, at one of 14 places of Teyvat. Another
//! place about every 12 hours, or once beaten.

use serde::{Deserialize, Serialize};

use crate::map::passed::{Cell, cell, near};
use crate::map::world::{Enemy, Player};
use crate::map::{Map, Place, harvest};

/// On the official map.
pub const LABEL: u64 = 87;

const MONSTER: u64 = 210_115;
const TEYVAT: u64 = 3;

/// The longest that it stays. When that starts is not known: after this, nothing is sure.
const STAY: i64 = 12 * 3_600_000;

/// Not to save at each step of the player.
const AGAIN: i64 = 5 * 60_000;

/// The achievements for beating it 1, 20 and 50 times.
pub const ACHIEVEMENTS: [u64; 3] = [82_055, 82_056, 82_057];

pub fn is_it(monster: u64) -> bool {
    monster / 100 == MONSTER
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Met {
    place: [f32; 3],
    at: i64,
}

/// What is known of one of its places, and since when, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Here(i64),
    /// It was seen at another one.
    Elsewhere(i64),
    Beaten(i64),
    /// The player went by, and the game did not send it.
    Empty(i64),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wanderer {
    seen: Option<Met>,
    beaten: Option<Met>,
    /// Where the player was without it in sight, and when last.
    #[serde(default)]
    passed: Vec<(Cell, i64)>,
}

impl Wanderer {
    /// What was saved, unless the game already said more.
    pub fn complete(&mut self, saved: Self, now: i64) {
        if *self == Self::default() {
            *self = saved;
        }
        self.forget_old(now);
    }

    fn forget_old(&mut self, now: i64) {
        let recent = |at: i64| now - at < STAY;
        self.seen = self.seen.filter(|met| recent(met.at));
        self.beaten = self.beaten.filter(|met| recent(met.at));
        self.passed.retain(|(_, at)| recent(*at));
    }

    /// It came into sight. True if that changed anything.
    pub fn appeared(&mut self, now: i64, scene: u64, enemy: &Enemy) -> bool {
        let is_there = scene == TEYVAT && is_it(enemy.monster);
        if is_there {
            let place = enemy.at;
            self.seen = Some(Met { place, at: now });
        }
        is_there
    }

    pub fn beat(&mut self, now: i64, scene: u64, enemy: &Enemy) -> bool {
        let is_dead = scene == TEYVAT && is_it(enemy.monster);
        if is_dead {
            // Where it came into sight, if it ran since.
            let place = self.seen.map_or(enemy.at, |met| met.place);
            self.beaten = Some(Met { place, at: now });
            self.seen = None;
            // The next one may be where there was none.
            self.passed.clear();
        }
        is_dead
    }

    /// The player is there, and the game has sent everything around.
    pub fn pass<'a>(
        &mut self,
        now: i64,
        player: Player,
        mut around: impl Iterator<Item = &'a Enemy>,
    ) -> bool {
        if player.scene != TEYVAT {
            return false;
        }
        let here = cell(player.at);
        if around.any(|enemy| is_it(enemy.monster)) {
            let seen = self.seen.as_mut().filter(|met| now - met.at >= AGAIN);
            return seen.map(|met| met.at = now).is_some();
        }
        let gone = self.seen.take_if(|met| near(here, cell(met.place)));
        let known = self.passed.iter_mut().find(|(cell, _)| *cell == here);
        match known {
            Some((_, at)) if now - *at < AGAIN => return gone.is_some(),
            Some((_, at)) => *at = now,
            None => self.passed.push((here, now)),
        }
        self.forget_old(now);
        true
    }

    /// Where the player went is not kept any more.
    pub fn forget_passed(&mut self) {
        self.passed.clear();
    }

    /// Of these places of the official map, those that something is known about.
    pub fn spots(&self, map: &Map, places: &[Place], now: i64) -> Vec<(u64, Spot)> {
        if map.scene != TEYVAT {
            return Vec::new();
        }
        let mut known = self.clone();
        known.forget_old(now);
        let place_of = |met: Option<Met>| {
            let met = met?;
            let found = harvest::pair(map, &[map.place(met.place)], places);
            Some((found.into_iter().next()?, met.at))
        };
        let (seen, beaten) = (place_of(known.seen), place_of(known.beaten));
        let spot = |place: &Place| match (seen, beaten) {
            (Some((id, at)), _) if id == place.id => Some(Spot::Here(at)),
            (Some((_, at)), _) => Some(Spot::Elsewhere(at)),
            (None, Some((id, at))) if id == place.id => Some(Spot::Beaten(at)),
            _ => {
                let here = cell(map.ground(place.at));
                let passed = known.passed.iter().filter(|(cell, _)| near(*cell, here));
                passed.map(|(_, at)| *at).max().map(Spot::Empty)
            }
        };
        let spots = places.iter().map(|place| (place.id, spot(place)));
        spots.filter_map(|(id, spot)| Some((id, spot?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MAPS;

    const NOW: i64 = 1_798_909_200_000;

    fn it(x: f32) -> Enemy {
        Enemy {
            monster: 21_011_501,
            at: [x, 200., 1000.],
            group: 133_002_406,
            config: 1,
        }
    }

    fn player(x: f32) -> Player {
        Player {
            scene: TEYVAT,
            at: [x, 200., 1000.],
            facing: 0.,
        }
    }

    fn spots(known: &Wanderer, now: i64) -> Vec<(u64, Spot)> {
        let place = |(id, x)| Place {
            id,
            at: MAPS[0].place([x, 0., 1000.]),
            floor: 0,
        };
        let places = [(1, 1010.), (2, 2000.), (3, 3000.)].map(place);
        known.spots(&MAPS[0], &places, now)
    }

    #[test]
    fn seen_somewhere_it_is_nowhere_else() {
        let mut known = Wanderer::default();
        assert!(known.appeared(NOW, TEYVAT, &it(1000.)));
        let all = [
            (1, Spot::Here(NOW)),
            (2, Spot::Elsewhere(NOW)),
            (3, Spot::Elsewhere(NOW)),
        ];
        assert_eq!(spots(&known, NOW + STAY - 1), all);
        assert!(spots(&known, NOW + STAY).is_empty());
    }

    #[test]
    fn another_enemy_or_another_world_says_nothing() {
        let mut known = Wanderer::default();
        let other = Enemy {
            monster: 21_010_101,
            ..it(1000.)
        };
        assert!(!known.appeared(NOW, TEYVAT, &other) && !known.beat(NOW, TEYVAT, &other));
        assert!(!known.appeared(NOW, 5, &it(1000.)) && !known.beat(NOW, 5, &it(1000.)));
        assert_eq!(known, Wanderer::default());
    }

    #[test]
    fn a_place_without_it_is_empty_for_a_while() {
        let mut known = Wanderer::default();
        assert!(known.pass(NOW, player(2030.), [].iter()));
        assert!(!known.pass(NOW + 1000, player(2030.), [].iter()));
        assert_eq!(spots(&known, NOW), [(2, Spot::Empty(NOW))]);
        assert!(spots(&known, NOW + STAY).is_empty());
    }

    #[test]
    fn beaten_it_may_be_anywhere_else() {
        let mut known = Wanderer::default();
        known.pass(NOW, player(2000.), [].iter());
        known.appeared(NOW, TEYVAT, &it(1000.));
        assert!(!known.pass(NOW, player(1000.), [it(1000.)].iter()));
        assert!(known.beat(NOW + 1000, TEYVAT, &it(1000.)));
        known.pass(NOW + 2000, player(1000.), [].iter());
        assert_eq!(spots(&known, NOW + 2000), [(1, Spot::Beaten(NOW + 1000))]);
    }

    #[test]
    fn it_left_when_the_player_comes_back() {
        let mut known = Wanderer::default();
        known.appeared(NOW, TEYVAT, &it(1000.));
        known.pass(NOW + 1000, player(1500.), [].iter());
        assert_eq!(spots(&known, NOW + 1000).len(), 3);
        assert!(known.pass(NOW + 2000, player(1000.), [].iter()));
        assert_eq!(spots(&known, NOW + 2000), [(1, Spot::Empty(NOW + 2000))]);
    }

    #[test]
    fn what_was_saved_comes_back() {
        let mut known = Wanderer::default();
        known.appeared(NOW, TEYVAT, &it(1000.));
        known.pass(NOW, player(2000.), [].iter());
        let saved = serde_json::to_vec(&known).unwrap();
        let mut again = Wanderer::default();
        again.complete(serde_json::from_slice(&saved).unwrap(), NOW);
        assert_eq!(again, known);
        again.complete(Wanderer::default(), NOW + STAY);
        assert_eq!(again, Wanderer::default());
    }
}
