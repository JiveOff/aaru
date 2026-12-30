//! Reading the account's history when the player opens it in game, off every other thread.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use aaru_core::capture::decoder::Direction;
use aaru_core::capture::report;
use aaru_core::wishes::ledger::{self, Coin, Ledger, Line, Reading};
use aaru_core::wishes::ledger_files::{self, Unreadable};
use aaru_core::wishes::web_key::{Page, WebKey};
use aaru_core::wishes::wish_log::{self, Link, Problem};
use chrono::Local;

use crate::accounts;
use crate::engine::{Engine, Model, lock};
use crate::wishes;

/// The game may ask for the key several times for one page.
const REST: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Nothing,
    /// Lines received so far.
    Reading(usize),
    Done,
    /// Lines of a file that were not known.
    Added(usize),
    Unreadable(Unreadable),
    Failed(Problem),
    NotSaved,
}

/// Reads what the page that the player just opened gives access to. The key goes away with
/// the thread that uses it.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub fn watch(
    shared: &Arc<Mutex<Model>>,
    model: &mut Model,
    dir: Direction,
    id: u16,
    message: &[u8],
) {
    if dir != Direction::Received || !model.read_pages {
        return;
    }
    let Some((page, key)) = WebKey::read(id, message) else {
        return;
    };
    match page {
        Page::Wishes => {
            if model.page_read(Page::Wishes) {
                let shared = shared.clone();
                thread::spawn(move || wishes::read(&shared, || Ok(vec![Link::with(&key)])));
            }
        }
        Page::Feedback => {
            if !model.is_reading_ledger() && model.page_read(Page::Feedback) {
                model.ledger_outcome = Outcome::Reading(0);
                model.touch();
                let shared = shared.clone();
                thread::spawn(move || read(&shared, &key));
            }
        }
        // Only its name, to find Feedback again if the game renames it.
        Page::Other(name) => report::note("Web page", name),
    }
}

impl Engine {
    /// Adds the lines of a file to the account on display. Not to be called on the UI thread.
    pub fn import_ledger(&self, path: &Path) {
        let uid = {
            let mut model = self.model();
            // Whoever finishes last would erase what the other one saved.
            let (Some(uid), false) = (model.uid, model.is_reading_ledger()) else {
                return;
            };
            model.ledger_outcome = Outcome::Reading(0);
            uid
        };
        let text = fs::read_to_string(path).map_err(|_| Unreadable::Columns);
        let outcome = match text.and_then(|text| ledger_files::read(&text)) {
            Ok(lines) => add(self.shared(), uid, lines),
            Err(why) => Outcome::Unreadable(why),
        };
        let mut model = self.model();
        model.ledger_outcome = outcome;
        model.touch();
    }
}

fn add(model: &Mutex<Model>, uid: u64, lines: BTreeMap<Coin, Vec<Line>>) -> Outcome {
    let Ok(mut ledger) = accounts::saved_ledger(uid) else {
        return Outcome::NotSaved;
    };
    ledger.timezone = aaru_core::wishes::timezone(uid);
    let added = ledger.import(lines);
    if added == 0 {
        return Outcome::Added(0);
    }
    let Some(path) = accounts::file(Some(uid), accounts::LEDGER) else {
        return Outcome::NotSaved;
    };
    // The wrong file cannot be taken out again: what was there before it stays beside.
    if path.exists() && fs::copy(&path, path.with_extension("before-import.json")).is_err() {
        return Outcome::NotSaved;
    }
    if ledger.save(&path).is_err() {
        return Outcome::NotSaved;
    }
    let mut model = lock(model);
    if model.uid == Some(uid) {
        model.ledger = Arc::new(ledger);
    }
    Outcome::Added(added)
}

impl Model {
    pub fn is_reading_ledger(&self) -> bool {
        matches!(self.ledger_outcome, Outcome::Reading(_))
    }

    /// Whether to read this page now: not twice in a row.
    fn page_read(&mut self, page: Page) -> bool {
        let now = Instant::now();
        let last = self.pages_read.iter().rev().find(|(p, _)| *p == page);
        if last.is_some_and(|(_, at)| now.duration_since(*at) < REST) {
            return false;
        }
        self.pages_read.retain(|(p, _)| *p != page);
        self.pages_read.push((page, now));
        true
    }
}

fn read(model: &Mutex<Model>, key: &WebKey) {
    let lang = lock(model).lang();
    let now = Local::now().timestamp_millis();
    let report = |outcome| {
        let mut model = lock(model);
        model.ledger_outcome = outcome;
        model.touch();
    };
    let reading = ledger::read(
        &mut wish_log::online(),
        key,
        lang,
        now,
        accounts::saved_ledger,
        |count| report(Outcome::Reading(count)),
    );
    report(match reading {
        Ok(reading) => keep(model, reading),
        Err(problem) => Outcome::Failed(problem),
    });
}

fn keep(model: &Mutex<Model>, reading: Reading) -> Outcome {
    let Reading {
        uid,
        ledger,
        problem,
    } = reading;
    let saved = accounts::file(Some(uid), accounts::LEDGER);
    if saved.is_none_or(|path| ledger.save(&path).is_err()) {
        return Outcome::NotSaved;
    }
    let mut model = lock(model);
    if model.uid == Some(uid) {
        model.ledger = Arc::<Ledger>::new(ledger);
    }
    problem.map_or(Outcome::Done, Outcome::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn a_page_is_not_read_twice_in_a_row() {
        let mut model = Model::new(&Settings::default()).unwrap();
        assert!(model.page_read(Page::Feedback));
        assert!(!model.page_read(Page::Feedback));
        assert!(model.page_read(Page::Wishes));
    }
}
