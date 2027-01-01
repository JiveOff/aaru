//! What the account has, over HTTP: the same things that the events tell as they come.

use aaru_core::account::achievements::TABLE;
use aaru_core::account::exploration::AREAS;
use serde_json::{Value, json};

use super::events::{Words, explored, item, items, named, raised, wished};
use super::gear::{Worn, gear};
use crate::engine::Model;

/// Newest first, numbered from the oldest one that Aaru knows.
pub fn wishes(model: &Model, limit: usize, before: Option<i64>) -> Value {
    let pulls = model.wishes.all_pulls().all;
    let numbered = (1i64..).zip(&pulls).collect::<Vec<_>>();
    let asked = numbered.into_iter().rev();
    let asked = asked.filter(|(number, _)| before.is_none_or(|before| *number < before));
    let wishes = asked.take(limit).filter_map(|(number, pull)| {
        let mut wish = wished(pull, &model.names)?;
        wish["number"] = json!(number);
        Some(wish)
    });
    json!({ "wishes": wishes.collect::<Vec<_>>() })
}

pub fn characters(model: &Model) -> Option<Value> {
    let owned = model.roster.characters.iter();
    let entries = owned.map(|owned| {
        let mut entry = raised(owned, &model.names);
        let gear = gear(&Worn::of(&model.roster, owned), &model.names);
        entry["weapon"] = gear["weapon"].clone();
        entry["artifacts"] = gear["artifacts"].clone();
        entry
    });
    list("characters", entries)
}

pub fn items_held(model: &Model) -> Option<Value> {
    let held = items(model).into_iter().filter(|(_, count)| *count > 0);
    list("items", held.map(|(id, n)| item(id, n, &model.names)))
}

pub fn achievements(model: &Model, words: &Words) -> Option<Value> {
    let known = &model.account.achievements;
    if known.is_empty() {
        return None;
    }
    let all = TABLE.achievements.iter().map(|achievement| {
        let progress = known.get(&achievement.id);
        let done = progress.filter(|progress| progress.done);
        let mut entry = named(achievement, words);
        entry["done"] = json!(done.is_some());
        entry["finished"] = json!(done.and_then(|progress| progress.at));
        entry
    });
    list("achievements", all)
}

pub fn exploration(model: &Model, words: &Words) -> Option<Value> {
    let points = &model.account.exploration;
    if points.is_empty() {
        return None;
    }
    let areas = AREAS.iter();
    list(
        "areas",
        areas.filter_map(|area| explored(area, points, words)),
    )
}

/// `None` if it is empty: the game has not sent it yet.
fn list(name: &str, entries: impl Iterator<Item = Value>) -> Option<Value> {
    let entries: Vec<Value> = entries.collect();
    (!entries.is_empty()).then(|| json!({ name: entries }))
}
