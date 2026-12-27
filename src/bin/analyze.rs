//! Looks for the zone packet in a capture:
//! `analyze <capture.jsonl> <side A> <side B>`, the sides being the labels of
//! the markers set after each border crossing.
//!
//! `analyze <capture.jsonl> --id <command_id>` lists one command over time.
//! `analyze <capture.jsonl> --rare <HH:MM:SS-HH:MM:SS>` lists the infrequent
//! commands of a time range.
//! `analyze <capture.jsonl> --find <n,n,...>` finds where numbers read on
//! screen appear, such as damage.
//! `analyze <capture.jsonl> --floats <HH:MM:SS-HH:MM:SS>` lists the infrequent
//! decimal fields of a time range, with their values.
//! `analyze <capture.jsonl> --full <id>` prints every number of a command.
//! `analyze <capture.jsonl> --fights x` replays the fights and checks them against HP.
//! `analyze <capture.jsonl> --tree <id>:<value>` shows, as a tree, the top-level
//! groups of a command that contain this value.
//! `analyze <capture.jsonl> --has <min-max>` lists the integer fields holding
//! values in this range.
//! `analyze <capture.jsonl> --wishes x` lists the messages that look like the
//! result of one or ten wishes. The right one says "with stardust" and comes at
//! the time of the wish.
//!
//! Prints numbers only, never text or raw data. Except with `--full` and
//! `--has`, large numbers (identifiers) are masked.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::combat::Combat;
use aaru_core::gear;
use aaru_core::proto::{Float, Varint, numbers, varints};
use aaru_core::protocol;
use aaru_core::tree::{Message, Value};
use aaru_core::wishes::is_character;
use anyhow::{Context, Result, bail};
use base64::prelude::*;
use chrono::{DateTime, FixedOffset, TimeDelta};
use serde::Deserialize;

type Time = DateTime<FixedOffset>;

/// (ID sent, ID received) -> times and shared integers.
type Pairs<'a> = BTreeMap<(u16, u16), Vec<(Time, &'a Vec<u64>)>>;

/// Anything above is a timestamp or a player/entity identifier.
const MAX_VALUE: u64 = 1_000_000;

/// How many times a "rare" command may occur in the capture.
const MAX_RARE: usize = 8;

const MAX_FIELDS_SHOWN: usize = 14;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Line {
    Command {
        time: Time,
        dir: String,
        command_id: u16,
        size: usize,
        data: String,
    },
    Marker {
        time: Time,
        label: String,
    },
    #[serde(other)]
    Other,
}

struct Command {
    time: Time,
    dir: String,
    id: u16,
    size: usize,
    fields: Vec<Varint>,
    floats: Vec<Float>,
}

struct Marker {
    time: Time,
    label: String,
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, a, b] = args.as_slice() else {
        bail!(
            "usage: analyze <capture.jsonl> <side A> <side B> | --id <id> | --wishes x | --rare <from-to> | --find <n,n> | --floats <from-to> | --full <id> | --has <min-max> | --tree <id>:<value>"
        );
    };
    if a == "--tree" {
        let (id, value) = b.split_once(':').context("expected id:value")?;
        return tree(path, id.parse()?, value.parse()?);
    }
    if a == "--wishes" {
        return wishes(path);
    }
    if a == "--roster" {
        return roster(path);
    }
    if a == "--fights" {
        return fights(path);
    }
    let (commands, markers) = load(path)?;
    if a == "--id" {
        let id: u16 = b.parse()?;
        timeline(&markers, commands.iter().filter(|c| c.id == id));
    } else if a == "--find" {
        let targets: Vec<u64> = b
            .split(',')
            .map(|n| n.trim().parse().context("expected numbers: 1234,567"))
            .collect::<Result<_>>()?;
        find(&commands, &targets);
    } else if a == "--full" {
        let id: u16 = b.parse()?;
        commands.iter().filter(|c| c.id == id).for_each(full);
    } else if a == "--has" {
        let (min, max) = interval(b)?;
        has(&commands, min.parse()?, max.parse()?);
    } else if a == "--floats" {
        let (from, to) = interval(b)?;
        floats(&commands, from, to);
    } else if a == "--rare" {
        let (from, to) = interval(b)?;
        let mut totals: BTreeMap<u16, usize> = BTreeMap::new();
        for c in &commands {
            *totals.entry(c.id).or_default() += 1;
        }
        let inside = |c: &&Command| {
            let time = clock(c.time);
            time.as_str() >= from && time.as_str() <= to && totals[&c.id] <= MAX_RARE
        };
        timeline(&markers, commands.iter().filter(inside));
    } else {
        by_side(&commands, &markers, a, b)?;
        echoes(&commands, &markers);
    }
    Ok(())
}

