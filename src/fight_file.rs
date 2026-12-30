//! Export of a fight in the open `genshin-fight` format, see `docs/fight-format.md`.
//! Made to be shared: nothing in it may identify the player or their session.

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::{Local, TimeZone};
use serde::Serialize;
use serde_json::{Value, json};

use crate::buffs::{self, Only};
use crate::combat::{
    Cause, Element, EntityId, Fight, Gait, Gauge, Hit, Kind, Move, OPENING_MS, Source, Special,
    Timer,
};
use crate::endgame::Endgame;
use crate::gear;
use crate::good;
use crate::names::Names;
use crate::origins::{self, Origin};
use crate::protocol;
use crate::reactions::Reaction;

const VERSION: u32 = 1;
/// Another player's character.
const ALLY: &str = "ally";
/// The server tells the HP left this soon after a hit.
const LAST_HP_MS: i64 = 1_000;

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Event {
    Hit(Blow),
    /// What a shield took. Not a `hit`: readers add those up to get the DPS.
    Absorbed(Blow),
    Reaction {
        from: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reaction: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reaction_id: Option<u64>,
    },
    Buff {
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
        from: Option<String>,
        to: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        origin: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        origin_id: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ability_hash: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        on_field: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        hits: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stacks: Option<u32>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        on_cryo: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        only: Option<&'static str>,
        stats: Vec<Change>,
    },
    Press {
        by: String,
        action: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        skill: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        held: Option<bool>,
    },
    Move {
        by: String,
        action: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        step: Option<u8>,
    },
    Distance {
        by: String,
        meters: f64,
    },
    /// The way a character moves from now on.
    Motion {
        by: String,
        state: &'static str,
    },
    /// An element put on an enemy without a reaction.
    Application {
        from: Option<String>,
        to: String,
        element: &'static str,
    },
    /// Someone comes onto the field.
    Swap {
        to: String,
    },
    Hp(Level),
    Energy(Level),
    #[serde(rename = "special_energy")]
    SpecialEnergy(Level),
}

/// An amount and its maximum.
#[derive(Serialize)]
struct Level {
    of: String,
    value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    change: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cause: Option<&'static str>,
    /// Of a particle or an orb.
    #[serde(skip_serializing_if = "Option::is_none")]
    element: Option<&'static str>,
}

#[derive(Serialize)]
pub struct Change {
    stat: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attacks: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    elements: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
}

#[derive(Serialize)]
struct Blow {
    from: Option<String>,
    to: String,
    damage: f32,
    crit: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    element: Option<&'static str>,
    origin: Origin,
    summon: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    ability: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ability_hash: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gadget: Option<u64>,
    /// The reaction that raised the damage.
    #[serde(skip_serializing_if = "Option::is_none")]
    reaction: Option<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    on_cryo: bool,
}

#[derive(Serialize)]
struct Timed {
    t: i64,
    #[serde(flatten)]
    event: Event,
}

/// Short names of the characters and enemies, valid inside one file.
struct Refs<'a> {
    fight: &'a Fight,
    team: Vec<u64>,
    /// Enemies and their kind, in order of appearance.
    enemies: Vec<(EntityId, u64)>,
}

impl<'a> Refs<'a> {
    fn new(fight: &'a Fight) -> Self {
        Self {
            fight,
            team: fight.team.clone(),
            enemies: Vec::new(),
        }
    }

    fn avatar(&mut self, avatar: u64) -> String {
        let index = self.team.iter().position(|a| *a == avatar);
        let index = index.unwrap_or_else(|| {
            self.team.push(avatar);
            self.team.len() - 1
        });
        format!("c{}", index + 1)
    }

    fn enemy(&mut self, entity: EntityId, monster: u64) -> String {
        let enemy = (entity, monster);
        let index = self.enemies.iter().position(|e| *e == enemy);
        let index = index.unwrap_or_else(|| {
            self.enemies.push(enemy);
            self.enemies.len() - 1
        });
        format!("e{}", index + 1)
    }

    /// `None` for a target that is neither an enemy nor one of the player's
    /// characters.
    fn target(&mut self, entity: EntityId) -> Option<String> {
        if let Some(avatar) = self.fight.own.get(&entity) {
            return Some(self.avatar(*avatar));
        }
        match self.fight.enemies.get(&entity)?.kind {
            Kind::Monster(monster) => Some(self.enemy(entity, monster)),
            _ => None,
        }
    }

    /// `None` if it is not a character.
    fn character(&mut self, source: Source) -> Option<String> {
        match source {
            Source::Avatar { team: false, .. } => Some(ALLY.into()),
            Source::Avatar { avatar, .. } => Some(self.avatar(avatar)),
            _ => None,
        }
    }

