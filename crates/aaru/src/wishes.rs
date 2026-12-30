//! Reading, importing and exporting wishes, off the UI thread.

use std::path::Path;
use std::sync::Mutex;

use aaru_core::wishes::wish_files;
use aaru_core::wishes::wish_log::{self, Link, Problem};
use anyhow::{Context, Result};
use chrono::Local;

use crate::accounts;
use crate::engine::{Engine, Model, lock};

/// What the last action on the wishes gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Nothing,
    /// Wishes received so far.
    Reading(usize),
    /// New wishes of the account on display.
    Added(usize),
    /// New wishes per account, when others than the one on display had some.
    Shared(Vec<(u64, usize)>),
    /// Wishes left out of the file.
    Exported(usize),
    Failed(Problem),
    /// The file is not a wish history, or is damaged.
    Unreadable,
    NotSaved,
}

/// The files Aaru writes.
#[derive(Clone, Copy)]
pub enum Format {
    Uigf,
    Csv,
}

impl Engine {
    /// Reads what is new from the game's web service. Takes several seconds:
    /// not to be called on the UI thread.
    pub fn read_wishes(&self) {
        read(self.shared(), wish_log::links);
    }

    /// The history's address, for another tool. Not to be called on the UI
    /// thread.
    pub fn wish_link(&self) -> Option<Link> {
        if !start(self.shared()) {
            return None;
        }
        let link = wish_log::links().and_then(|links| wish_log::online().working(links));
        report(
            self.shared(),
            link.as_ref()
                .map_or_else(|problem| Outcome::Failed(*problem), |_| Outcome::Nothing),
        );
        link.ok()
    }

    pub fn import_wishes(&self, path: &Path) {
        if !start(self.shared()) {
            return;
        }
        let text = std::fs::read_to_string(path);
        let accounts = text.map_err(Into::into).and_then(|t| wish_files::read(&t));
        let outcome = accounts.map_or(Outcome::Unreadable, |accounts| {
            add(self.shared(), accounts, None)
        });
        report(self.shared(), outcome);
    }

    pub fn export_wishes(&self, path: &Path, format: Format) {
        let (text, left_out) = {
            let model = self.model();
            let Some(uid) = model.uid else {
                return;
            };
            match format {
                Format::Uigf => wish_files::uigf(uid, &model.wishes, Local::now().timestamp()),
                Format::Csv => wish_files::csv(&model.wishes),
            }
        };
        let written = std::fs::write(path, text);
        report(
            self.shared(),
            written.map_or(Outcome::NotSaved, |()| Outcome::Exported(left_out)),
        );
    }
}

/// `links` gives those that may open the history.
pub fn read(model: &Mutex<Model>, links: impl FnOnce() -> Result<Vec<Link>, Problem>) {
    if !start(model) {
        return;
    }
    let read = || {
        let links = links()?;
        let mut service = wish_log::online();
        let link = service.working(links)?;
        let saved = |uid| accounts::saved_wishes(uid).unwrap_or_default();
        service.read(&link, saved, |count| {
            report(model, Outcome::Reading(count));
        })
    };
    let now = Local::now().timestamp_millis();
    let outcome = match read() {
        Ok(account) => add(model, vec![account], Some(now)),
        Err(problem) => Outcome::Failed(problem),
    };
    report(model, outcome);
}

/// False if a reading is already going on.
fn start(model: &Mutex<Model>) -> bool {
    let mut model = lock(model);
    if matches!(model.wish_outcome, Outcome::Reading(_)) {
        return false;
    }
    model.wish_outcome = Outcome::Reading(0);
    model.touch();
    true
}

fn report(model: &Mutex<Model>, outcome: Outcome) {
    let mut model = lock(model);
    model.wish_outcome = outcome;
    model.touch();
}

/// Each account's wishes go to its own folder. The one on display does not
/// change, unless there is none.
///
/// `read_at` is for what comes from the game, not from a file.
fn add(model: &Mutex<Model>, accounts: Vec<wish_files::Account>, read_at: Option<i64>) -> Outcome {
    let mut model = lock(model);
    let mut added = Vec::new();
    for account in accounts {
        let uid = account.uid;
        match save(account, read_at) {
            Ok(count) => added.push((uid, count)),
            Err(_) => return Outcome::NotSaved,
        }
        if model.uid == Some(uid) {
            model.wishes = accounts::saved_wishes(uid).unwrap_or_default();
        }
    }
    model.refresh_saved();
    if let Some((uid, _)) = added.first()
        && model.uid.is_none()
        && model.can_choose()
    {
        model.restore(Some(*uid));
    }
    match added[..] {
        [(uid, count)] if model.uid == Some(uid) => Outcome::Added(count),
        _ => Outcome::Shared(added),
    }
}

/// Returns how many wishes are new.
fn save(account: wish_files::Account, read_at: Option<i64>) -> Result<usize> {
    let path = accounts::file(Some(account.uid), accounts::WISHES);
    let path = path.context("user folder not found")?;
    let mut history = accounts::saved_wishes(account.uid)?;
    history.timezone = account.timezone;
    history.read_at = read_at.or(history.read_at);
    let added = history.merge(account.wishes);
    history.save(&path)?;
    Ok(added)
}
