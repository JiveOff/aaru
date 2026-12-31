//! The names and covers of the Miliastra's stages, asked to HoYoLAB when the player enters one.
//! The names are kept for past fights.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::{fs, thread};

use aaru_core::account::Realm;
use aaru_core::capture::report;
use aaru_core::lang::Lang;
use aaru_core::map::stages::{self, Stage};
use aaru_core::map::tracker::Shown;
use anyhow::Result;

use crate::engine::{Model, lock};
use crate::{assets, settings};

const FILE: &str = "stages.json";

#[derive(Default)]
pub struct Stages {
    names: HashMap<Lang, BTreeMap<u64, String>>,
    asked: Option<u64>,
    /// The one where the player is.
    pub here: Option<(u64, Stage)>,
}

impl Stages {
    pub fn load(&mut self) {
        let saved = settings::file(FILE).and_then(|path| fs::read(path).ok());
        let names = saved.and_then(|saved| serde_json::from_slice(&saved).ok());
        self.names = names.unwrap_or_default();
    }

    pub fn name(&self, id: u64, lang: Lang) -> Option<&str> {
        Some(self.names.get(&lang)?.get(&id)?)
    }

    /// Asked again from the next packet: the setting or the language changed.
    pub fn forget(&mut self) {
        self.asked = None;
        self.here = None;
    }

    fn save(&self) -> Result<()> {
        if let Some(path) = settings::file(FILE) {
            fs::write(path, serde_json::to_vec(&self.names)?)?;
        }
        Ok(())
    }
}

impl Model {
    pub fn set_stage_names(&mut self, on: bool) {
        self.stage_names = on;
        self.stages.forget();
        self.locate();
        self.touch();
    }

    /// Where the player is, with the name of the Miliastra's stage.
    pub fn locate(&mut self) -> bool {
        let stage = self.tracker.stage().filter(|_| self.stage_names);
        let name = stage.and_then(|id| self.stages.name(id, self.lang));
        let name = name.map(str::to_owned);
        let place = self.tracker.shown().map(|shown| Shown {
            state: name.or(shown.state),
            ..shown
        });
        let moved = place != self.place;
        self.place = place;
        moved
    }
}

/// Once each time the player enters a stage: the address of its cover does not last.
pub fn look(shared: &Arc<Mutex<Model>>, model: &mut Model) {
    let stage = model.tracker.stage();
    if stage.is_none() {
        model.stages.forget();
    }
    let Some(id) = stage.filter(|id| model.stage_names && model.stages.asked != Some(*id)) else {
        return;
    };
    let Some(realm) = model.uid.and_then(Realm::of) else {
        return;
    };
    model.stages.asked = Some(id);
    model.stages.here = None;
    let lang = model.lang;
    let shared = shared.clone();
    thread::spawn(move || {
        if let Err(error) = ask(&shared, id, realm, lang) {
            report::note("Stage", format!("{error:#}"));
        }
    });
}

fn ask(shared: &Mutex<Model>, id: u64, realm: Realm, lang: Lang) -> Result<()> {
    let Some(stage) = stages::ask(id, realm, lang)? else {
        return Ok(());
    };
    let still = |model: &Model| model.stages.asked == Some(id) && model.lang == lang;
    {
        let mut model = lock(shared);
        if !still(&model) {
            return Ok(());
        }
        let names = model.stages.names.entry(lang).or_default();
        if names.insert(id, stage.name.clone()).as_ref() != Some(&stage.name) {
            model.stages.save()?;
        }
        model.stages.here = Some((id, stage.clone()));
        model.locate();
        model.touch();
    }
    if let Some(cover) = stage.download_cover()? {
        let mut model = lock(shared);
        if still(&model) {
            assets::set_cover(id, cover);
            model.touch();
        }
    }
    Ok(())
}