    fn blow(&mut self, hit: &Hit) -> Option<Blow> {
        let to = self.target(hit.target)?;
        let from = match hit.source {
            Source::Monster(monster) => Some(self.enemy(hit.owner, monster)),
            Source::SelfInflicted => Some(to.clone()),
            source => self.character(source),
        };
        let ability = hit.ability.and_then(origins::name);
        Some(Blow {
            from,
            to,
            damage: hit.damage,
            crit: hit.crit,
            element: element(hit.element),
            origin: hit.origin,
            summon: hit.indirect,
            ability,
            ability_hash: hit.ability.filter(|_| ability.is_none()),
            gadget: hit.gadget,
            reaction: hit.boost.and_then(Reaction::key),
            on_cryo: hit.on_cryo,
        })
    }
}

/// `None` if the fight has no hit on an enemy. `names` must be in English.
#[expect(clippy::too_many_lines, reason = "older than the limit")]
pub fn export(fight: &Fight, names: &Names, with_build: bool) -> Result<Option<String>> {
    let fight = &*fight.played();
    let (Some(start), Some(end)) = (fight.started(), fight.last_at()) else {
        return Ok(None);
    };
    let mut refs = Refs::new(fight);
    let mut events = Vec::new();
    let mut add = |at: i64, event| {
        events.push(Timed {
            t: at - start,
            event,
        });
    };
    for cast in &fight.casts {
        let by = refs.avatar(cast.avatar);
        let press = |action| Event::Press {
            by: by.clone(),
            action,
            skill: cast.skill,
            // Otherwise it may be a tap, or a hold that cannot be told.
            held: cast.held.then_some(true),
        };
        let step = |action, step| Event::Move {
            by: by.clone(),
            action,
            step,
        };
        let event = match cast.kind {
            Move::Press => press("attack"),
            Move::Skill => press("skill"),
            Move::Burst => press("burst"),
            Move::Normal(n) => step("normal", Some(n)),
            Move::Charged => step("charged", None),
            Move::Plunge => step("plunge", None),
            Move::Dash => step("dash", None),
            Move::Jump => step("jump", None),
        };
        add(cast.at, event);
    }
    let mut last = None;
    for distance in fight.distances.iter().filter(|d| d.at <= end) {
        // To 10 cm: every small step would be a line otherwise.
        let decimetres = (f64::from(distance.meters) * 10.0).round();
        if last.replace((distance.avatar, decimetres)) != Some((distance.avatar, decimetres)) {
            let by = refs.avatar(distance.avatar);
            let meters = decimetres / 10.0;
            add(distance.at, Event::Distance { by, meters });
        }
    }
    for motion in fight.motions.iter().filter(|m| m.at <= end) {
        let by = refs.avatar(motion.avatar);
        let state = motion_state(motion.gait);
        add(motion.at, Event::Motion { by, state });
    }
    let hits = fight.hits.iter().chain(&fight.self_inflicted);
    for hit in hits.chain(&fight.taken) {
        if let Some(blow) = refs.blow(hit) {
            add(hit.at, Event::Hit(blow));
        }
    }
    for hit in &fight.absorbed {
        if let Some(blow) = refs.blow(hit) {
            add(hit.at, Event::Absorbed(blow));
        }
    }
    for triggered in &fight.reactions {
        let event = Event::Reaction {
            from: refs.character(triggered.source),
            to: refs.target(triggered.target),
            reaction: triggered.reaction.key(),
            reaction_id: match triggered.reaction {
                Reaction::Unknown(id) => Some(id),
                _ => None,
            },
        };
        add(triggered.at, event);
    }
    state_events(fight, &mut refs, start, end, &mut add);
    for buff in fight.buffs.iter().filter(|b| b.at <= end) {
        let Some(to) = refs.target(buff.target) else {
            continue;
        };
        let ability = buff.ability();
        let until = [buff.end, fight.used_up(buff)].into_iter().flatten().min();
        let (origin, origin_id) = buff.origin().map(origin).unzip();
        let event = Event::Buff {
            until: until.map(|at| at - start),
            from: refs.character(buff.source),
            to,
            origin,
            origin_id: origin_id.flatten(),
            ability,
            ability_hash: buff.effect.filter(|_| ability.is_none()),
            on_field: buff.bonus.and_then(|bonus| bonus.on_field),
            hits: buff.stacks().and_then(|stacks| stacks.count),
            stacks: buff.bonus.and_then(|bonus| bonus.level),
            on_cryo: buff.bonus.is_some_and(|bonus| bonus.on_cryo),
            only: buff.bonus.and_then(|bonus| bonus.only).map(Only::key),
            stats: buffs::sum(buff.stats.iter()).iter().map(change).collect(),
        };
        add(buff.at, event);
    }
    events.sort_by_key(|e| e.t);

    let team = refs.team.iter().enumerate().map(|(i, avatar)| {
        let mut member = json!({
            "ref": format!("c{}", i + 1),
            "id": avatar,
            "key": good::character(*avatar, names),
        });
        if let Some(special) = Special::of(*avatar) {
            member["special_energy"] = json!({ "name": special.key, "burst": special.needed });
        }
        member
    });
    let enemies = refs.enemies.iter().enumerate().map(|(i, (entity, id))| {
        let mut enemy = json!({ "ref": format!("e{}", i + 1), "id": id });
        if let Some(known) = fight.enemies.get(entity)
            && known.kind == Kind::Monster(*id)
        {
            if let Some(level) = known.level {
                enemy["level"] = json!(level);
            }
            if let Some(max) = known.max_hp {
                enemy["max_hp"] = json!(max);
            }
            if let Some(values) = known.resists {
                enemy["resistances"] = resistances(values);
            }
        }
        enemy
    });

    // The version the packet numbers were made for: they change with the game's.
    let (major, minor) = protocol::current().game;
    let mut head = vec![
        ("format", json!("genshin-fight")),
        ("version", json!(VERSION)),
        (
            "source",
            json!({ "app": "Aaru", "app_version": env!("CARGO_PKG_VERSION") }),
        ),
        ("game_version", json!(format!("{major}.{minor}"))),
    ];
    // The day only: the time would say when the player is online.
    if let Some(date) = Local.timestamp_millis_opt(start).single() {
        head.push(("date", json!(date.format("%Y-%m-%d").to_string())));
    }
    if let Some(mode) = fight.endgame.map(mode) {
        head.push(("mode", mode));
    }
    if let Some(timer) = fight.timer.and_then(|timer| timer_field(timer, start)) {
        head.push(("timer", timer));
    }
    head.push(("team", team.collect()));
    head.push(("enemies", enemies.collect()));
    if let Some(gear) = fight.gear.as_ref().filter(|_| with_build)
        && !gear.characters.is_empty()
    {
        head.push(("build", good::object(gear, names)));
    }

    // One event per line: easy to read, to search and to compare.
    let mut out = String::from("{\n");
    for (name, value) in head {
        out += &format!("  \"{name}\": {value},\n");
    }
    let lines: Vec<String> = events
        .iter()
        .map(|e| Ok(format!("    {}", serde_json::to_string(e)?)))
        .collect::<Result<_>>()?;
    out += &format!("  \"events\": [\n{}\n  ]\n}}\n", lines.join(",\n"));
    Ok(Some(out))
}