fn load(path: &str) -> Result<(Vec<Command>, Vec<Marker>)> {
    let (mut commands, mut markers) = (Vec::new(), Vec::new());
    let file = File::open(path).with_context(|| path.to_owned())?;
    for line in BufReader::new(file).lines() {
        // The last line may be incomplete if `record` is still running.
        let Ok(line) = serde_json::from_str(&line?) else {
            continue;
        };
        match line {
            Line::Command {
                time,
                dir,
                command_id,
                size,
                data,
            } => {
                let found = numbers(&BASE64_STANDARD.decode(data)?).unwrap_or_default();
                commands.push(Command {
                    time,
                    dir,
                    id: command_id,
                    size,
                    fields: found.varints,
                    floats: found.floats,
                });
            }
            Line::Marker { time, label } => markers.push(Marker { time, label }),
            Line::Other => {}
        }
    }
    Ok((commands, markers))
}

/// Fields whose last value before each marker depends on the side.
fn by_side(commands: &[Command], markers: &[Marker], a: &str, b: &str) -> Result<()> {
    let crossings: Vec<usize> = (0..markers.len())
        .filter(|&i| markers[i].label == a || markers[i].label == b)
        .collect();
    if crossings.len() < 4 {
        bail!("fewer than 4 \"{a}\" / \"{b}\" markers");
    }

    type Key = (u16, String, Vec<u32>);
    let mut series: BTreeMap<Key, Vec<(Time, u64)>> = BTreeMap::new();
    let mut totals: BTreeMap<(u16, String), usize> = BTreeMap::new();
    for c in commands {
        *totals.entry((c.id, c.dir.clone())).or_default() += 1;
        for f in &c.fields {
            series
                .entry((c.id, c.dir.clone(), f.path.clone()))
                .or_default()
                .push((c.time, f.value));
        }
    }

    println!("== Fields that follow the side ({a} / {b}) ==");
    let mut found = Vec::new();
    for ((id, dir, path), values) in &series {
        // Last value seen between the previous marker and this one.
        let seen: Option<Vec<(bool, u64)>> = crossings
            .iter()
            .map(|&i| {
                let from = i.checked_sub(1).map(|p| markers[p].time);
                let last = values
                    .iter()
                    .rev()
                    .find(|(t, _)| *t <= markers[i].time && from.is_none_or(|f| *t > f))?;
                Some((markers[i].label == a, last.1))
            })
            .collect();
        let Some(seen) = seen else { continue };
        let of = |side| seen.iter().filter(move |s| s.0 == side).map(|s| s.1);
        let (Some(va), Some(vb)) = (of(true).next(), of(false).next()) else {
            continue;
        };
        if va != vb
            && va.max(vb) <= MAX_VALUE
            && of(true).all(|v| v == va)
            && of(false).all(|v| v == vb)
        {
            found.push((totals[&(*id, dir.clone())], *id, dir, path, va, vb));
        }
    }
    found.sort();
    for (total, id, dir, path, va, vb) in found {
        println!("id {id} {dir} field {path:?}: {a}={va} {b}={vb} ({total} messages in all)");
    }
    Ok(())
}

/// Small messages with different IDs, in opposite directions, carrying the same integers.
fn echoes(commands: &[Command], markers: &[Marker]) {
    let small: Vec<(&Command, Vec<u64>)> = commands
        .iter()
        .filter(|c| c.size <= 16)
        .filter_map(|c| {
            let mut values: Vec<u64> = c.fields.iter().map(|f| f.value).collect();
            values.sort();
            (values.len() >= 2 && values.iter().all(|v| *v <= MAX_VALUE)).then_some((c, values))
        })
        .collect();

    let mut pairs = Pairs::new();
    for (i, (req, values)) in small.iter().enumerate() {
        if req.dir != "sent" {
            continue;
        }
        let rsp = small[i + 1..]
            .iter()
            .take_while(|(c, _)| c.time - req.time <= TimeDelta::seconds(1))
            .find(|(c, v)| c.dir == "received" && c.id != req.id && v == values);
        if let Some((rsp, _)) = rsp {
            let seen = pairs.entry((req.id, rsp.id)).or_default();
            seen.push((req.time, values));
        }
    }

    println!("\n== Req/Rsp pairs carrying the same integers ==");
    for ((req, rsp), seen) in pairs {
        println!("id {req} -> {rsp}: {} times", seen.len());
        for (time, values) in seen.iter().take(25) {
            println!(
                "    {} {values:?}  {}",
                clock(*time),
                context(markers, *time)
            );
        }
    }
}

