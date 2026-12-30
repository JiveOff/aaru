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

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::account::gear;
use aaru_core::account::roster::Roster;
use aaru_core::capture::decoder::Direction;
use aaru_core::combat::buffs::Buff;
use aaru_core::combat::{Combat, Count, Fight, Hit, Kind, Source};
use aaru_core::export::fight_file;
use aaru_core::export::gcsim;
use aaru_core::lang::Lang;
use aaru_core::map::tracker::Tracker;
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use aaru_core::protocol::proto::{Float, Varint, numbers, varints};
use aaru_core::protocol::tree::{Message, Value};
use aaru_core::protocol::{self, Command as Known};
use aaru_core::wishes::{is_character, item_id, made};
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

fn replay(path: &str) -> Result<Combat> {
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
    Ok(combat)
}

fn export(path: &str, number: &str) -> Result<()> {
    protocol::load_project()?;
    let combat = replay(path)?;
    let index = number.parse::<usize>()?.checked_sub(1);
    let fight = index.and_then(|i| combat.fights.get(i));
    let fight = fight.with_context(|| format!("{} fights", combat.fights.len()))?;
    let names = Names::load(Lang::English)?;
    let text = fight_file::export(fight, &names, false)?;
    print!("{}", text.context("no hit on an enemy")?);
    Ok(())
}