/// Who is on the field, HP, energy, and the elements applied.
fn state_events(
    fight: &Fight,
    refs: &mut Refs,
    start: i64,
    end: i64,
    add: &mut impl FnMut(i64, Event),
) {
    let mut last = None;
    for (at, entity) in fight
        .field
        .iter()
        .filter(|(at, id)| *at <= end && fight.fielded(*id))
    {
        // The character also appears again after a loading screen.
        if let Some(avatar) = fight.own.get(entity).copied()
            && last.replace(avatar) != Some(avatar)
        {
            let to = refs.avatar(avatar);
            // Whoever was already there may have been for hours.
            add((*at).max(start - OPENING_MS), Event::Swap { to });
        }
    }
    let round = |value: f32| (f64::from(value) * 100.0).round() / 100.0;
    // The HP left come after the last hit, which can be what killed the enemy.
    for vital in fight.vitals.iter().filter(|v| v.at <= end + LAST_HP_MS) {
        if fight.own.contains_key(&vital.entity) && !fight.fielded(vital.entity) {
            continue;
        }
        let Some(of) = refs.target(vital.entity) else {
            continue;
        };
        let cause = vital.cause.map(cause_fields);
        let level = Level {
            of,
            value: round(vital.value),
            max: vital.max.map(round),
            change: vital.change.map(round),
            cause: cause.map(|(cause, _)| cause),
            element: cause.and_then(|(_, element)| element),
        };
        let event = match vital.gauge {
            Gauge::Hp => Event::Hp(level),
            Gauge::Energy => Event::Energy(level),
            Gauge::Special => Event::SpecialEnergy(level),
        };
        add(vital.at, event);
    }
    for applied in &fight.applications {
        if let Some(to) = refs.target(applied.target)
            && let Some(element) = element(applied.element)
        {
            let from = refs.character(applied.source);
            add(applied.at, Event::Application { from, to, element });
        }
    }
}

