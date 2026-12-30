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
//! `analyze <capture.jsonl> --export <n>` prints fight `n`, from 1, in the open format
//! (`docs/fight-format.md`), without the gear.
//! `analyze <capture.jsonl> --tree <id>:<value>` shows, as a tree, the top-level
//! groups of a command that contain this value.
//! `analyze <capture.jsonl> --has <min-max>` lists the integer fields holding
//! values in this range.
//! `analyze <capture.jsonl> --wishes x` lists the messages that look like the
//! result of one or ten wishes. The right one says "read by Aaru" or, after a
//! game update, "with stardust" at the time of the wish.
//! `analyze <capture.jsonl> --bag x` counts what changes the inventory, by command.
//! `analyze <capture.jsonl> --ends all` lists the fights, and the commands that
//! name an enemy or come right after the last hit; `--ends <n>` shows what
//! surrounds fight `n`.
//! `analyze <capture.jsonl> --effects x` follows what is put on characters and enemies
//! during the fights, with the stats that change and the hits. Entities are named after
//! what they are, such as `avatar10000032`; any other large number is masked, except
//! the hashes of the effects' names.
//! `analyze <capture.jsonl> --buffs x` lists the buffs read in each fight, then compares
//! the amounts given by the packets with those worked out from the game's data.
//!
//! `analyze <capture.jsonl> --walks x` writes the rotation of each fight, then every
//! action beside the way the character moves, in milliseconds from the first one.
//!
//! Prints numbers only, never text or raw data. Except with `--full` and
//! `--has`, large numbers (identifiers) are masked.

mod account;
mod effects;
mod ends;
mod fights;
mod search;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::protocol::proto::{Float, Varint, numbers};
use anyhow::{Context, Result, bail};
use base64::prelude::*;
use chrono::{DateTime, FixedOffset};
use serde::Deserialize;

use self::account::{bag, roster, wishes};
use self::effects::effects;
use self::ends::ends;
use self::fights::{buffs, export, fights, resists, walks};
use self::search::{by_side, clock, echoes, find, floats, full, has, interval, timeline, tree};

/// Anything above is a timestamp or a player/entity identifier.
const MAX_VALUE: u64 = 1_000_000;

/// How many times a "rare" command may occur in the capture.
const MAX_RARE: usize = 8;

const MAX_FIELDS_SHOWN: usize = 14;

type Time = DateTime<FixedOffset>;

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
            "usage: analyze <capture.jsonl> <side A> <side B> | --id <id> | --wishes x | --bag x | --rare <from-to> | --find <n,n> | --floats <from-to> | --full <id> | --has <min-max> | --tree <id>:<value> | --ends <all|n> | --effects x | --buffs x | --walks x | --resists x"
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
    if a == "--bag" {
        return bag(path);
    }
    if a == "--fights" {
        return fights(path);
    }
    if a == "--walks" {
        return walks(path);
    }
    if a == "--export" {
        return export(path, b);
    }
    if a == "--ends" {
        return ends(path, b.parse().ok());
    }
    if a == "--effects" {
        return effects(path);
    }
    if a == "--resists" {
        return resists(path);
    }
    if a == "--buffs" {
        return buffs(path);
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
