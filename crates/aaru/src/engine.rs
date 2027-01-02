//! Capture, fights and Discord presence, off the UI thread.

mod model;
mod run;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::thread::JoinHandle;

use aaru_core::account::rarities::HiddenRarities;
use aaru_core::capture::decoder::Direction;
use aaru_core::capture::follow::Follower;
use aaru_core::capture::replay;
use aaru_core::capture::replay::Entry;
use aaru_core::export::teyvat::Key;
use aaru_core::map::teyvat_map::Token;
use anyhow::Result;

pub use self::model::{Model, Status};
use self::run::{Source, catch_up, load_protocol, run, serve};
use crate::settings::Settings;
use crate::teyvat::Sending;
use crate::tools::Tools;
use crate::{accounts, assets, teyvat, tools};

pub const KEPT_HISTORY: usize = 10_000;

pub struct Engine {
    model: Arc<Mutex<Model>>,
    stop: Arc<AtomicBool>,
    stop_images: Mutex<Arc<AtomicBool>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    pub fn live(settings: &Settings) -> Result<Self> {
        let mut model = Model::new(settings)?;
        model.persistent = true;
        model.reads_saved = true;
        model.stages.load();
        accounts::finish_deleting();
        accounts::delete_old_fights(settings.keep_fights);
        model.start();
        Ok(Self::listen(model, settings, |model, stop| {
            load_protocol().and_then(|()| run(model, stop, Source::Game))
        }))
    }

    /// Shows a capture that `record` is still writing, from its start, then as it goes on.
    /// Nothing is saved: the same part is read again each time.
    pub fn follow(path: &str, settings: &Settings) -> Result<Self> {
        load_protocol()?;
        let mut follower = Follower::open(path)?;
        let mut model = Model::new(settings)?;
        model.status = Status::Waiting;
        model.reads_saved = true;
        model.stages.load();
        catch_up(&mut model, &mut follower)?;
        Ok(Self::listen(model, settings, |model, stop| {
            run(model, stop, Source::Recording(follower))
        }))
    }

    fn listen(
        model: Model,
        settings: &Settings,
        run: impl FnOnce(&Arc<Mutex<Model>>, &AtomicBool) -> Result<()> + Send + 'static,
    ) -> Self {
        let model = Arc::new(Mutex::new(model));
        let stop = Arc::new(AtomicBool::new(false));
        serve(&model, &stop, settings);
        let thread = {
            let (model, stop) = (model.clone(), stop.clone());
            thread::spawn(move || {
                if let Err(e) = run(&model, &stop) {
                    eprintln!("{e:#}");
                    lock(&model).set_status(Status::Failed(format!("{e:#}")));
                }
            })
        };
        Self {
            model,
            stop,
            stop_images: Mutex::default(),
            thread: Mutex::new(Some(thread)),
        }
        .with_images(settings)
    }

    /// Shows a recorded capture, without Discord.
    pub fn replay(path: &str, settings: &Settings) -> Result<Self> {
        load_protocol()?;
        let mut model = Model::new(settings)?;
        model.discord = false;
        model.status = Status::Replay;
        replay::read(path, |entry| {
            if let Entry::Command {
                time,
                dir,
                command_id,
                data,
                ..
            } = entry
            {
                if dir == Direction::Sent {
                    model.read_version(&data);
                }
                model.tracker.command(dir, command_id, &data);
                model.combat.endgame = model.tracker.endgame();
                model.combat.stage = model.tracker.stage();
                model.command(time.timestamp_millis(), dir, command_id, &data);
            }
        })?;
        model.archive(i64::MAX, true);
        model.locate();
        let model = Arc::new(Mutex::new(model));
        let stop = Arc::default();
        serve(&model, &stop, settings);
        Ok(Self {
            model,
            stop,
            stop_images: Mutex::default(),
            thread: Mutex::new(None),
        }
        .with_images(settings))
    }

    pub fn shared(&self) -> &Arc<Mutex<Model>> {
        &self.model
    }