/// The `cause` field, and the `element` of what was picked up.
fn cause_fields(cause: Cause) -> (&'static str, Option<&'static str>) {
    let name = |of: Option<Element>| Some(of.map_or("clear", |e| element(e).unwrap_or("clear")));
    match cause {
        Cause::Burst => ("burst", None),
        Cause::Talent => ("talent", None),
        Cause::Particle(of) => ("particle", name(of)),
        Cause::Orb(of) => ("orb", name(of)),
        Cause::Healing => ("healing", None),
        Cause::Drain => ("drain", None),
        Cause::Fall => ("fall", None),
        Cause::Item => ("item", None),
        Cause::Revival => ("revival", None),
        Cause::Statue => ("statue", None),
    }
}

/// The `timer` field: `None` while it runs, or if it was left without a stop.
fn timer_field(timer: Timer, start: i64) -> Option<Value> {
    let stop = timer.stop?;
    Some(json!({
        "start": timer.start - start,
        "duration": stop.elapsed,
        "last_hit": stop.last_hit - start,
    }))
}

/// A file name that says what the fight was, such as
/// `2026-12-27-HydroSlime.fight.json`.
pub fn file_name(fight: &Fight, names: &Names) -> String {
    let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
    for enemy in fight.enemies.values() {
        if let Kind::Monster(id) = enemy.kind {
            *counts.entry(id).or_default() += 1;
        }
    }
    let date = fight
        .started()
        .and_then(|at| Local.timestamp_millis_opt(at).single())
        .map(|date| date.format("%Y-%m-%d-").to_string());
    let most = counts.into_iter().max_by_key(|(_, count)| *count);
    let enemy = most.map_or("fight".into(), |(id, _)| good::key(&names.monster(id)));
    format!("{}{enemy}.fight.json", date.unwrap_or_default())
}

/// The `origin` and `origin_id` fields of a buff.
pub fn origin(origin: buffs::Origin) -> (&'static str, Option<u64>) {
    use buffs::Origin;
    match origin {
        Origin::Attack => ("attack", None),
        Origin::Skill => ("skill", None),
        Origin::Burst => ("burst", None),
        Origin::Passive => ("passive", None),
        Origin::Constellation(rank) => ("constellation", Some(rank.into())),
        Origin::Weapon(id) => ("weapon", Some(id)),
        Origin::Set(id) => ("set", Some(id)),
        Origin::Resonance => ("resonance", None),
        Origin::Reaction => ("reaction", None),
        Origin::Moonsign => ("moonsign", None),
    }
}

/// One of the `stats` of a buff.
pub fn change((stat, value): &(buffs::Stat, Option<f32>)) -> Change {
    let round = |value: f32| (f64::from(value) * 10000.0).round() / 10000.0;
    let (stat, scope) = stat.parts();
    Change {
        stat: stat.key(),
        attacks: scope.attacks().filter_map(buffs::Attack::key).collect(),
        elements: scope.elements().map(buffs::element_key).collect(),
        value: value.map(round),
    }
}

/// The `state` field of a motion.
fn motion_state(gait: Gait) -> &'static str {
    match gait {
        Gait::Still => "still",
        Gait::Walk => "walk",
        Gait::Run => "run",
        Gait::Sprint => "sprint",
        Gait::Dash => "dash",
        Gait::Jump => "jump",
        Gait::Busy => "busy",
        Gait::Other => "other",
    }
}

/// The `element` field of a hit.
pub fn element(element: Element) -> Option<&'static str> {
    match element {
        Element::Physical => Some("physical"),
        element => element.key(),
    }
}

/// The `resistances` field of an enemy.
pub fn resistances(values: [f32; 8]) -> Value {
    let named = gear::RESISTS.iter().zip(values).map(|(element, value)| {
        let value = (f64::from(value) * 1000.0).round() / 1000.0;
        (element.key().unwrap_or("physical").to_owned(), json!(value))
    });
    Value::Object(named.collect())
}

/// The `mode` field of the format.
pub fn mode(mode: Endgame) -> Value {
    match mode {
        Endgame::Abyss { floor, chamber } => {
            json!({ "type": "abyss", "floor": floor, "chamber": chamber })
        }
        Endgame::Theater => json!({ "type": "theater" }),
        Endgame::Wonderland => json!({ "type": "wonderland" }),
        Endgame::Stygian(at) => {
            let mut mode = json!({ "type": "stygian" });
            if let Some(difficulty) = at.and_then(|at| at.difficulty) {
                mode["difficulty"] = json!(difficulty);
            }
            if let Some(battle) = at.and_then(|at| at.battle) {
                mode["battle"] = json!(battle);
            }
            mode
        }
    }
}
