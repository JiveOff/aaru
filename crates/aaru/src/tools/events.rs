//! What has just happened, told once: a hit, a wish, an achievement.
//!
//! Aaru keeps states, not events. These are the differences from one look to the next.

#[cfg(test)]
pub mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use aaru_core::account::achievements::{Achievement, TABLE, Texts};
use aaru_core::account::exploration::{AREAS, Area};
use aaru_core::account::{materials, roster};
use aaru_core::combat::buffs::{Buff, Only};
use aaru_core::combat::reactions::Reaction;
use aaru_core::combat::{Applied, Cast, EntityId, Fight, Hit, Kind, Source, Triggered};
use aaru_core::export::{fight_file, good};
use aaru_core::lang::Lang;
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use aaru_core::wishes;
use aaru_core::wishes::Banner;
use aaru_core::wishes::banners::Luck;
use anyhow::Result;
use serde_json::{Value, json};

use super::character;
use super::gear::{self, Worn};
use crate::engine::Model;
use crate::view::ENGLISH_NAMES;

/// While the game sends everything at login, a difference with the last session is
/// not something that has just happened.
const LOGIN: Duration = Duration::from_secs(10);

/// The game takes some effects off and puts them back at once: an end is only told
/// after this many milliseconds.
const SURE_END: i64 = 400;

