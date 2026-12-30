//! Leyline, the format of Teyvat.me: a GOOD file with more of the account in `gi_*` keys
//! (https://teyvat.me/developers), and its delta, what changed since a file.
//!
//! What Aaru does not know is left out, never guessed: for the site, absent is not "none".

#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::account::Account;
use crate::account::roster::{Character, Roster};
use crate::export::good;
use crate::names::Names;

/// Most changes in a delta. Beyond, a whole file is sent instead.
pub const MOST_CHANGES: usize = 2000;

/// What the player chooses to share or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    /// With their friendship and experience.
    Characters,
    Weapons,
    Artifacts,
    Materials,
    /// Nickname, signature, namecard and picture.
    Profile,
    /// Adventure Rank.
    Rank,
    Achievements,
    Exploration,
}

impl Part {
    pub const ALL: [Self; 8] = [
        Self::Characters,
        Self::Weapons,
        Self::Artifacts,
        Self::Materials,
        Self::Profile,
        Self::Rank,
        Self::Achievements,
        Self::Exploration,
    ];

    /// Its name in `gi_off`.
    fn name(self) -> &'static str {
        match self {
            Self::Characters => "characters",
            Self::Weapons => "weapons",
            Self::Artifacts => "artifacts",
            Self::Materials => "materials",
            Self::Profile => "gi_player.profile",
            Self::Rank => "gi_player.numbers",
            Self::Achievements => "gi_achievements",
            Self::Exploration => "gi_exploration",
        }
    }
}

/// Why a file is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Login,
    Manual,
    /// The site asked for a file in place of its many deltas.
    Collapse,
    /// The site no longer knows where the deltas were.
    Resync,
}

impl Reason {
    fn name(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Manual => "manual",
            Self::Collapse => "collapse",
            Self::Resync => "resync",
        }
    }
}

/// An account as the player shares it: the file, without why and when it is sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Shared {
    uid: u64,
    file: Map<String, Value>,
}

impl Shared {
    /// `names` must be in English. Only what is in `parts` is ever put in, besides the UID,
    /// which tells the site whose account it is.
    pub fn new(
        uid: u64,
        roster: &Roster,
        account: &Account,
        names: &Names,
        parts: &[Part],
    ) -> Self {
        let mut file = Map::new();
        let mut player = Map::from_iter([("uid".to_owned(), uid.into())]);
        for part in parts {
            match part {
                Part::Characters => characters(roster, names, &mut file),
                Part::Weapons => {
                    file.insert("weapons".into(), weapons(roster, names));
                }
                Part::Artifacts => {
                    file.insert("artifacts".into(), artifacts(roster, names));
                }
                Part::Materials => {
                    let materials = good::materials(roster, names);
                    file.insert("materials".into(), materials.into());
                }
                Part::Profile => profile(account, &mut player),
                Part::Rank => {
                    let rank = account.profile.as_ref().map(|p| p.rank);
                    player.extend(rank.map(|rank| ("ar".to_owned(), rank.into())));
                }
                Part::Achievements => achievements(account, &mut file),
                Part::Exploration if account.exploration.is_empty() => {}
                Part::Exploration => {
                    let areas = by_id(account.exploration.iter().map(|(id, points)| (id, *points)));
                    file.insert("gi_exploration".into(), json!({ "explore": areas }));
                }
            }
        }
        let off = Part::ALL.iter().filter(|part| !parts.contains(part));
        file.insert("gi_off".into(), off.map(|part| part.name()).collect());
        file.insert("gi_player".into(), player.into());
        Self { uid, file }
    }

    /// The file to send. `at` in milliseconds; `session` is another for each login; `seq`:
    /// the last delta sent before.
    pub fn file(&self, reason: Reason, session: &str, seq: u64, at: i64) -> Value {
        let mut file = self.file.clone();
        file.extend([
            ("format".to_owned(), "GOOD".into()),
            ("version".to_owned(), 3.into()),
            ("source".to_owned(), "Aaru".into()),
            ("leyline".to_owned(), 1.into()),
            ("timestamp".to_owned(), at.into()),
            (
                "gi_capture".to_owned(),
                json!({
                    "v": 1,
                    "reason": reason.name(),
                    "session": session,
                    "world": 1,
                    "journal": { "seq": seq },
                }),
            ),
        ]);
        file.into()
    }

