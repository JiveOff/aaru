//! The chests that the game showed since the login, sent as they are opened (`LeylineChests` in
//! https://teyvat.me/developers). Only what was seen in the player's own world: what they ticked
//! by hand, or what is only thought to be opened, never goes.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use serde_json::{Value, json};

use super::{FIRST_WAIT, LONGEST_WAIT, Refusal};
use crate::map::world::{Chest, State, World};

/// Between two messages, in milliseconds. The site takes 20 a minute.
const CHESTS_SPACING: i64 = 5_000;

/// The most of each list that the site takes.
const MOST_SEEN: usize = 5_000;
const MOST_OPENED: usize = 2_000;

/// The chests that the format is about, with their level.
static TIERS: LazyLock<HashMap<u64, u64>> = LazyLock::new(|| {
    let tiers = include_str!("../../../../../data/chest_tiers.json");
    serde_json::from_str(tiers).expect("data/chest_tiers.json")
});

/// By group and number in the group.
type Entries = BTreeMap<(u64, u64), Value>;

/// The chests of one login: what the site has, and what to send it next.
#[derive(Default)]
pub struct ChestLog {
    seen: Entries,
    opened: Entries,
    waiting: Option<(Entries, Entries)>,
    not_before: i64,
    wait: i64,
    stopped: bool,
}

/// `since`: the login, in milliseconds. The closed ones, then the opened ones.
fn shown(world: &World, uid: u64, since: i64, now: i64) -> (Entries, Entries) {
    let mut lists = (Entries::new(), Entries::new());
    let ours = |chest: &&Chest| {
        chest.seen >= since
            && chest.marked.is_none()
            && !chest.missing
            && world.at_home(uid, chest, now)
    };
    for chest in world.chests.iter().filter(ours) {
        let Some(tier) = TIERS.get(&chest.gadget) else {
            continue;
        };
        let [x, y, z] = chest.at.map(|v| (f64::from(v) * 100.).round() / 100.);
        let entry = |last: u64| {
            let (group, config) = (chest.group, chest.config);
            json!([
                chest.scene,
                group,
                config,
                tier,
                x,
                y,
                z,
                last,
                chest.gadget
            ])
        };
        let key = (chest.group, chest.config);
        match (chest.state, chest.opened) {
            (State::Opened, Some(at)) if at >= since => {
                lists.1.insert(key, entry(at.unsigned_abs() / 1000));
            }
            (State::Ready | State::Locked, _) => {
                lists.0.insert(key, entry(chest.raw_state));
            }
            _ => {}
        }
    }
    lists
}

fn news(now: Entries, known: &Entries, most: usize) -> Entries {
    let new = now.into_iter().filter(|(k, v)| known.get(k) != Some(v));
    new.take(most).collect()
}

impl ChestLog {
    /// The next message, to be followed by `answered`. The closed ones wait for an opening: the
    /// site asks not to be told of them alone.
    pub fn next(
        &mut self,
        now: i64,
        world: &World,
        uid: u64,
        since: i64,
        session: &str,
    ) -> Option<Value> {
        if self.stopped || now < self.not_before || world.shared() {
            return None;
        }
        let (seen, opened) = shown(world, uid, since, now);
        let opened = news(opened, &self.opened, MOST_OPENED);
        if opened.is_empty() {
            return None;
        }
        let seen = news(seen, &self.seen, MOST_SEEN);
        let mut chests = json!({ "opened": opened.values().collect::<Vec<_>>() });
        if !seen.is_empty() {
            chests["seen"] = seen.values().cloned().collect();
        }
        self.waiting = Some((seen, opened));
        Some(json!({ "v": 1, "uid": uid, "session": session, "gi_chests": chests }))
    }

    /// How many openings the site has.
    pub fn count(&self) -> usize {
        self.opened.len()
    }