pub type Event = (&'static str, Value);

/// Names that the model does not hold.
pub struct Words {
    pub lang: Lang,
    achievements: Texts,
    zones: Zones,
}

impl Words {
    pub fn load(lang: Lang) -> Result<Self> {
        Ok(Self {
            lang,
            achievements: Texts::load(lang)?,
            zones: Zones::project(lang)?,
        })
    }

    /// Those of this language, loaded again if it has changed.
    pub fn of(lang: Lang, kept: &mut Option<Self>) -> Option<&Self> {
        if kept.as_ref().is_none_or(|words| words.lang != lang) {
            *kept = Self::load(lang).ok();
        }
        kept.as_ref()
    }
}

/// The number of each enemy in a fight, from 1: there may be several of a kind.
#[derive(Default)]
pub struct Numbers(HashMap<EntityId, usize>);

impl Numbers {
    pub fn of(&mut self, enemy: EntityId) -> usize {
        let next = self.0.len() + 1;
        *self.0.entry(enemy).or_insert(next)
    }
}

/// Something of a fight already told, and its number in that fight.
type Told<T> = Vec<(u64, T)>;

#[derive(Default)]
pub struct Follower {
    started: Option<i64>,
    pub numbers: Numbers,
    count: u64,
    hits: Told<Hit>,
    absorbed: Told<Hit>,
    actions: Told<Cast>,
    reactions: Told<Triggered>,
    applications: Told<Applied>,
    buffs: Told<Buff>,
    pub waiting: bool,
}

impl Follower {
    /// What is new since the last call, in the order it happened. `now`: Unix
    /// milliseconds.
    pub fn look<'a>(
        &mut self,
        fights: impl DoubleEndedIterator<Item = &'a Fight> + Clone,
        words: (&Names, Lang),
        now: i64,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let Some(current) = fights.clone().next_back().filter(|f| f.started().is_some()) else {
            return events;
        };
        if self.started != current.started() {
            // The end of the previous one, if another started right away.
            let mut others = fights.rev().skip(1);
            if let Some(previous) = others.find(|f| f.started() == self.started) {
                self.follow(previous, words, i64::MAX, &mut events);
            }
            *self = Self {
                started: current.started(),
                ..Self::default()
            };
        }
        self.follow(current, words, now, &mut events);
        events
    }

    fn follow(
        &mut self,
        fight: &Fight,
        (names, lang): (&Names, Lang),
        now: i64,
        events: &mut Vec<Event>,
    ) {
        let Some(started) = fight.started() else {
            return;
        };
        let numbers = &mut self.numbers;
        for enemy in fight.enemies.keys() {
            numbers.of(*enemy);
        }
        let mut new: Vec<(i64, Event)> = Vec::new();
        let mut add = |at: i64, kind, change: (u64, bool), what: Value| {
            let (id, cancelled) = change;
            let mut event = json!({
                "type": kind,
                "fight": started,
                "id": id,
                "t": at - started,
                "cancelled": cancelled,
            });
            if let (Some(event), Value::Object(what)) = (event.as_object_mut(), what) {
                event.extend(what);
            }
            new.push((at, (kind, event)));
        };
        let current;
        (current, self.waiting) = settled_buffs(fight, now);
        let same = |a: &Buff, b: &Buff| {
            let key = |buff: &Buff| (buff.at, buff.target, buff.effect, buff.step);
            key(a) == key(b) && a.bonus == b.bonus
        };
        for (change, buff) in changes(&mut self.buffs, &current, &mut self.count, same) {
            let mut event = given(fight, &buff, numbers, names, lang);
            event["until"] = json!(buff.end.map(|end| end - started));
            add(buff.at, "buff", change, event);
        }
        // Told in the same order as in the fight.
        let buffs = &self.buffs;
        let active = |hit: &Hit| -> Vec<u64> {
            let on = |buff: &Buff| [hit.owner, hit.target].contains(&buff.target);
            let all = buffs.iter().zip(&fight.buffs);
            let active = all.filter(|(_, buff)| match buff.bonus {
                Some(_) => fight.gives(buff, hit),
                None => on(buff) && buff.is_active(hit.at),
            });
            active.map(|((id, _), _)| *id).collect()
        };
        let same = |a: &Hit, b: &Hit| {
            let key = |hit: &Hit| (hit.at, hit.attacker, hit.target, hit.ability, hit.crit);
            key(a) == key(b)
        };
        for (change, hit) in changes(&mut self.hits, &fight.hits, &mut self.count, same) {
            let mut event = blow(fight, &hit, (hit.damage, 0.0), numbers, names);
            event["buffs"] = json!(active(&hit));
            add(hit.at, "hit", change, event);
        }
        for (change, hit) in changes(&mut self.absorbed, &fight.absorbed, &mut self.count, same) {
            let mut event = blow(fight, &hit, (0.0, hit.damage), numbers, names);
            event["buffs"] = json!(active(&hit));
            add(hit.at, "hit", change, event);
        }
        let same = |a: &Cast, b: &Cast| (a.at, a.avatar, a.kind) == (b.at, b.avatar, b.kind);
        for (change, cast) in changes(&mut self.actions, &fight.casts, &mut self.count, same) {
            add(cast.at, "action", change, action(&cast, names));
        }
        let same = |a: &Triggered, b: &Triggered| {
            (a.at, a.target, a.reaction) == (b.at, b.target, b.reaction)
        };
        let reactions = changes(&mut self.reactions, &fight.reactions, &mut self.count, same);
        for (change, triggered) in reactions {
            let mut event = json!({
                "from": source(triggered.source, names),
                "to": target(fight, triggered.target, numbers, names),
                "reaction": triggered.reaction.key(),
            });
            if let Reaction::Unknown(id) = triggered.reaction {
                event["reaction_id"] = json!(id);
            }
            add(triggered.at, "reaction", change, event);
        }
        let same =
            |a: &Applied, b: &Applied| (a.at, a.target, a.element) == (b.at, b.target, b.element);
        let told = &mut self.applications;
        for (change, applied) in changes(told, &fight.applications, &mut self.count, same) {
            let event = json!({
                "from": source(applied.source, names),
                "to": target(fight, applied.target, numbers, names),
                "element": applied.element.key(),
            });
            add(applied.at, "application", change, event);
        }
        new.sort_by_key(|(at, _)| *at);
        events.extend(new.into_iter().map(|(_, event)| event));
    }
}

/// The buffs with the ends that are sure, and whether another one may be soon.
fn settled_buffs(fight: &Fight, now: i64) -> (Vec<Buff>, bool) {
    let mut waiting = false;
    let mut current = fight.buffs.clone();
    for buff in &mut current {
        let Some(end) = buff.end else {
            continue;
        };
        // Another amount of the same effect takes over.
        let replaced = fight
            .buffs
            .iter()
            .any(|next| (next.target, next.effect) == (buff.target, buff.effect) && next.at == end);
        if !replaced && now.saturating_sub(end) < SURE_END {
            buff.end = None;
            waiting = true;
        }
    }
    // No doubt either once the last hit it was for has landed.
    for buff in current.iter_mut().filter(|buff| buff.bonus.is_some()) {
        let ends = [buff.end, fight.used_up(buff)];
        buff.end = ends.into_iter().flatten().min();
    }
    (current, waiting)
}