    /// What changed since `before`. Exploration is not in it: the format has no place for it
    /// there, it goes with the next file.
    pub fn changes(&self, before: &Self) -> Vec<Value> {
        let (old, new) = (before.entries(), self.entries());
        let mut changes = Vec::new();
        for (path, value) in &new {
            match old.get(path) {
                Some(known) if known == value => {}
                Some(known) if is_item(path) => fields(path, known, value, &mut changes),
                None if is_item(path) => changes.push(json!(["add", path, value])),
                _ => changes.push(json!(["set", path, value])),
            }
        }
        let gone = old.keys().filter(|path| !new.contains_key(*path));
        changes.extend(gone.map(|path| json!(["del", path])));
        changes
    }

    /// `base`: how the site calls the file that the deltas follow.
    pub fn delta(&self, changes: &[Value], session: &str, base: &str, seq: u64, at: i64) -> Value {
        json!({
            "format": "GOOD-X-delta",
            "v": 1,
            "uid": self.uid,
            "session": session,
            "seq": seq,
            "base": base,
            "at": at,
            "changes": changes,
            "sum": self.sum(),
        })
    }

    fn list(&self, key: &str) -> &[Value] {
        let list = self.file.get(key).and_then(Value::as_array);
        list.map_or(&[], Vec::as_slice)
    }

    /// Totals of the whole account, for the site's charts.
    fn sum(&self) -> Value {
        let materials = self.file.get("materials").and_then(Value::as_object);
        let count = |key| materials.and_then(|m| m.get(key)?.as_u64()).unwrap_or(0);
        let spare = |rarity: u64| {
            let artifacts = self.list("artifacts").iter();
            let spare = artifacts
                .filter(|a| a["rarity"] == rarity && a["lock"] == false && a["location"] == "");
            spare.count()
        };
        json!({
            "characters": self.list("characters").len(),
            "weapons": self.list("weapons").len(),
            "artifacts": self.list("artifacts").len(),
            "materials": materials.map_or(0, Map::len),
            "mora": count("Mora"),
            "primogem": count("Primogem"),
            "artifact3": spare(3),
            "artifact4": spare(4),
        })
    }

    /// Everything a delta can tell, by its path there.
    fn entries(&self) -> BTreeMap<Vec<String>, Value> {
        let mut entries = BTreeMap::new();
        let path = |parts: &[&str]| parts.iter().map(|&part| part.to_owned()).collect();
        for (list, key) in [
            ("characters", "key"),
            ("weapons", "gi_guid"),
            ("artifacts", "gi_guid"),
        ] {
            for item in self.list(list) {
                let key = item[key].as_str().unwrap_or_default();
                entries.insert(path(&[list, key]), item.clone());
            }
        }
        let of = |key: &str| self.file.get(key).and_then(Value::as_object);
        for list in ["materials", "gi_player"] {
            for (key, value) in of(list).into_iter().flatten() {
                entries.insert(path(&[list, key]), value.clone());
            }
        }
        for (character, more) in of("gi_characters").into_iter().flatten() {
            for (key, value) in more.as_object().into_iter().flatten() {
                entries.insert(path(&["gi_characters", character, key]), value.clone());
            }
        }
        let times = of("gi_achievement_times");
        for id in self.list("gi_achievements") {
            let id = id.to_string();
            let time = times.and_then(|times| times.get(&id)).cloned();
            entries.insert(path(&["achievements", &id]), time.unwrap_or(0.into()));
        }
        entries
    }
}

/// Added whole, then changed field by field.
fn is_item(path: &[String]) -> bool {
    matches!(path[0].as_str(), "characters" | "weapons" | "artifacts")
}

