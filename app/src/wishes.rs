//! Reading, importing and exporting wishes, off the UI thread.

use std::path::Path;

use aaru_core::wish_files;
use aaru_core::wish_log::{self, Link, Problem};
use aaru_core::wishes::Archive;
use anyhow::{Context, Result};
use chrono::Local;

use crate::engine::Engine;
use crate::settings;

const FILE: &str = "wishes.json";

/// What the last action on the wishes gave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Nothing,
    /// Wishes received so far.
    Reading(usize),
    /// New wishes.
    Added(usize),
    /// Wishes left out of the file.
    Exported(usize),
    Failed(Problem),
    /// The file is not a wish history, or is damaged.
    Unreadable,
    NotSaved,
}

pub fn load() -> Archive {
    let mut archive = settings::file(FILE).map_or_else(Archive::default, |p| Archive::load(&p));
    wish_files::identify(&mut archive);
    archive
}

fn save(archive: &Archive) -> Result<()> {
    archive.save(&settings::file(FILE).context("user folder not found")?)
}

impl Engine {
    /// Reads what is new from the game's web service. Takes several seconds:
    /// not to be called on the UI thread.
    pub fn read_wishes(&self) {
        let Some(archive) = self.start() else {
            return;
        };
        let read = || {
            let links = wish_log::links()?;
            let mut service = wish_log::online();
            let link = service.working(links)?;
            service.read(&link, &archive, |count| {
                self.report(Outcome::Reading(count));
            })
        };
        let outcome = match read() {
            Ok(account) => self.add(vec![account]),
            Err(problem) => Outcome::Failed(problem),
        };
        self.report(outcome);
    }

    /// The history's address, for another tool. Not to be called on the UI
    /// thread.
    pub fn wish_link(&self) -> Option<Link> {
        self.start()?;
        let link = wish_log::links().and_then(|links| wish_log::online().working(links));
        self.report(
            link.as_ref()
                .map_or_else(|problem| Outcome::Failed(*problem), |_| Outcome::Nothing),
        );
        link.ok()
    }

    pub fn import_wishes(&self, path: &Path) {
        if self.start().is_none() {
            return;
        }
        let text = std::fs::read_to_string(path);
        let accounts = text.map_err(Into::into).and_then(|t| wish_files::read(&t));
        let outcome = accounts.map_or(Outcome::Unreadable, |accounts| self.add(accounts));
        self.report(outcome);
    }

    pub fn export_wishes(&self, path: &Path) {
        let (text, left_out) = {
            let model = self.model();
            wish_files::write(&model.wishes, Local::now().timestamp())
        };
        let written = std::fs::write(path, text);
        self.report(written.map_or(Outcome::NotSaved, |()| Outcome::Exported(left_out)));
    }

    pub fn show_account(&self, uid: u64) {
        let mut model = self.model();
        model.wishes.shown = Some(uid);
        // Losing this choice is harmless.
        let _ = save(&model.wishes);
        model.touch();
    }

    /// `None` if a reading is already going on.
    fn start(&self) -> Option<Archive> {
        let mut model = self.model();
        if matches!(model.wish_outcome, Outcome::Reading(_)) {
            return None;
        }
        model.wish_outcome = Outcome::Reading(0);
        model.touch();
        Some(model.wishes.clone())
    }

    fn report(&self, outcome: Outcome) {
        let mut model = self.model();
        model.wish_outcome = outcome;
        model.touch();
    }

    fn add(&self, accounts: Vec<wish_files::Account>) -> Outcome {
        let mut model = self.model();
        let mut added = 0;
        for account in accounts {
            added += model
                .wishes
                .merge(account.uid, account.timezone, account.wishes);
        }
        match save(&model.wishes) {
            Ok(()) => Outcome::Added(added),
            Err(_) => Outcome::NotSaved,
        }
    }
}