fn fights(path: &str) -> Result<()> {
    protocol::load_project()?;
    let combat = replay(path)?;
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
        if let Some(timer) = fight.timer {
            let tally = fight.tally(Count {
                timer: true,
                ..Count::default()
            });
            println!(
                "   on the stage's timer: {:.0} damage in {:.3} s = {:.0}/s, stopped: {}",
                tally.total(),
                tally.seconds(),
                tally.dps(),
                timer.stop.is_some()
            );
        }
        for share in fight.shares() {
            println!("   {share:?}");
        }
        println!("   reactions: {:?}", fight.reaction_counts());
        println!("   self-inflicted: {:.0}", fight.total_self_inflicted());
        println!(
            "   absorbed by shields: {:.0} in {} hits",
            fight.total_absorbed(),
            fight.absorbed.len()
        );
        let mut boosts: HashMap<_, usize> = HashMap::new();
        for reaction in fight
            .hits
            .iter()
            .chain(&fight.absorbed)
            .filter_map(|h| h.boost)
        {
            *boosts.entry(reaction).or_default() += 1;
        }
        println!("   hits raised by a reaction: {boosts:?}");
        println!("   HP and energy: {} changes", fight.vitals.len());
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

fn walks(path: &str) -> Result<()> {
    protocol::load_project()?;
    let combat = replay(path)?;
    let names = Names::load(Lang::English)?;
    for fight in combat.fights.iter().filter(|f| !f.casts.is_empty()) {
        println!("\n== {}", gcsim::notation(fight, &names, true));
        let casts = fight.casts.iter();
        let casts = casts.map(|c| (c.at, c.avatar, format!("{:?}", c.kind)));
        let motions = fight.motions.iter();
        let motions = motions.map(|m| (m.at, m.avatar, format!("    {:?}", m.gait)));
        let mut lines: Vec<_> = casts.chain(motions).collect();
        lines.sort_by_key(|(at, ..)| *at);
        let start = lines.first().map_or(0, |(at, ..)| *at);
        for (at, avatar, what) in lines {
            println!("{:>7} {avatar} {what}", at - start);
        }
    }
    Ok(())
}

/// Entity IDs of monsters.
const MONSTERS: std::ops::Range<u64> = 0x1000_0000..0x1100_0000;

/// What `--ends` looks at after a last hit, in milliseconds.
const AFTER_MS: i64 = 15_000;

/// Beyond this many occurrences, a command is background noise.
const MAX_NOISE: usize = 400;

/// A command, taken out of its batch.
struct Event {
    at: i64,
    /// "sent 1234", or "sent 1234/7" for a combat entry of kind 7.
    name: String,
    /// Path and value; `None` for an identifier that is not a monster.
    values: Vec<(String, Option<String>)>,
    monsters: Vec<(String, u64)>,
}

/// Splits batches and combat entries.
fn unpack(at: i64, dir: &str, id: u16, message: Message, out: &mut Vec<Event>) {
    let p = protocol::current();
    if id == p.union.command {
        for item in message.messages(p.union.item) {
            let id = item.int(p.union.id).and_then(|id| u16::try_from(id).ok());
            if let Some(id) = id.filter(|id| *id != p.union.command)
                && let Some(body) = item.message(p.union.body)
            {
                unpack(at, dir, id, body, out);
            }
        }
    } else if id == p.combat.command {
        for entry in message.messages(p.combat.entry) {
            let kind = entry.int(p.combat.kind).unwrap_or_default();
            if let Some(data) = entry.message(p.combat.data) {
                out.push(event(at, format!("{dir} {id}/{kind}"), data));
            }
        }
    } else {
        out.push(event(at, format!("{dir} {id}"), message));
    }
}

fn event(at: i64, name: String, message: Message) -> Event {
    let mut event = Event {
        at,
        name,
        values: Vec::new(),
        monsters: Vec::new(),
    };
    flatten(message, "", &mut event);
    event
}

fn flatten(message: Message, prefix: &str, out: &mut Event) {
    for (field, value) in message.fields() {
        let path = format!("{prefix}{field}");
        let mut int = |v: u64| {
            if MONSTERS.contains(&v) {
                out.monsters.push((path.clone(), v));
                let short = format!("m{}", v - MONSTERS.start);
                out.values.push((path.clone(), Some(short)));
            } else {
                let shown = (v <= MAX_VALUE).then(|| v.to_string());
                out.values.push((path.clone(), shown));
            }
        };
        match value {
            Value::Varint(v) => int(v),
            Value::Fixed32(v) if MONSTERS.contains(&u64::from(u32::from_le_bytes(v))) => {
                int(u64::from(u32::from_le_bytes(v)));
            }
            Value::Fixed32(v) => {
                let v = f32::from_le_bytes(v);
                out.values.push((path, Some(format!("{v}f"))));
            }
            Value::Fixed64(_) => {}
            Value::Bytes(bytes) => {
                // A packed list of entities can also look like a message.
                let packed = message.ints(field);
                if !packed.is_empty() && packed.iter().all(|v| MONSTERS.contains(v)) {
                    packed.into_iter().for_each(int);
                } else if let Some(inner) = Message::new(bytes) {
                    flatten(inner, &format!("{path}."), out);
                }
            }
        }
    }
}

/// Looks for what ends a fight, besides hits stopping.
#[expect(clippy::too_many_lines, reason = "older than the limit")]
fn ends(path: &str, wanted: Option<usize>) -> Result<()> {
    protocol::load_project()?;
    let mut combat = Combat::default();
    let mut tracker = Tracker::new(Zones::project(Lang::English)?);
    let mut fights: Vec<Fight> = Vec::new();
    let mut events: Vec<Event> = Vec::new();
    // When each fight was declared over; `None`: only by the next hit.
    let mut overs: Vec<Option<i64>> = Vec::new();
    let mut over = None;
    for line in BufReader::new(File::open(path)?).lines() {
        if let Ok(Line::Command {
            time,
            dir,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        {
            let data = BASE64_STANDARD.decode(data)?;
            let at = time.timestamp_millis();
            let direction = match dir.as_str() {
                "sent" => Direction::Sent,
                _ => Direction::Received,
            };
            tracker.command(direction, command_id, &data);
            combat.endgame = tracker.endgame();
            combat.command(at, command_id, &data);
            // Only the last ones are kept.
            while combat.fights.len() > 1 {
                fights.extend(combat.fights.pop_front());
                overs.push(over.take());
            }
            if combat.over() && !combat.fights.is_empty() {
                over = over.or(Some(at));
            } else {
                over = None;
            }
            if let Some(message) = Message::new(&data) {
                unpack(at, &dir, command_id, message, &mut events);
            }
        }
    }
    fights.extend(combat.fights);
    overs.push(over);
    // Hits taken only: `overs` has to follow.
    let (fights, overs): (Vec<_>, Vec<_>) = fights
        .into_iter()
        .zip(overs)
        .filter(|(fight, _)| fight.started().is_some())
        .unzip();

    let mut totals: BTreeMap<&str, usize> = BTreeMap::new();
    for e in &events {
        *totals.entry(&e.name).or_default() += 1;
    }
    let span = |f: &Fight| Some((f.started()?, f.last_at()?));
    let spans: Vec<(i64, i64)> = fights.iter().filter_map(span).collect();
    let seconds = |ms: i64| ms as f64 / 1000.0;

    if let Some(n) = wanted {
        let &(start, end) = spans.get(n).context("no such fight")?;
        for e in &events {
            if (start - 5_000..=end + AFTER_MS).contains(&e.at)
                && totals[e.name.as_str()] <= MAX_NOISE
            {
                let shown: Vec<String> = e
                    .values
                    .iter()
                    .take(MAX_FIELDS_SHOWN)
                    .map(|(path, v)| format!("{path}={}", v.as_deref().unwrap_or("(large)")))
                    .collect();
                println!(
                    "{:+.2} / {:+.2}  {}  {}",
                    seconds(e.at - start),
                    seconds(e.at - end),
                    e.name,
                    shown.join(" ")
                );
            }
        }
        return Ok(());
    }

    println!("== Fights ==");
    for (n, (fight, (start, end))) in fights.iter().zip(&spans).enumerate() {
        let alive = fight.enemies.values().filter(|e| e.hp != Some(0.0)).count();
        let next = spans
            .get(n + 1)
            .map_or(f64::NAN, |next| seconds(next.0 - end));
        let over = overs[n].map_or("by the next hit".to_owned(), |at| {
            format!("{:+.1} s", seconds(at - end))
        });
        println!(
            "{n}: {:.1} s, over {over}, {} hits, {} enemies, {alive} left alive, next fight after {next:.1} s, {:?}",
            seconds(end - start),
            fight.hits.len(),
            fight.enemies.len(),
            fight.endgame
        );
    }

    println!("\n== Commands naming an enemy ==");
    let mut naming: BTreeMap<(&str, &str), Vec<&Event>> = BTreeMap::new();
    for e in &events {
        let paths: BTreeSet<&str> = e.monsters.iter().map(|(path, _)| path.as_str()).collect();
        for path in paths {
            naming.entry((&e.name, path)).or_default().push(e);
        }
    }
    for ((name, path), found) in naming {
        // First and last mention of an enemy of the fight, around it.
        let (mut first, mut last) = (Vec::new(), Vec::new());
        for (fight, (start, end)) in fights.iter().zip(&spans) {
            let about = found.iter().filter(|e| {
                (start - AFTER_MS..=end + AFTER_MS).contains(&e.at)
                    && e.monsters
                        .iter()
                        .any(|(p, id)| p == path && fight.enemies.contains_key(id))
            });
            let times: Vec<i64> = about.map(|e| e.at).collect();
            if let (Some(a), Some(b)) = (times.first(), times.last()) {
                first.push(a - start);
                last.push(b - end);
            }
        }
        let median = |all: &mut Vec<i64>| {
            all.sort();
            all.get(all.len() / 2).map_or(f64::NAN, |ms| seconds(*ms))
        };
        println!(
            "{name} field {path}: {} of {} times, in {} fights, first {:+.2} s from the first hit, last {:+.2} s from the last hit",
            found.len(),
            totals[name],
            first.len(),
            median(&mut first),
            median(&mut last)
        );
    }

    println!("\n== Commands more frequent after a last hit ==");
    let (Some(from), Some(to)) = (events.first(), events.last()) else {
        return Ok(());
    };
    let mut after: BTreeMap<&str, (BTreeSet<usize>, usize)> = BTreeMap::new();
    for e in &events {
        let fight = spans
            .iter()
            .position(|(_, end)| (*end..=end + AFTER_MS).contains(&e.at));
        if let Some(n) = fight {
            let seen = after.entry(&e.name).or_default();
            seen.0.insert(n);
            seen.1 += 1;
        }
    }
    let share = (spans.len() as i64 * AFTER_MS) as f64 / (to.at - from.at).max(1) as f64;
    let mut rows: Vec<_> = after
        .into_iter()
        .filter(|(name, (fights, _))| totals[name] <= MAX_NOISE && fights.len() >= 2)
        .map(|(name, (fights, count))| {
            (
                fights.len(),
                count as f64 / totals[name] as f64 / share,
                name,
            )
        })
        .filter(|(_, lift, _)| *lift > 1.5)
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    for (fights, lift, name) in rows.into_iter().take(40) {
        println!(
            "{name}: after {fights} of {} fights, {lift:.1} times the usual rate, {} in all",
            spans.len(),
            totals[name]
        );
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
fn bag(path: &str) -> Result<()> {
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

fn roster(path: &str) -> Result<()> {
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

/// Longest list of fields printed for one message.
const MAX_EFFECT_FIELDS: usize = 200;

/// Prints messages about effects without the player's identifiers.
#[derive(Default)]
struct Effects {
    combat: Combat,
    roster: Roster,
    dir: String,
    time: String,
    /// Entries of the reports, by kind.
    kinds: BTreeMap<u64, usize>,
}

impl Effects {
    /// What an entity is, never its number.
    fn entity(&self, id: u64) -> Option<String> {
        // Two enemies of the same kind have to be told apart.
        let rank = |same: &dyn Fn(Kind) -> bool| {
            let entities = self.combat.entities.iter();
            entities.filter(|(e, x)| **e < id && same(x.kind)).count()
        };
        Some(match self.combat.kind(id)? {
            Kind::Avatar(avatar) => format!("avatar{avatar}"),
            Kind::Monster(m) => format!("monster{m}.{}", rank(&|k| k == Kind::Monster(m))),
            Kind::Gadget { owner } => {
                let owner = owner.filter(|owner| *owner != id);
                let owner = owner.and_then(|owner| match self.combat.kind(owner)? {
                    Kind::Avatar(avatar) => Some(format!("avatar{avatar}")),
                    Kind::Monster(monster) => Some(format!("monster{monster}")),
                    Kind::Gadget { .. } => None,
                });
                format!("gadget({})", owner.unwrap_or_default())
            }
        })
    }

    fn int(&self, value: u64) -> String {
        match self.entity(value) {
            Some(entity) => entity,
            None if value <= MAX_VALUE => value.to_string(),
            // The kind of entity is in the high bits.
            None if value < 1 << 32 => format!("?{}", value >> 24),
            None => "#".to_owned(),
        }
    }

    fn fields(&self, message: Message, prefix: &str, out: &mut Vec<String>) {
        for (field, value) in message.fields() {
            let path = format!("{prefix}{field}");
            match value {
                Value::Varint(v) => out.push(format!("{path}={}", self.int(v))),
                Value::Fixed32(v) => {
                    let float = f32::from_le_bytes(v);
                    let known = float.is_finite() && (float == 0.0 || float.abs() > 1e-6);
                    let int = u64::from(u32::from_le_bytes(v));
                    out.push(match self.entity(int) {
                        Some(entity) => format!("{path}={entity}"),
                        None if known => format!("{path}={float}f"),
                        None => format!("{path}={}", self.int(int)),
                    });
                }
                Value::Fixed64(_) => out.push(format!("{path}=(8 bytes)")),
                Value::Bytes([]) => out.push(format!("{path}={{}}")),
                Value::Bytes(bytes) => match Message::new(bytes) {
                    Some(inner) => {
                        // A name: { hash } alone.
                        let fields: Vec<_> = inner.fields().collect();
                        match fields.as_slice() {
                            [(2, Value::Varint(hash))] if *hash > MAX_VALUE => {
                                out.push(format!("{path}=hash:{hash}"));
                            }
                            [(2, Value::Fixed32(hash))] => {
                                out.push(format!("{path}=hash:{}", u32::from_le_bytes(*hash)));
                            }
                            _ => self.fields(inner, &format!("{path}."), out),
                        }
                    }
                    None => out.push(format!("{path}=({} bytes)", bytes.len())),
                },
            }
        }
    }

    fn print(&self, what: &str, message: Message) {
        let mut fields = Vec::new();
        self.fields(message, "", &mut fields);
        fields.truncate(MAX_EFFECT_FIELDS);
        println!("{} {} {what} {}", self.time, self.dir, fields.join(" "));
    }

    fn read(&mut self, id: u16, message: Message) {
        let p = protocol::current();
        match p.identify(id) {
            Some(Known::Union) => {
                for item in message.messages(p.union.item) {
                    let id = item.int(p.union.id).and_then(|id| u16::try_from(id).ok());
                    if let Some(id) = id.filter(|id| *id != p.union.command)
                        && let Some(body) = item.message(p.union.body)
                    {
                        self.read(id, body);
                    }
                }
            }
            Some(Known::Reaction) => {
                for entry in message.messages(p.reaction.entry) {
                    let kind = entry.int(p.reaction.kind).unwrap_or_default();
                    *self.kinds.entry(kind).or_default() += 1;
                    let shown = [
                        p.effect.kind,
                        p.reaction.triggered,
                        p.reaction.owned,
                        p.ability.changed_param,
                        p.ability.all_params,
                        p.ability.shared_param,
                    ];
                    if shown.contains(&kind) {
                        self.print("report", entry);
                    }
                }
            }
            Some(Known::Abilities) => {
                for entry in message.messages(p.abilities.entry) {
                    self.print("added", entry);
                }
            }
            Some(Known::Team) => {
                for member in message.messages(p.team.member) {
                    if let Some(entity) = member.message(p.team.entity) {
                        self.state("team", entity);
                    }
                }
            }
            Some(Known::Appear) => {
                for entity in message.messages(p.appear.entity) {
                    self.state("appear", entity);
                }
            }
            Some(Known::Stats) => {
                let guid = message.int(p.stats.avatar_guid);
                let mut characters = self.roster.characters.iter();
                let found = characters.find(|c| Some(c.guid) == guid);
                let avatar = found.map_or(0, |c| c.avatar);
                let stats = message.messages(p.stats.entry).filter_map(|entry| {
                    let value = entry.float(p.stats.value).unwrap_or_default();
                    Some(format!("{}={value}", entry.int(p.stats.id)?))
                });
                let stats: Vec<String> = stats.collect();
                println!(
                    "{} {} stats avatar{avatar} {}",
                    self.time,
                    self.dir,
                    stats.join(" ")
                );
            }
            Some(Known::Combat) => {
                for entry in message.messages(p.combat.entry) {
                    let result = entry
                        .message(p.combat.data)
                        .filter(|_| entry.int(p.combat.kind) == Some(p.combat.hit))
                        .and_then(|data| data.message(p.hit.result));
                    let Some(hit) = result else {
                        continue;
                    };
                    let entity = |field| hit.int(field).map(|id| self.int(id));
                    let ability = hit.message(p.hit.ability);
                    let ability = |field| ability.and_then(|a| a.int(field));
                    println!(
                        "{} {} hit {:?} -> {:?}: {:?} crit {:?} element {:?} by {:?}/{:?}/{:?}",
                        self.time,
                        self.dir,
                        entity(p.hit.attacker),
                        entity(p.hit.target),
                        hit.float(p.hit.damage),
                        hit.int(p.hit.crit),
                        hit.int(p.hit.element),
                        ability(p.hit.ability_caster).map(|id| self.int(id)),
                        ability(p.hit.ability_number),
                        ability(p.hit.ability_place),
                    );
                }
            }
            Some(Known::Cast) => self.print("cast", message),
            _ => {}
        }
    }

    /// The effects of an entity being described, and nothing else about it.
    fn state(&self, what: &str, entity: Message) {
        let p = protocol::current();
        let id = entity.int(p.entity.id).unwrap_or_default();
        if let Some(state) = entity.message(p.entity.abilities) {
            self.print(&format!("{what} {}", self.int(id)), state);
        }
    }
}

fn effects(path: &str) -> Result<()> {
    protocol::load_project()?;
    let mut effects = Effects::default();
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
        let at = time.timestamp_millis();
        effects.roster.command(at, command_id, &data);
        effects.combat.command(at, command_id, &data);
        effects.time = time.format("%H:%M:%S%.3f").to_string();
        effects.dir = dir;
        if let Some(message) = Message::new(&data) {
            effects.read(command_id, message);
        }
    }
    println!("reports by kind: {:?}", effects.kinds);
    Ok(())
}

/// The enemies that change their own resistances, when they do so, and how much the same hits
/// deal at each value: compare with the formula of the game.
fn resists(path: &str) -> Result<()> {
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
            let at = time.timestamp_millis();
            combat.command(at, command_id, &BASE64_STANDARD.decode(data)?);
        }
    }
    let names = Names::load(Lang::English)?;
    // What the game multiplies damage by.
    let passes = |resist: f32| match resist {
        r if r < 0.0 => 1.0 - r / 2.0,
        r if r < 0.75 => 1.0 - r,
        r => 1.0 / (4.0 * r + 1.0),
    };
    for fight in &combat.fights {
        let Some(start) = fight.started() else {
            continue;
        };
        let seconds = |at: i64| (at - start) as f64 / 1000.0;
        for (id, enemy) in &fight.enemies {
            let Kind::Monster(monster) = enemy.kind else {
                continue;
            };
            let own = |b: &&Buff| b.target == *id && matches!(b.source, Source::Monster(_));
            let own: Vec<&Buff> = fight.buffs.iter().filter(own).collect();
            if own.is_empty() {
                continue;
            }
            println!(
                "\n{} ({monster}), {:?}",
                names.monster(monster),
                enemy.resists
            );
            for buff in own {
                let end = buff.end.map(seconds);
                let (at, name) = (seconds(buff.at), buff.ability());
                println!("  {at:.2} to {end:?}: {name:?} {:?}", buff.stats);
            }
            let mut same: BTreeMap<String, Vec<(f32, f32)>> = BTreeMap::new();
            for hit in fight.hits.iter().filter(|h| h.target == *id) {
                let place = gear::RESISTS.iter().position(|e| *e == hit.element);
                let resist = fight.resists(*id, hit.at).zip(place).map(|(all, i)| all[i]);
                if let Some(resist) = resist {
                    let what = (hit.source, hit.ability, hit.gadget, hit.element, hit.crit);
                    let what = format!("{what:?} {:?}", hit.boost);
                    same.entry(what).or_default().push((resist, hit.damage));
                }
            }
            for (what, mut hits) in same {
                hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                let groups: Vec<&[(f32, f32)]> = hits.chunk_by(|a, b| a.0 == b.0).collect();
                if groups.len() < 2 {
                    continue;
                }
                println!("  {what}");
                for group in groups {
                    let (resist, median) = group[group.len() / 2];
                    let raw = median / passes(resist);
                    let n = group.len();
                    println!(
                        "    RES {resist:.3}: {n} hits, median {median:.0}, without RES {raw:.0}"
                    );
                }
            }
        }
    }
    Ok(())
}

/// Amounts are compared for effects whose caster is not the target: only then do the
/// packets give them.
#[expect(clippy::too_many_lines, reason = "older than the limit")]
fn buffs(path: &str) -> Result<()> {
    protocol::load_project()?;
    let mut combat = Combat::default();
    combat.compared = Some(Vec::new());
    for line in BufReader::new(File::open(path)?).lines() {
        if let Ok(Line::Command {
            time,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        {
            let at = time.timestamp_millis();
            combat.command(at, command_id, &BASE64_STANDARD.decode(data)?);
        }
    }
    let names = Names::load(Lang::English)?;
    let who = |source: Source| match source {
        Source::Avatar { avatar, .. } => names.avatar(avatar),
        Source::Monster(monster) => format!("enemy {monster}"),
        _ => "-".to_owned(),
    };
    for fight in &combat.fights {
        let Some(start) = fight.started() else {
            continue;
        };
        let team: Vec<String> = fight.team.iter().map(|a| names.avatar(*a)).collect();
        println!("\n== {} for {:.1} s", team.join(", "), fight.seconds());
        let seconds = |at: i64| (at - start) as f64 / 1000.0;
        for buff in &fight.buffs {
            // What the fight kept: the game gives the same numbers again later.
            let own = fight.own.get(&buff.target).copied().map(Kind::Avatar);
            let enemy = || fight.enemies.get(&buff.target).map(|e| e.kind);
            let target = match own.or_else(enemy) {
                Some(Kind::Avatar(avatar)) => names.avatar(avatar),
                Some(Kind::Monster(monster)) => format!("enemy {monster}"),
                _ => "?".to_owned(),
            };
            let stats = buff.stats.iter().map(|(stat, value)| match value {
                Some(value) => format!("{} {value}", stat.key()),
                None => format!("{} ?", stat.key()),
            });
            println!(
                "{:8.2} {:>8} {} -> {target}: {} ({:?}, {:?}/{}) {}",
                seconds(buff.at),
                buff.end
                    .map_or("-".to_owned(), |end| format!("{:.2}", seconds(end))),
                who(buff.source),
                buff.name(Lang::English).unwrap_or("?"),
                buff.origin(),
                buff.effect,
                buff.step,
                stats.collect::<Vec<_>>().join(", ")
            );
            if let Some(bonus) = buff.bonus {
                let used_up = fight.used_up(buff).map(seconds);
                println!("{:18}{bonus:?}, used up at {used_up:?}", "");
                // Which attacks used it, or not.
                let mut attacks: BTreeMap<String, [u32; 2]> = BTreeMap::new();
                let during = |h: &&Hit| h.owner == buff.target && buff.is_active(h.at);
                for hit in fight.hits.iter().filter(during) {
                    let what = (hit.ability, hit.gadget, hit.origin, hit.element);
                    let [given, _] = fight.hit_buffs(hit);
                    let mut given = given.iter().flat_map(|line| &line.stats);
                    let has = given.any(|(stat, _)| buff.stats.iter().any(|(s, _)| s == stat));
                    attacks.entry(format!("{what:?}")).or_default()[usize::from(!has)] += 1;
                }
                for (what, [with, without]) in attacks {
                    println!("{:20}{what}: {with} with, {without} without", "");
                }
            }
        }
        let buffed = fight
            .hits
            .iter()
            .filter(|h| fight.hit_buffs(h).iter().any(|lines| !lines.is_empty()));
        println!(
            "{} hits of {} with a buff",
            buffed.count(),
            fight.hits.len()
        );
    }
    let compared = combat.compared.unwrap_or_default();
    let [mut same, mut unknown] = [0, 0];
    let mut wrong: HashMap<String, u32> = HashMap::new();
    for (effect, step, told, computed) in &compared {
        let close = |stat, value: f32| {
            let mut told = told.iter().filter(|(s, _)| *s == stat);
            told.any(|(_, told)| told.is_some_and(|t| (t - value).abs() <= 0.001 * t.abs()))
        };
        if computed.iter().any(|(_, value)| value.is_none()) {
            unknown += 1;
        } else if told.len() == computed.len()
            && computed
                .iter()
                .all(|(s, v)| v.is_some_and(|v| close(*s, v)))
        {
            same += 1;
        } else {
            let what = format!("{effect}/{step}: {told:?}, not {computed:?}");
            *wrong.entry(what).or_default() += 1;
        }
    }
    let all = compared.len();
    println!("\nof {all} amounts, {same} are right and {unknown} could not be worked out");
    for (what, count) in wrong {
        println!("{count} x {what}");
    }
    Ok(())
}
