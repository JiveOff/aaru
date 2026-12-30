//! What follows the end of a fight.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::capture::decoder::Direction;
use aaru_core::combat::{Combat, Fight};
use aaru_core::lang::Lang;
use aaru_core::map::tracker::Tracker;
use aaru_core::map::zones::Zones;
use aaru_core::protocol;
use aaru_core::protocol::tree::{Message, Value};
use anyhow::{Context, Result};
use base64::prelude::*;

use super::{Line, MAX_FIELDS_SHOWN, MAX_VALUE};

const MONSTERS: std::ops::Range<u64> = 0x1000_0000..0x1100_0000;

/// What `--ends` looks at after a last hit, in milliseconds.
const AFTER_MS: i64 = 15_000;

/// Beyond this many occurrences, a command is background noise.
const MAX_NOISE: usize = 400;

pub(super) struct Event {
    pub(super) at: i64,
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

pub(super) fn flatten(message: Message, prefix: &str, out: &mut Event) {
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

/// The fights of a capture, and everything the game said meanwhile.
struct Session {
    fights: Vec<Fight>,
    /// When each fight was declared over; `None`: only by the next hit.
    overs: Vec<Option<i64>>,
    /// First and last hit of each fight.
    spans: Vec<(i64, i64)>,
    events: Vec<Event>,
    /// How many times each command came, by `Event::name`.
    totals: BTreeMap<String, usize>,
}

fn seconds(ms: i64) -> f64 {
    ms as f64 / 1000.0
}

pub(super) fn ends(path: &str, wanted: Option<usize>) -> Result<()> {
    protocol::load_project()?;
    let session = Session::read(path)?;
    if let Some(n) = wanted {
        return session.print_around(n);
    }
    session.print_fights();
    session.print_naming();
    session.print_after();
    Ok(())
}

impl Session {
    fn read(path: &str) -> Result<Self> {
        let mut combat = Combat::default();
        let mut tracker = Tracker::new(Zones::project(Lang::English)?);
        let mut fights: Vec<Fight> = Vec::new();
        let mut events: Vec<Event> = Vec::new();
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
        let mut totals: BTreeMap<String, usize> = BTreeMap::new();
        for e in &events {
            *totals.entry(e.name.clone()).or_default() += 1;
        }
        let span = |f: &Fight| Some((f.started()?, f.last_at()?));
        let spans = fights.iter().filter_map(span).collect();
        Ok(Self {
            fights,
            overs,
            spans,
            events,
            totals,
        })
    }

    fn print_around(&self, n: usize) -> Result<()> {
        let &(start, end) = self.spans.get(n).context("no such fight")?;
        for e in &self.events {
            if (start - 5_000..=end + AFTER_MS).contains(&e.at)
                && self.totals[e.name.as_str()] <= MAX_NOISE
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
        Ok(())
    }

    fn print_fights(&self) {
        println!("== Fights ==");
        for (n, (fight, (start, end))) in self.fights.iter().zip(&self.spans).enumerate() {
            let alive = fight.enemies.values().filter(|e| e.hp != Some(0.0)).count();
            let next = self
                .spans
                .get(n + 1)
                .map_or(f64::NAN, |next| seconds(next.0 - end));
            let over = self.overs[n].map_or("by the next hit".to_owned(), |at| {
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
    }

    fn print_naming(&self) {
        println!("\n== Commands naming an enemy ==");
        let mut naming: BTreeMap<(&str, &str), Vec<&Event>> = BTreeMap::new();
        for e in &self.events {
            let paths: BTreeSet<&str> = e.monsters.iter().map(|(path, _)| path.as_str()).collect();
            for path in paths {
                naming.entry((&e.name, path)).or_default().push(e);
            }
        }
        for ((name, path), found) in naming {
            // First and last mention of an enemy of the fight, around it.
            let (mut first, mut last) = (Vec::new(), Vec::new());
            for (fight, (start, end)) in self.fights.iter().zip(&self.spans) {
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
                self.totals[name],
                first.len(),
                median(&mut first),
                median(&mut last)
            );
        }
    }

    fn print_after(&self) {
        println!("\n== Commands more frequent after a last hit ==");
        let (Some(from), Some(to)) = (self.events.first(), self.events.last()) else {
            return;
        };
        let mut after: BTreeMap<&str, (BTreeSet<usize>, usize)> = BTreeMap::new();
        for e in &self.events {
            let fight = self
                .spans
                .iter()
                .position(|(_, end)| (*end..=end + AFTER_MS).contains(&e.at));
            if let Some(n) = fight {
                let seen = after.entry(&e.name).or_default();
                seen.0.insert(n);
                seen.1 += 1;
            }
        }
        let share = (self.spans.len() as i64 * AFTER_MS) as f64 / (to.at - from.at).max(1) as f64;
        let mut rows: Vec<_> = after
            .into_iter()
            .filter(|(name, (fights, _))| self.totals[*name] <= MAX_NOISE && fights.len() >= 2)
            .map(|(name, (fights, count))| {
                (
                    fights.len(),
                    count as f64 / self.totals[name] as f64 / share,
                    name,
                )
            })
            .filter(|(_, lift, _)| *lift > 1.5)
            .collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        for (fights, lift, name) in rows.into_iter().take(40) {
            println!(
                "{name}: after {fights} of {} fights, {lift:.1} times the usual rate, {} in all",
                self.spans.len(),
                self.totals[name]
            );
        }
    }
}