    pub fn model(&self) -> MutexGuard<'_, Model> {
        lock(&self.model)
    }

    fn with_images(self, settings: &Settings) -> Self {
        self.set_images(settings.images);
        self
    }

    pub fn set_images(&self, on: bool) {
        self.model().teyvat.points.named = on;
        let mut stop = self
            .stop_images
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        stop.store(true, Ordering::Relaxed);
        if on {
            *stop = Arc::default();
            assets::download(&self.model, &stop);
        }
    }

    pub fn set_tools(&self, tools: &Tools) {
        tools::apply(&self.model, tools);
    }

    pub fn set_teyvat(&self, sending: &Sending) {
        teyvat::apply(&self.model, sending);
    }

    pub fn hide_rarities(&self, hidden: &HiddenRarities) {
        teyvat::hide(&self.model, hidden);
    }

    pub fn set_teyvat_key(&self, key: Option<Key>) -> Result<()> {
        teyvat::set_key(&self.model, key)
    }

    pub fn set_teyvat_token(&self, token: Option<Token>, read: bool) -> Result<()> {
        teyvat::points::set_token(&self.model, token, read)
    }

    pub fn send_to_teyvat(&self) {
        teyvat::send_now(&self.model);
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.set_images(false);
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

pub fn lock(model: &Mutex<Model>) -> MutexGuard<'_, Model> {
    model.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use aaru_core::combat::history::Summary;

    use super::*;
    use crate::listing::Lengths;

    fn fight(at: i64, seconds: f64, enemies: &[u64]) -> Summary {
        Summary {
            at,
            seconds,
            total: 368.0,
            enemies: enemies.iter().map(|id| (*id, 1)).collect(),
            characters: Vec::new(),
            lent: Vec::new(),
            endgame: None,
            shields: None,
            timed: None,
            timed_shields: None,
            stage: None,
        }
    }

    #[test]
    fn old_fights_against_birds_are_hidden() {
        const FINCH: u64 = 28030401;
        const SLIME: u64 = 20011001;
        let mut model = Model::new(&Settings::default()).unwrap();
        model.history = vec![
            fight(1, 1.0, &[FINCH]),
            fight(2, 1.0, &[FINCH, SLIME]),
            fight(3, 1.0, &[FINCH]),
            // Enemies that appeared before Aaru started are unknown.
            fight(4, 1.0, &[]),
        ];
        model.marks.pinned.insert(3);
        let kept: Vec<i64> = model.kept().map(|f| f.at).collect();
        assert_eq!(kept, [2, 3, 4]);
        assert_eq!(model.history.len(), 4);
    }

    #[test]
    fn hidden_fights_are_kept_and_pinned_ones_still_listed() {
        let mut model = Model::new(&Settings::default()).unwrap();
        model.history = vec![fight(1, 4.0, &[]), fight(2, 45.0, &[]), fight(3, 4.0, &[])];
        let listed = |model: &Model| model.listed().map(|f| f.at).collect::<Vec<_>>();
        assert_eq!(listed(&model), [3, 2, 1]);
        model.listing.lengths = Lengths::from(30);
        model.marks.pinned.insert(1);
        assert_eq!(listed(&model), [2, 1]);
        assert_eq!(model.kept().count(), 3);
    }

    #[test]
    fn a_part_that_is_missing_forgets_the_place_until_the_next_login() {
        let mut model = Model::new(&Settings::default()).unwrap();
        model.set_playing();
        assert_eq!(model.status, Status::Playing);
        model.combat.on_field = Some(10000002);
        model.set_incomplete(true);
        model.set_playing();
        assert_eq!(model.status, Status::Incomplete);
        assert_eq!(model.combat.on_field, None);
        assert!(!model.linked());
        model.set_incomplete(false);
        model.set_playing();
        assert_eq!(model.status, Status::Playing);
    }

    #[test]
    fn a_recording_being_made_is_shown_as_the_game() {
        let name = format!("aaru-engine-follow-{}.jsonl", std::process::id());
        let path = std::env::temp_dir().join(name);
        let now = chrono::Local::now().to_rfc3339();
        let lines = [
            format!(r#"{{"type":"connection","time":"{now}","event":"handshake_requested"}}"#),
            format!(
                r#"{{"type":"command","time":"{now}","dir":"sent","command_id":1,"data":"CAE="}}"#
            ),
        ];
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let mut follower = Follower::open(path.to_str().unwrap()).unwrap();
        let mut model = Model::new(&Settings::default()).unwrap();
        catch_up(&mut model, &mut follower).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(model.status, Status::Playing);
        assert!(model.linked() && !model.persistent);
    }

    #[test]
    fn saved_data_is_not_the_game() {
        let mut model = Model::new(&Settings::default()).unwrap();
        assert!(!model.linked());
        // On the title screen, then playing.
        model.set_status(Status::Opened);
        assert!(!model.linked());
        model.since = Some(0);
        model.set_status(Status::Playing);
        assert!(model.linked());
        // A silence may only be a slow loading screen.
        model.set_status(Status::Opened);
        assert!(model.linked());
        model.since = None;
        model.set_status(Status::Waiting);
        assert!(!model.linked());
    }
}