fn interval(text: &str) -> Result<(&str, &str)> {
    text.split_once('-').context("expected a range: from-to")
}

fn fights(path: &str) -> Result<()> {
    protocol::load_project()?;
    let mut combat = Combat::default();
    for line in BufReader::new(File::open(path)?).lines() {
        if let Ok(Line::Command {
            time,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        {
            combat.command(
                time.timestamp_millis(),
                command_id,
                &BASE64_STANDARD.decode(data)?,
            );
        }
    }
    for id in &combat.team {
        println!("team: {id} {:?}", combat.kind(*id));
    }
    for fight in &combat.fights {
        println!(
            "\n== {} hits, {:.0} damage in {:.1} s = {:.0}/s, {:.0} taken",
            fight.hits.len(),
            fight.total(),
            fight.seconds(),
            fight.dps(),
            fight.total_taken()
        );
        for share in fight.shares() {
            println!("   {share:?}");
        }
        println!("   self-inflicted: {:.0}", fight.total_self_inflicted());
        for h in &fight.hits {
            println!(
                "   {:?} {}{} -> {}: {:.0}{} {:?} {:?}",
                h.source,
                h.attacker,
                if h.indirect { " (indirect)" } else { "" },
                h.target,
                h.damage,
                if h.crit { " crit" } else { "" },
                h.element,
                h.origin
            );
        }
        for id in fight.targets() {
            println!("   target {id}: {:?}", fight.enemies.get(&id));
        }
    }
    Ok(())
}

fn tree(path: &str, id: u16, wanted: u64) -> Result<()> {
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
        if command_id != id {
            continue;
        }
        let data = BASE64_STANDARD.decode(data)?;
        let Some(message) = Message::new(&data) else {
            continue;
        };
        for (field, value) in message.fields() {
            let Value::Bytes(bytes) = value else { continue };
            if varints(bytes).is_some_and(|v| v.iter().any(|v| v.value == wanted)) {
                println!("{} {}", clock(time), render(field, value));
            }
        }
    }
    Ok(())
}

fn render(field: u32, value: Value) -> String {
    match value {
        Value::Varint(v) => format!("{field}={v}"),
        Value::Fixed32(v) => format!("{field}={}f", f32::from_le_bytes(v)),
        Value::Fixed64(v) => format!("{field}={}d", f64::from_le_bytes(v)),
        Value::Bytes([]) => format!("{field}={{}}"),
        Value::Bytes(b) => match Message::new(b) {
            Some(m) => {
                let inner: Vec<String> = m.fields().map(|(f, v)| render(f, v)).collect();
                format!("{field}={{{}}}", inner.join(" "))
            }
            None => format!("{field}=({} bytes)", b.len()),
        },
    }
}

fn full(c: &Command) {
    let varints = c.fields.iter().map(|f| (&f.path, f.value.to_string()));
    let floats = c.floats.iter().map(|f| (&f.path, format!("{}f", f.value)));
    let mut all: Vec<_> = varints.chain(floats).collect();
    all.sort_by_key(|(path, _)| *path);
    let shown: Vec<String> = all
        .iter()
        .map(|(p, v)| format!("{}={v}", dotted(p)))
        .collect();
    println!(
        "{} {} {} B  {}",
        clock(c.time),
        c.dir,
        c.size,
        shown.join(" ")
    );
}

fn has(commands: &[Command], min: u64, max: u64) {
    type Key<'a> = (u16, &'a str, &'a [u32]);
    let mut fields: BTreeMap<Key, (usize, BTreeSet<u64>)> = BTreeMap::new();
    for c in commands {
        for f in c.fields.iter().filter(|f| (min..=max).contains(&f.value)) {
            let entry = fields.entry((c.id, &c.dir, &f.path)).or_default();
            entry.0 += 1;
            entry.1.insert(f.value);
        }
    }
    for ((id, dir, path), (count, values)) in fields {
        let shown: Vec<_> = values.iter().take(12).collect();
        println!(
            "id {id} {dir} field {}: {count} times {shown:?}",
            dotted(path)
        );
    }
}

fn dotted(path: &[u32]) -> String {
    let parts: Vec<String> = path.iter().map(u32::to_string).collect();
    parts.join(".")
}

/// Decimal fields that change a few times: neither positions nor constants.
fn floats(commands: &[Command], from: &str, to: &str) {
    const MAX_VALUES: usize = 60;
    type Key<'a> = (u16, &'a str, &'a [u32]);
    let mut fields: BTreeMap<Key, Vec<(String, f32)>> = BTreeMap::new();
    for c in commands {
        let time = clock(c.time);
        if time.as_str() < from || time.as_str() > to {
            continue;
        }
        for f in &c.floats {
            let key = (c.id, c.dir.as_str(), f.path.as_slice());
            fields.entry(key).or_default().push((time.clone(), f.value));
        }
    }
    for ((id, dir, path), values) in fields {
        let distinct: BTreeSet<u32> = values.iter().map(|(_, v)| v.to_bits()).collect();
        let plausible = values
            .iter()
            .filter(|(_, v)| (10.0..1e8).contains(v))
            .count();
        if values.len() > MAX_VALUES || distinct.len() < 3 || plausible * 2 < values.len() {
            continue;
        }
        let shown: Vec<String> = values
            .iter()
            .map(|(t, v)| format!("{}={v}", &t[6..]))
            .collect();
        println!("id {id} {dir} field {path:?}: {}", shown.join(" "));
    }
}

/// Fields where the wanted numbers appear, most promising first.
fn find(commands: &[Command], targets: &[u64]) {
    type Key<'a> = (u16, &'a str, &'static str, &'a [u32]);
    let mut fields: BTreeMap<Key, (BTreeSet<u64>, usize)> = BTreeMap::new();
    for c in commands {
        let varints = c.fields.iter().map(|f| ("entier", &f.path, f.value as f64));
        let floats = c.floats.iter();
        let floats = floats.map(|f| ("flottant", &f.path, f64::from(f.value)));
        for (kind, path, value) in varints.chain(floats) {
            let entry = fields.entry((c.id, &c.dir, kind, path)).or_default();
            entry.1 += 1;
            // The game shows an integer: accept both rounding and truncation.
            let hit = |t: &&u64| value.round() == **t as f64 || value.floor() == **t as f64;
            entry.0.extend(targets.iter().filter(hit));
        }
    }
    let mut found: Vec<_> = fields
        .iter()
        .filter(|(_, (hits, _))| !hits.is_empty())
        .collect();
    found.sort_by_key(|(_, (hits, total))| (Reverse(hits.len()), *total));
    for ((id, dir, kind, path), (hits, total)) in found.into_iter().take(20) {
        println!(
            "id {id} {dir} field {path:?} ({kind}): {}/{} found {hits:?} ({total} values in all)",
            hits.len(),
            targets.len()
        );
    }
}

