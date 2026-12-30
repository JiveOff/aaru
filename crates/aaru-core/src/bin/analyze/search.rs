//! Looking for a number, or for the command that carries it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::protocol::proto::varints;
use aaru_core::protocol::tree::{Message, Value};
use anyhow::{Context, Result, bail};
use base64::prelude::*;
use chrono::TimeDelta;

use super::{Command, Line, MAX_FIELDS_SHOWN, MAX_VALUE, Marker, Time};

/// (ID sent, ID received) -> times and shared integers.
pub(super) type Pairs<'a> = BTreeMap<(u16, u16), Vec<(Time, &'a Vec<u64>)>>;

/// Fields whose last value before each marker depends on the side.
pub(super) fn by_side(commands: &[Command], markers: &[Marker], a: &str, b: &str) -> Result<()> {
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
pub(super) fn echoes(commands: &[Command], markers: &[Marker]) {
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

pub(super) fn interval(text: &str) -> Result<(&str, &str)> {
    text.split_once('-').context("expected a range: from-to")
}

pub(super) fn tree(path: &str, id: u16, wanted: u64) -> Result<()> {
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

pub(super) fn full(c: &Command) {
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

pub(super) fn has(commands: &[Command], min: u64, max: u64) {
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
pub(super) fn floats(commands: &[Command], from: &str, to: &str) {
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
pub(super) fn find(commands: &[Command], targets: &[u64]) {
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

pub(super) fn timeline<'a>(markers: &[Marker], commands: impl Iterator<Item = &'a Command>) {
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

pub(super) fn clock(time: Time) -> String {
    time.format("%H:%M:%S%.3f").to_string()
}

/// Markers are set after the action, so show the next one.
pub(super) fn context(markers: &[Marker], time: Time) -> String {
    match markers.iter().find(|m| m.time >= time) {
        Some(m) => {
            let delay = (m.time - time).num_seconds();
            format!("{delay} s before \"{}\"", m.label)
        }
        None => "after the last marker".to_owned(),
    }
}