    pub fn answered(&mut self, now: i64, answer: &Result<(), Refusal>) {
        let Some((seen, opened)) = self.waiting.take() else {
            return;
        };
        match answer {
            Ok(()) => {
                self.seen.extend(seen);
                self.opened.extend(opened);
                self.wait = 0;
                self.not_before = now + CHESTS_SPACING;
            }
            Err(Refusal::Later(_)) => {
                self.wait = (self.wait * 2).clamp(FIRST_WAIT, LONGEST_WAIT);
                self.not_before = now + self.wait;
            }
            Err(_) => self.stopped = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Kind;

    const UID: u64 = 700_000_001;
    const LOGIN: i64 = 1_000_000;

    fn chest(config: u64, state: State) -> Chest {
        serde_json::from_value(json!({
            "group": 133_319_035, "config": config, "scene": 3, "kind": Kind::Exquisite,
            "gadget": 70_211_012, "raw_state": 101, "at": [1324.123, 200., -5888.5],
            "state": state, "seen": LOGIN + 5_000,
            "opened": (state == State::Opened).then_some(LOGIN + 5_000),
        }))
        .unwrap()
    }

    fn next(log: &mut ChestLog, now: i64, chests: &[Chest]) -> Option<Value> {
        let mut world = World::default();
        world.complete(chests.to_vec(), Vec::new());
        log.next(now, &world, UID, LOGIN, "s")
    }

    #[test]
    fn an_opening_takes_the_closed_ones_along() {
        let mut log = ChestLog::default();
        let closed = chest(1, State::Locked);
        assert_eq!(next(&mut log, LOGIN, std::slice::from_ref(&closed)), None);
        let both = [closed, chest(2, State::Opened)];
        let sent = next(&mut log, LOGIN, &both).unwrap();
        let entry = |config, last| {
            json!([
                3,
                133_319_035,
                config,
                2,
                1324.12,
                200.0,
                -5888.5,
                last,
                70_211_012
            ])
        };
        assert_eq!(sent["gi_chests"]["seen"], json!([entry(1, 101)]));
        assert_eq!(sent["gi_chests"]["opened"], json!([entry(2, 1005)]));
        assert_eq!((&sent["uid"], &sent["session"]), (&json!(UID), &json!("s")));

        // Lost on the way: the same goes again, later.
        log.answered(LOGIN, &Err(Refusal::Later(String::new())));
        assert_eq!(next(&mut log, LOGIN + FIRST_WAIT - 1, &both), None);
        assert_eq!(next(&mut log, LOGIN + FIRST_WAIT, &both), Some(sent));
        log.answered(LOGIN + FIRST_WAIT, &Ok(()));
        assert_eq!(log.count(), 1);
        let later = LOGIN + LONGEST_WAIT;
        assert_eq!(next(&mut log, later, &both), None);

        let more = [both.to_vec(), vec![chest(3, State::Opened)]].concat();
        let sent = next(&mut log, later, &more).unwrap();
        assert_eq!(sent["gi_chests"], json!({ "opened": [entry(3, 1005)] }));
        log.answered(later, &Err(Refusal::Never(String::new())));
        assert_eq!(next(&mut log, later * 2, &more), None);
    }

    #[test]
    fn only_what_the_game_showed_goes() {
        let opened = chest(1, State::Opened);
        let by_hand = Chest {
            marked: Some(State::Ready),
            opened: None,
            ..opened.clone()
        };
        let unnoticed = Chest {
            opened: None,
            ..opened.clone()
        };
        let probably = Chest {
            missing: true,
            ..chest(1, State::Ready)
        };
        let before = Chest {
            seen: LOGIN - 1,
            opened: Some(LOGIN - 1),
            ..opened.clone()
        };
        let mora = Chest {
            gadget: 70_217_027,
            ..opened.clone()
        };
        let saved_by_an_older_version = Chest {
            gadget: 0,
            ..opened
        };
        for chest in [
            by_hand,
            unnoticed,
            probably,
            before,
            mora,
            saved_by_an_older_version,
        ] {
            assert_eq!(next(&mut ChestLog::default(), LOGIN, &[chest]), None);
        }
    }
}
