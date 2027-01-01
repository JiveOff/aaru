//! Reads the points marked on Teyvat.me's map again and again, if the player chose it. Their
//! token is kept for that long only: turning this off forgets it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use aaru_core::map::ticks::Pasted;
use aaru_core::map::{Labels, Map};
use anyhow::Context as _;

use super::*;

/// How the system calls the token, see `secret`.
const TOKEN: &str = "teyvat.me-token";

/// The site asks for 5 minutes between two readings. In milliseconds.
const EVERY: i64 = 5 * 60_000;

/// Without the game, the player is probably away.
const EVERY_IDLE: i64 = 30 * 60_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PointsState {
    #[default]
    Nothing,
    Read(DateTime<Local>),
    Failed(Failure),
}

#[derive(Default)]
pub struct Points {
    pub(super) follow: bool,
    pub(super) token: Option<Token>,
    /// Also asks the official map which ones are chests and oculi.
    pub named: bool,
    /// Changes with the token.
    generation: u64,
    pub state: PointsState,
}

impl Points {
    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    pub(super) fn follow(&mut self, on: bool) {
        if std::mem::replace(&mut self.follow, on) == on {
            return;
        }
        if on {
            let kept = settings::file("").and_then(|folder| secret::read(TOKEN, &folder));
            let kept = kept.as_deref().and_then(Token::new);
            let token = self.token.take().or(kept);
            self.set(token, PointsState::Nothing);
        } else {
            self.set(None, PointsState::Nothing);
            if let Some(folder) = settings::file("") {
                let _ = forget_token(&folder);
            }
        }
    }

    pub(super) fn set(&mut self, token: Option<Token>, state: PointsState) {
        self.token = token;
        self.state = state;
        self.generation += 1;
    }
}

/// Keeps the token, or forgets it. `read`: the points have just been read with it.
pub fn set_token(model: &Mutex<Model>, token: Option<Token>, read: bool) -> Result<()> {
    let folder = settings::file("").context("user folder not found")?;
    match &token {
        Some(token) => secret::write(TOKEN, &folder, token.reveal())?,
        None => forget_token(&folder)?,
    }
    let state = if read {
        PointsState::Read(Local::now())
    } else {
        PointsState::Nothing
    };
    let mut model = lock(model);
    model.teyvat.points.set(token, state);
    model.touch();
    Ok(())
}

pub(super) fn forget_token(folder: &Path) -> Result<()> {
    secret::delete(TOKEN, folder)
}

pub(super) fn spawn(model: Arc<Mutex<Model>>, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut follower = Follower::default();
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(LOOK_EVERY);
            follower.look(&model, Local::now().timestamp_millis());
        }
    });
}

#[derive(Default)]
pub(super) struct Follower {
    /// For which token and which account.
    reader: Option<((u64, u64), Reader)>,
    not_before: i64,
    /// The kinds of the points of the official map, asked once: the list is heavy.
    labels: HashMap<u64, Labels>,
}

impl Follower {
    pub(super) fn look(&mut self, shared: &Mutex<Model>, now: i64) {
        let mut model = lock(shared);
        let local = model.teyvat.local;
        let points = &model.teyvat.points;
        let real = model.persistent && model.status != Status::Replay;
        let (true, Some(token), Some(uid)) = (
            points.follow && (real || local.is_some()),
            &points.token,
            model.uid,
        ) else {
            self.reader = None;
            return;
        };
        let wanted = (points.generation, uid);
        if self
            .reader
            .as_ref()
            .is_none_or(|(known, _)| *known != wanted)
        {
            let same_token = self
                .reader
                .as_ref()
                .is_some_and(|(known, _)| known.0 == wanted.0);
            self.not_before = match points.state {
                PointsState::Read(at) if !same_token => at.timestamp_millis() + EVERY,
                _ => now,
            };
            self.reader = Some((wanted, reader(token.clone(), uid, local)));
        }
        let Some((_, reader)) = self.reader.as_mut().filter(|_| now >= self.not_before) else {
            return;
        };
        let named = model.teyvat.points.named;
        self.not_before = now + if model.linked() { EVERY } else { EVERY_IDLE };
        drop(model);

        let answer = reader.read();
        if answer == Err(Failure::Token) {
            // The site asks not to insist: until another token.
            self.not_before = i64::MAX;
        }
        model = lock(shared);
        let current =
            |model: &Model| (model.teyvat.points.generation, model.uid) == (wanted.0, Some(uid));
        if !current(&model) {
            return;
        }
        if let Ok(Some(points)) = answer.as_ref().map(Option::as_ref) {
            let mut new = points.clone().without(&model.ticks);
            if !new.is_empty() {
                drop(model);
                if named {
                    self.name(&mut new);
                }
                model = lock(shared);
                if !current(&model) {
                    return;
                }
                model.tick(|ticks| ticks.join(new, now));
            }
        }
        model.teyvat.points.state = match answer {
            Ok(_) | Err(Failure::Nothing) => PointsState::Read(Local::now()),
            Err(failure) => PointsState::Failed(failure),
        };
        model.touch();
    }

    fn name(&mut self, points: &mut Pasted) {
        let maps: Vec<&Map> = points.maps().collect();
        for map in maps {
            if !self.labels.contains_key(&map.scene)
                && let Ok(labels) = map.ask_labels()
            {
                self.labels.insert(map.scene, labels);
            }
            if let Some(labels) = self.labels.get(&map.scene) {
                points.name(map, labels);
            }
        }
    }
}

/// `local`: see `Sender::local`.
pub(super) fn reader(token: Token, uid: u64, local: Option<u16>) -> Reader {
    match local {
        Some(port) => Reader::local(token, uid, port),
        None => Reader::new(token, uid),
    }
}