/// What to tell: its number, and whether it did not happen after all. The list only
/// grows, but the server may correct what is in it, or take it back.
fn changes<T: Clone + PartialEq>(
    told: &mut Told<T>,
    now: &[T],
    count: &mut u64,
    same: impl Fn(&T, &T) -> bool,
) -> Vec<((u64, bool), T)> {
    let mut changes = Vec::new();
    for (i, item) in now.iter().enumerate() {
        while told.get(i).is_some_and(|(_, old)| !same(old, item)) {
            let (id, old) = told.remove(i);
            changes.push(((id, true), old));
        }
        match told.get_mut(i) {
            Some((_, old)) if old == item => {}
            Some((id, old)) => {
                *old = item.clone();
                changes.push(((*id, false), item.clone()));
            }
            None => {
                *count += 1;
                told.push((*count, item.clone()));
                changes.push(((*count, false), item.clone()));
            }
        }
    }
    for (id, old) in told.drain(now.len()..) {
        changes.push(((id, true), old));
    }
    changes
}

/// `null` if the game did not say.
fn source(source: Source, names: &Names) -> Value {
    let Source::Avatar { avatar, team, .. } = source else {
        return Value::Null;
    };
    let mut from = character(avatar, names);
    from["ally"] = json!(!team);
    from
}

/// `null` for what is not an enemy, such as a Dendro core.
fn target(fight: &Fight, enemy: EntityId, numbers: &mut Numbers, names: &Names) -> Value {
    let Some(Kind::Monster(id)) = fight.enemies.get(&enemy).map(|e| e.kind) else {
        return Value::Null;
    };
    json!({ "number": numbers.of(enemy), "id": id, "name": names.monster(id) })
}

/// `amounts`: what the enemy lost, and what its shield took.
fn blow(
    fight: &Fight,
    hit: &Hit,
    amounts: (f32, f32),
    numbers: &mut Numbers,
    names: &Names,
) -> Value {
    let (action, step) = hit.step.map(fight_file::action).unzip();
    json!({
        "from": source(hit.source, names),
        "to": target(fight, hit.target, numbers, names),
        "damage": amounts.0,
        "absorbed": amounts.1,
        "crit": hit.crit,
        "element": fight_file::element(hit.element),
        "origin": hit.origin,
        "summon": hit.is_summon(),
        "on_cryo": hit.on_cryo,
        "action": action,
        "step": step.flatten(),
    })
}

/// On a character or on an enemy. `null` for another player's: the fight does not say
/// which character it is.
fn given(fight: &Fight, buff: &Buff, numbers: &mut Numbers, names: &Names, lang: Lang) -> Value {
    let to = match fight.own.get(&buff.target) {
        Some(avatar) => {
            let mut to = character(*avatar, names);
            to["ally"] = json!(false);
            to
        }
        None => target(fight, buff.target, numbers, names),
    };
    let (origin, id) = buff.origin().map(fight_file::origin).unzip();
    let stats = buff.stats.iter();
    let stats = stats.map(|change| {
        let mut told = json!(fight_file::change(change));
        told["value"] = json!(change.1);
        told
    });
    json!({
        "from": source(buff.source, names),
        "to": to,
        "name": buff.name(lang),
        "origin": origin,
        "origin_id": id.flatten(),
        "effect": buff.effect,
        "on_field": buff.bonus.and_then(|bonus| bonus.on_field),
        "hits": buff.stacks().and_then(|stacks| stacks.count),
        "stacks": buff.bonus.and_then(|bonus| bonus.level),
        "on_cryo": buff.bonus.is_some_and(|bonus| bonus.on_cryo),
        "only": buff.bonus.and_then(|bonus| bonus.only).map(Only::key),
        "stats": stats.collect::<Vec<_>>(),
    })
}

