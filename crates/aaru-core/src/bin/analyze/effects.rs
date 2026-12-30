//! Effects, and their amounts.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::account::roster::Roster;
use aaru_core::combat::{Combat, Kind};
use aaru_core::protocol;
use aaru_core::protocol::Command as Known;
use aaru_core::protocol::tree::{Message, Value};
use anyhow::Result;
use base64::prelude::*;

use super::{Line, MAX_VALUE};

/// Longest list of fields printed for one message.
const MAX_EFFECT_FIELDS: usize = 200;

/// Prints messages about effects without the player's identifiers.
#[derive(Default)]
pub(super) struct Effects {
    pub(super) combat: Combat,
    roster: Roster,
    pub(super) dir: String,
    pub(super) time: String,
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

    pub(super) fn int(&self, value: u64) -> String {
        match self.entity(value) {
            Some(entity) => entity,
            None if value <= MAX_VALUE => value.to_string(),
            // The kind of entity is in the high bits.
            None if value < 1 << 32 => format!("?{}", value >> 24),
            None => "#".to_owned(),
        }
    }

    pub(super) fn fields(&self, message: Message, prefix: &str, out: &mut Vec<String>) {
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

    pub(super) fn print(&self, what: &str, message: Message) {
        let mut fields = Vec::new();
        self.fields(message, "", &mut fields);
        fields.truncate(MAX_EFFECT_FIELDS);
        println!("{} {} {what} {}", self.time, self.dir, fields.join(" "));
    }

    pub(super) fn read(&mut self, id: u16, message: Message) {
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

pub(super) fn effects(path: &str) -> Result<()> {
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
