//! Cherche le paquet de zone dans une capture :
//! `analyze <capture.jsonl> <côté A> <côté B>`, les côtés étant les textes des
//! marqueurs posés après chaque passage de frontière.
//!
//! `analyze <capture.jsonl> --id <command_id>` liste une commande dans le temps.
//! `analyze <capture.jsonl> --rare <HH:MM:SS-HH:MM:SS>` liste les commandes peu
//! fréquentes d'un intervalle.
//!
//! N'affiche que des ID de commandes et de petits entiers, jamais les données.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};

use anyhow::{Context, Result, bail};
use base64::prelude::*;
use chrono::{DateTime, FixedOffset, TimeDelta};
use rust_rp::proto::{Varint, varints};
use serde::Deserialize;

type Time = DateTime<FixedOffset>;

/// (ID envoyé, ID reçu) -> moments et entiers communs.
type Pairs<'a> = BTreeMap<(u16, u16), Vec<(Time, &'a Vec<u64>)>>;

/// Au-delà, c'est un horodatage ou un identifiant de joueur/d'entité.
const MAX_VALUE: u64 = 1_000_000;

/// Nombre maximal d'occurrences d'une commande « rare » dans la capture.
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
}

struct Marker {
    time: Time,
    label: String,
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, a, b] = args.as_slice() else {
        bail!("usage : analyze <capture.jsonl> <côté A> <côté B> | --id <id> | --rare <de-à>");
    };
    let (commands, markers) = load(path)?;
    if a == "--id" {
        let id: u16 = b.parse()?;
        timeline(&markers, commands.iter().filter(|c| c.id == id));
    } else if a == "--rare" {
        let (from, to) = b.split_once('-').context("intervalle attendu : de-à")?;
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
        // La dernière ligne peut être incomplète si `record` tourne encore.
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
            } => commands.push(Command {
                time,
                dir,
                id: command_id,
                size,
                fields: varints(&BASE64_STANDARD.decode(data)?).unwrap_or_default(),
            }),
            Line::Marker { time, label } => markers.push(Marker { time, label }),
            Line::Other => {}
        }
    }
    Ok((commands, markers))
}

/// Champs dont la dernière valeur avant chaque marqueur dépend du côté.
fn by_side(commands: &[Command], markers: &[Marker], a: &str, b: &str) -> Result<()> {
    let crossings: Vec<usize> = (0..markers.len())
        .filter(|&i| markers[i].label == a || markers[i].label == b)
        .collect();
    if crossings.len() < 4 {
        bail!("moins de 4 marqueurs « {a} » / « {b} »");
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

    println!("== Champs qui suivent le côté ({a} / {b}) ==");
    let mut found = Vec::new();
    for ((id, dir, path), values) in &series {
        // Dernière valeur vue entre le marqueur précédent et celui-ci.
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
        println!("id {id} {dir} champ {path:?} : {a}={va} {b}={vb} ({total} messages en tout)");
    }
    Ok(())
}

/// Petits messages d'ID différents, en sens opposés, portant les mêmes entiers.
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

    println!("\n== Paires Req/Rsp portant les mêmes entiers ==");
    for ((req, rsp), seen) in pairs {
        println!("id {req} -> {rsp} : {} fois", seen.len());
        for (time, values) in seen.iter().take(25) {
            println!(
                "    {} {values:?}  {}",
                clock(*time),
                context(markers, *time)
            );
        }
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
                _ => format!("{:?}=(grand)", f.path),
            })
            .collect();
        println!(
            "{} {} id {} {} o  {}  {}",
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

/// Les marqueurs sont posés après l'action : on montre le suivant.
fn context(markers: &[Marker], time: Time) -> String {
    match markers.iter().find(|m| m.time >= time) {
        Some(m) => {
            let delay = (m.time - time).num_seconds();
            format!("{delay} s avant « {} »", m.label)
        }
        None => "après le dernier marqueur".to_owned(),
    }
}