fn action(cast: &Cast, names: &Names) -> Value {
    let (action, step) = fight_file::action(cast.kind);
    json!({
        "by": character(cast.avatar, names),
        "action": action,
        "step": step,
        "held": cast.held,
        "skill": cast.skill,
    })
}

#[derive(Clone, PartialEq)]
struct Level {
    level: u32,
    ascension: u32,
    constellations: usize,
    /// The Traveler has several, each with its constellations and talents.
    depot: u64,
    talents: [u32; 3],
}

impl Level {
    fn of(character: &roster::Character) -> Self {
        Self {
            level: character.level,
            ascension: character.ascension,
            constellations: character.constellations,
            depot: character.depot,
            talents: character.base_talents,
        }
    }

    fn above(&self, before: &Self) -> bool {
        self.level > before.level
            || self.ascension > before.ascension
            || (self.depot == before.depot
                && (self.constellations > before.constellations
                    || self.talents.iter().zip(before.talents).any(|(a, b)| *a > b)))
    }
}

struct Known {
    uid: u64,
    since: Instant,
    explored: HashMap<u64, u64>,
    done: HashSet<u64>,
    items: BTreeMap<u64, u64>,
    characters: HashMap<u64, Level>,
    worn: HashMap<u64, Worn>,
    /// Those seen live only: the others come from the game's records.
    wishes: HashSet<u64>,
}

impl Known {
    fn new(model: &Model, uid: u64, since: Instant) -> Self {
        let account = &model.account;
        let done = account.achievements.iter().filter(|(_, p)| p.done);
        let characters = model.roster.characters.iter();
        let live = model.wishes.wishes.iter().filter(|w| w.live);
        Self {
            uid,
            since,
            explored: account.exploration.clone(),
            done: done.map(|(id, _)| *id).collect(),
            items: items(model),
            characters: characters
                .clone()
                .map(|c| (c.avatar, Level::of(c)))
                .collect(),
            worn: characters
                .map(|c| (c.avatar, Worn::of(&model.roster, c)))
                .collect(),
            wishes: live.map(|w| w.id).collect(),
        }
    }
}

/// How many of each, Mora and the like included.
pub(super) fn items(model: &Model) -> BTreeMap<u64, u64> {
    let mut items = model.roster.materials();
    let currencies = materials::CURRENCIES.iter().map(|(_, item)| *item);
    items.extend(currencies.filter_map(|i| Some((i, model.roster.currency(i)?))));
    items
}

/// An event, from what HTTP also tells of the same thing.
fn event(kind: &'static str, mut what: Value) -> Event {
    what["type"] = json!(kind);
    (kind, what)
}

#[derive(Default)]
pub struct Gains(Option<Known>);

impl Gains {
    /// What is new since the last call.
    pub fn look(&mut self, model: &Model, words: &Words) -> Vec<Event> {
        self.follow(
            model.uid.filter(|_| model.account.connected()),
            model,
            words,
        )
    }

    /// `uid`: who is playing.
    fn follow(&mut self, uid: Option<u64>, model: &Model, words: &Words) -> Vec<Event> {
        let Some(uid) = uid else {
            self.0 = None;
            return Vec::new();
        };
        let before = self.0.take().filter(|known| known.uid == uid);
        let since = before.as_ref().map_or_else(Instant::now, |b| b.since);
        let mut now = Known::new(model, uid, since);
        // Always armed in the game: another message is on its way.
        for (avatar, worn) in now.worn.iter_mut().filter(|(_, worn)| !worn.armed()) {
            if let Some(before) = before.as_ref().and_then(|b| b.worn.get(avatar)) {
                *worn = before.clone();
            }
        }
        let events = match &before {
            Some(before) if since.elapsed() > LOGIN => gained(before, &now, model, words),
            _ => Vec::new(),
        };
        self.0 = Some(now);
        events
    }
}