fn fields(path: &[String], old: &Value, new: &Value, changes: &mut Vec<Value>) {
    for (field, value) in new.as_object().into_iter().flatten() {
        let known = &old[field];
        if known == value {
            continue;
        }
        let path = [path, std::slice::from_ref(field)].concat();
        if field == "talent" {
            fields(&path, known, value, changes);
        } else {
            changes.push(json!(["set", path, value]));
        }
    }
}

/// The Traveler goes with their element.
fn key(character: &Character, names: &Names) -> String {
    let mut key = good::character(character.avatar, names);
    if good::is_traveler(character.avatar)
        && let Some(element) = character.element().and_then(|e| e.key())
    {
        key += &good::key(element);
    }
    key
}

fn characters(roster: &Roster, names: &Names, file: &mut Map<String, Value>) {
    let mut list = Vec::new();
    let mut more = Map::new();
    for c in &roster.characters {
        let key = key(c, names);
        let [auto, skill, burst] = c.base_talents;
        list.push(json!({
            "key": key,
            "level": c.level,
            "constellation": c.constellations,
            "ascension": c.ascension,
            "talent": { "auto": auto, "skill": skill, "burst": burst },
        }));
        let mut extra = json!({ "exp": c.experience });
        if !good::is_traveler(c.avatar) {
            extra["friendship"] = c.friendship.into();
        }
        more.insert(key, extra);
    }
    list.sort_by_cached_key(|c| c["key"].to_string());
    file.insert("characters".into(), list.into());
    file.insert("gi_characters".into(), more.into());
}

fn weapons(roster: &Roster, names: &Names) -> Value {
    let owned = roster.owned_weapons();
    let weapons = owned.map(|(guid, weapon, owner)| {
        let mut item = good::weapon(weapon, &location(owner, names), names);
        item["gi_guid"] = guid.to_string().into();
        item["gi_exp"] = weapon.experience.into();
        (guid, item)
    });
    in_order(weapons)
}

fn artifacts(roster: &Roster, names: &Names) -> Value {
    let owned = roster.all_artifacts();
    let artifacts = owned.filter_map(|owned| {
        let owner = location(owned.owner, names);
        let mut item = good::artifact(owned.artifact, &owner, names)?;
        item["gi_guid"] = owned.guid.to_string().into();
        item["totalRolls"] = owned.artifact.subs.len().into();
        Some((owned.guid, item))
    });
    in_order(artifacts)
}

/// The bag has no order of its own: the same account must give the same file.
fn in_order(items: impl Iterator<Item = (u64, Value)>) -> Value {
    let items: BTreeMap<u64, Value> = items.collect();
    items.into_values().collect()
}

fn location(owner: Option<u64>, names: &Names) -> String {
    owner.map_or(String::new(), |avatar| good::character(avatar, names))
}

fn profile(account: &Account, player: &mut Map<String, Value>) {
    let Some(profile) = &account.profile else {
        return;
    };
    player.insert("nickname".into(), profile.nickname.clone().into());
    player.insert("signature".into(), profile.signature.clone().into());
    if profile.card != 0 {
        player.insert("nameCard".into(), profile.card.into());
    }
    if profile.picture != 0 {
        player.insert("profilePicture".into(), json!({ "id": profile.picture }));
    }
}

fn achievements(account: &Account, file: &mut Map<String, Value>) {
    if account.achievements.is_empty() {
        return;
    }
    let done = account.achievements.iter().filter(|(_, p)| p.done);
    let done: BTreeMap<u64, Option<i64>> = done.map(|(id, p)| (*id, p.at)).collect();
    let times = done.iter().filter_map(|(id, at)| Some((id, (*at)?)));
    let times = by_id(times.filter(|(_, at)| *at > 0));
    file.insert("gi_achievements".into(), done.keys().copied().collect());
    file.insert("gi_achievement_times".into(), times);
}

fn by_id<'a>(entries: impl Iterator<Item = (&'a u64, impl Into<Value>)>) -> Value {
    let entries = entries.map(|(id, value)| (id.to_string(), value.into()));
    Value::Object(entries.collect())
}
