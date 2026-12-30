//! Wishes, bag and characters.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::account::gear;
use aaru_core::combat::Combat;
use aaru_core::protocol;
use aaru_core::protocol::proto::varints;
use aaru_core::protocol::tree::{Message, Value};
use aaru_core::wishes::{is_character, item_id, made};
use anyhow::Result;
use base64::prelude::*;

use super::Line;
use super::search::clock;

/// Checks how characters are read: numbers, and the current team.
/// Repeated groups, each with a character or weapon, one or ten in all.
pub(super) fn wishes(path: &str) -> Result<()> {
    // Masterless Starglitter and Stardust, given with each wish.
    const EXTRA: [u64; 2] = [221, 222];
    // Never drawn, but in many messages.
    const TRAVELERS: [u64; 2] = [10000005, 10000007];
    let drawable = |id: u64| {
        !TRAVELERS.contains(&id)
            && (gear::weapon(id).is_some()
                || (is_character(id) && gear::avatar_stars(id).is_some()))
    };
    for line in BufReader::new(File::open(path)?).lines() {
        let Ok(Line::Command {
            time,
            dir,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        else {
            continue;
        };
        let data = BASE64_STANDARD.decode(data)?;
        let Some(message) = Message::new(&data) else {
            continue;
        };
        let mut groups: BTreeMap<u32, Vec<Vec<u64>>> = BTreeMap::new();
        for (field, value) in message.fields() {
            if let Value::Bytes(bytes) = value {
                let values = varints(bytes).unwrap_or_default();
                let values = values.iter().map(|v| v.value).collect();
                groups.entry(field).or_default().push(values);
            }
        }
        for (field, groups) in groups {
            let items: Vec<u64> = groups
                .iter()
                .filter_map(|values| values.iter().map(|v| item_id(*v)).find(|v| drawable(*v)))
                .collect();
            if items.len() != groups.len() || ![1, 10].contains(&items.len()) {
                continue;
            }
            let extra = groups
                .iter()
                .all(|values| values.iter().any(|v| EXTRA.contains(v)));
            let read = made(time.timestamp_millis(), command_id, &data, 0).len();
            let note = match (read, extra) {
                (1.., _) => ", read by Aaru",
                (0, true) => ", with stardust",
                (0, false) => "",
            };
            println!(
                "{} {dir} id {command_id} field {field}: {items:?}{note}",
                clock(time)
            );
        }
    }
    Ok(())
}

/// What the inventory page would follow. Prints no amount.
pub(super) fn bag(path: &str) -> Result<()> {
    use aaru_core::account::materials;
    use aaru_core::account::roster::Roster;
    let mut roster = Roster::default();
    // Changes of a material, of a currency, of a character's levels, of a weapon or
    // an artifact.
    let mut changes: BTreeMap<u16, [usize; 4]> = BTreeMap::new();
    let levels = |r: &Roster| -> Vec<(u32, u32, u32, [u32; 3])> {
        let levels = r.characters.iter();
        let levels = levels.map(|c| (c.level, c.experience, c.ascension, c.base_talents));
        levels.collect()
    };
    let wallet = |r: &Roster| materials::CURRENCIES.map(|(_, id)| r.currency(id));
    for line in BufReader::new(File::open(path)?).lines() {
        let Ok(Line::Command {
            time,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        else {
            continue;
        };
        let data = BASE64_STANDARD.decode(data)?;
        let before = protocol::current()
            .identify(command_id)
            .is_none()
            .then(|| (roster.materials(), wallet(&roster), levels(&roster)));
        if !roster.command(time.timestamp_millis(), command_id, &data) {
            continue;
        }
        let Some((materials, currencies, characters)) = before else {
            println!("{} {command_id}: known command", clock(time));
            continue;
        };
        let kind = match (
            materials != roster.materials(),
            currencies != wallet(&roster),
            characters != levels(&roster),
        ) {
            (true, ..) => 0,
            (_, true, _) => 1,
            (.., true) => 2,
            _ => 3,
        };
        changes.entry(command_id).or_default()[kind] += 1;
    }
    for (id, [materials, currencies, levels, gear]) in changes {
        println!(
            "{id}: {materials} materials, {currencies} currencies, {levels} levels, {gear} gear"
        );
    }
    let bag = roster.materials();
    let unknown = bag.keys().filter(|id| materials::material(**id).is_none());
    println!("materials: {}, not shown: {}", bag.len(), unknown.count());
    println!("weapons: {}", roster.all_weapons().count());
    println!("artifacts: {}", roster.artifact_count());
    // By level shown in game, active substats and inactive ones.
    let mut inactive: BTreeMap<(u32, usize, usize), usize> = BTreeMap::new();
    for a in roster.all_artifacts().map(|owned| owned.artifact) {
        if !a.inactive_subs.is_empty() {
            let active = gear::sub_stats(&a.subs).len();
            let known = gear::sub_stats(&a.inactive_subs).len();
            *inactive
                .entry((a.level.saturating_sub(1), active, known))
                .or_default() += 1;
        }
    }
    println!("with inactive substats (level, active, inactive): {inactive:?}");
    println!(
        "currencies known: {:?}",
        wallet(&roster).map(|c| c.is_some())
    );
    Ok(())
}

pub(super) fn roster(path: &str) -> Result<()> {
    use aaru_core::account::roster::Roster;
    let mut roster = Roster::default();
    let mut combat = Combat::default();
    for line in BufReader::new(File::open(path)?).lines() {
        if let Ok(Line::Command {
            time,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        {
            let data = BASE64_STANDARD.decode(data)?;
            combat.command(time.timestamp_millis(), command_id, &data);
            if roster.command(time.timestamp_millis(), command_id, &data) {
                println!(
                    "{} {command_id}: {} characters",
                    clock(time),
                    roster.characters.len()
                );
            }
        }
    }
    let complete = |c| roster.artifacts(c).iter().flatten().count();
    let armed = roster
        .characters
        .iter()
        .filter(|c| roster.weapon(c).is_some());
    println!("with a weapon: {}", armed.count());
    let full = roster.characters.iter().filter(|c| complete(c) == 5);
    println!("with 5 artifacts: {}", full.count());
    for id in &combat.team {
        let Some(aaru_core::combat::Kind::Avatar(avatar)) = combat.kind(*id) else {
            continue;
        };
        let Some(c) = roster.character(avatar) else {
            println!("{avatar} missing");
            continue;
        };
        println!(
            "{avatar} level {} C{} talents {:?} HP {:.0} ATK {:.0} crit {:.3}/{:.3} {:?}",
            c.level,
            c.constellations,
            c.talents,
            c.stat(2000),
            c.stat(2001),
            c.stat(20),
            c.stat(22),
            roster.sets(c)
        );
        if let Some(w) = roster.weapon(c) {
            let stats = gear::weapon(w.id).map(|k| k.stats(w.level, w.ascension));
            println!("   {w:?} {stats:?}");
        }
        for a in roster.artifacts(c).into_iter().flatten() {
            let kind = gear::artifact(a.id);
            let main = kind.and_then(|k| gear::main_stat(a.main, k.stars, a.level));
            println!(
                "   {kind:?} +{} {main:?} {:?}",
                a.level - 1,
                gear::sub_stats(&a.subs)
            );
        }
    }
    Ok(())
}