/// Nothing for a list that was empty: the game has only just sent it.
fn gained(before: &Known, now: &Known, model: &Model, words: &Words) -> Vec<Event> {
    let names = &model.names;
    let mut events = Vec::new();
    if !before.explored.is_empty() {
        for area in AREAS.iter() {
            let ratio = |known: &Known| {
                let points = known.explored.get(&area.id);
                area.ratio(points.copied().unwrap_or_default())
            };
            if ratio(now) > ratio(before)
                && let Some(area) = explored(area, &now.explored, words)
            {
                events.push(event("exploration", area));
            }
        }
    }
    if !before.done.is_empty() {
        let new = TABLE.achievements.iter();
        for achievement in new.filter(|a| now.done.contains(&a.id) && !before.done.contains(&a.id))
        {
            events.push(event("achievement", named(achievement, words)));
        }
    }
    let made = now.wishes.difference(&before.wishes);
    let made: HashSet<u64> = made.copied().collect();
    if !made.is_empty() {
        let new = model.wishes.all_pulls().all.into_iter();
        let new = new.filter(|pull| made.contains(&pull.wish.id));
        events.extend(new.filter_map(|pull| Some(event("wish", wished(&pull, names)?))));
    }
    if !before.items.is_empty() {
        for (id, count) in &now.items {
            let had = before.items.get(id).copied().unwrap_or_default();
            if *count > had {
                let mut item = item(*id, *count, names);
                item["gained"] = json!(count - had);
                events.push(event("item", item));
            }
        }
    }
    if !before.characters.is_empty() {
        for owned in &model.roster.characters {
            let reached = Level::of(owned);
            let had = before.characters.get(&owned.avatar);
            if had.is_none_or(|had| reached.above(had)) {
                let mut raised = raised(owned, names);
                raised["new"] = json!(had.is_none());
                events.push(event("character", raised));
            }
            // By number: the names are only looked for when something changes.
            if let Some(worn) = now.worn.get(&owned.avatar)
                && before.worn.get(&owned.avatar) != Some(worn)
                && worn.armed()
            {
                let mut gear = gear::gear(worn, names);
                gear["character"] = character(owned.avatar, names);
                events.push(event("gear", gear));
            }
        }
    }
    events
}

/// `None` for an area without a name.
pub(super) fn explored(area: &Area, points: &HashMap<u64, u64>, words: &Words) -> Option<Value> {
    let zone = words.zones.zone(area.id)?;
    let points = points.get(&area.id).copied().unwrap_or_default();
    Some(json!({
        "area": { "id": area.id, "name": zone.name, "region": zone.region },
        "explored": area.ratio(points),
    }))
}

pub(super) fn named(achievement: &Achievement, words: &Words) -> Value {
    json!({
        "id": achievement.id,
        "name": words.achievements.title(achievement.id),
        "description": words.achievements.description(achievement.id),
        "primogems": achievement.primogems,
    })
}

pub(super) fn item(id: u64, count: u64, names: &Names) -> Value {
    let name = names.material(id).map_or(id.to_string(), str::to_owned);
    json!({ "id": id, "name": name, "count": count })
}

pub(super) fn raised(owned: &roster::Character, names: &Names) -> Value {
    json!({
        "character": character(owned.avatar, names),
        "level": owned.level,
        "ascension": owned.ascension,
        "constellations": owned.constellations,
        "talents": owned.base_talents,
    })
}

pub(super) fn wished(pull: &wishes::Pull, names: &Names) -> Option<Value> {
    let item = pull.wish.item;
    // Imported, and not known to Aaru.
    let known = item != 0;
    let banner = match pull.wish.banner()? {
        Banner::Character => "character",
        Banner::Weapon => "weapon",
        Banner::Chronicled => "chronicled",
        Banner::Standard => "standard",
        Banner::Beginner => "beginner",
    };
    let luck = pull.luck.map(|luck| match luck {
        Luck::Won | Luck::Radiance => "won",
        Luck::Lost => "lost",
        Luck::Guaranteed => "guaranteed",
    });
    let kind = if wishes::is_character(item) {
        "character"
    } else {
        "weapon"
    };
    let name = if known {
        names.item(item)
    } else {
        pull.wish.name.clone()
    };
    Some(json!({
        "time": pull.wish.time.format("%Y-%m-%d %H:%M:%S").to_string(),
        "banner": banner,
        "kind": known.then_some(kind),
        "id": item,
        "key": known.then(|| good::key(&ENGLISH_NAMES.item(item))),
        "name": name,
        "stars": pull.wish.stars,
        "pity": pull.pity,
        "luck": luck,
    }))
}