fn timeline<'a>(markers: &[Marker], commands: impl Iterator<Item = &'a Command>) {
    for c in commands {
        let fields: Vec<String> = c
            .fields
            .iter()
            .take(MAX_FIELDS_SHOWN)
            .map(|f| match f.value {
                v if v <= MAX_VALUE => format!("{:?}={v}", f.path),
                _ => format!("{:?}=(large)", f.path),
            })
            .collect();
        println!(
            "{} {} id {} {} B  {}  {}",
            clock(c.time),
            c.dir,
            c.id,
            c.size,
            fields.join(" "),
            context(markers, c.time)
        );
    }
}

fn clock(time: Time) -> String {
    time.format("%H:%M:%S%.3f").to_string()
}

/// Markers are set after the action, so show the next one.
fn context(markers: &[Marker], time: Time) -> String {
    match markers.iter().find(|m| m.time >= time) {
        Some(m) => {
            let delay = (m.time - time).num_seconds();
            format!("{delay} s before \"{}\"", m.label)
        }
        None => "after the last marker".to_owned(),
    }
}

/// Checks how characters are read: numbers, and the current team.
/// Repeated groups, each with a character or weapon, one or ten in all.
fn wishes(path: &str) -> Result<()> {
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
                .filter_map(|values| values.iter().copied().find(|v| drawable(*v)))
                .collect();
            if items.len() != groups.len() || ![1, 10].contains(&items.len()) {
                continue;
            }
            let extra = groups
                .iter()
                .all(|values| values.iter().any(|v| EXTRA.contains(v)));
            let note = if extra { ", with stardust" } else { "" };
            println!(
                "{} {dir} id {command_id} field {field}: {items:?}{note}",
                clock(time)
            );
        }
    }
    Ok(())
}

fn roster(path: &str) -> Result<()> {
    use aaru_core::roster::Roster;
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
