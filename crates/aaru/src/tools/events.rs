//! What has just happened, told once: a hit, a wish, an achievement.
//!
//! Aaru keeps states, not events. These are the differences from one look to the next.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use aaru_core::account::achievements::{TABLE, Texts};
use aaru_core::account::exploration::AREAS;
use aaru_core::account::materials;
use aaru_core::account::roster;
use aaru_core::combat::buffs::{Buff, Only};
use aaru_core::combat::reactions::Reaction;
use aaru_core::combat::{Applied, Cast, EntityId, Fight, Hit, Kind, Move, Source, Triggered};
use aaru_core::export::fight_file;
use aaru_core::export::good;
use aaru_core::lang::Lang;
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use aaru_core::wishes::banners::Luck;
use aaru_core::wishes::{self, Banner};
use anyhow::Result;
use serde_json::{Value, json};

use super::character;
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

/// Follows a fight, hit by hit.
#[derive(Default)]
pub struct Follower {
    /// Its first hit.
    started: Option<i64>,
    pub numbers: Numbers,
    count: u64,
    hits: Told<Hit>,
    absorbed: Told<Hit>,
    actions: Told<Cast>,
    reactions: Told<Triggered>,
    applications: Told<Applied>,
    buffs: Told<Buff>,
    /// The end of a buff is still to be told.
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

    #[expect(clippy::too_many_lines, reason = "older than the limit")]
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
        self.waiting = false;
        let mut current = fight.buffs.clone();
        for buff in &mut current {
            let Some(end) = buff.end else {
                continue;
            };
            // Another amount of the same effect takes over.
            let replaced = fight.buffs.iter().any(|next| {
                (next.target, next.effect) == (buff.target, buff.effect) && next.at == end
            });
            if !replaced && now.saturating_sub(end) < SURE_END {
                buff.end = None;
                self.waiting = true;
            }
        }
        // No doubt either once the last hit it was for has landed.
        for buff in current.iter_mut().filter(|buff| buff.bonus.is_some()) {
            let ends = [buff.end, fight.used_up(buff)];
            buff.end = ends.into_iter().flatten().min();
        }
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
    json!({
        "from": source(hit.source, names),
        "to": target(fight, hit.target, numbers, names),
        "damage": amounts.0,
        "absorbed": amounts.1,
        "crit": hit.crit,
        "element": fight_file::element(hit.element),
        "origin": hit.origin,
        "summon": hit.indirect,
        "on_cryo": hit.on_cryo,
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
    let (action, step) = match cast.kind {
        Move::Press => ("attack", None),
        Move::Skill => ("skill", None),
        Move::Burst => ("burst", None),
        Move::Normal(step) => ("normal", Some(step)),
        Move::Charged => ("charged", None),
        Move::Plunge => ("plunge", None),
        Move::Dash => ("dash", None),
        Move::Jump => ("jump", None),
    };
    json!({
        "by": character(cast.avatar, names),
        "action": action,
        "step": step,
        "held": cast.held,
        "skill": cast.skill,
    })
}

/// What a character has reached.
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

/// What the account had at the last look.
struct Known {
    uid: u64,
    since: Instant,
    explored: HashMap<u64, u64>,
    done: HashSet<u64>,
    items: BTreeMap<u64, u64>,
    characters: HashMap<u64, Level>,
    /// Those seen live only: the others come from the game's records.
    wishes: HashSet<u64>,
}

impl Known {
    fn new(model: &Model, uid: u64, since: Instant) -> Self {
        let account = &model.account;
        let done = account.achievements.iter().filter(|(_, p)| p.done);
        let mut items = model.roster.materials();
        let currencies = materials::CURRENCIES.iter().map(|(_, item)| *item);
        items.extend(currencies.filter_map(|i| Some((i, model.roster.currency(i)?))));
        let characters = model.roster.characters.iter();
        let live = model.wishes.wishes.iter().filter(|w| w.live);
        Self {
            uid,
            since,
            explored: account.exploration.clone(),
            done: done.map(|(id, _)| *id).collect(),
            items,
            characters: characters.map(|c| (c.avatar, Level::of(c))).collect(),
            wishes: live.map(|w| w.id).collect(),
        }
    }
}

/// Follows what the player gets, outside fights.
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
        let now = Known::new(model, uid, since);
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
                && let Some(zone) = words.zones.zone(area.id)
            {
                let area = json!({ "id": area.id, "name": zone.name, "region": zone.region });
                let event = json!({ "type": "exploration", "area": area, "explored": ratio(now) });
                events.push(("exploration", event));
            }
        }
    }
    if !before.done.is_empty() {
        let new = TABLE.achievements.iter();
        for achievement in new.filter(|a| now.done.contains(&a.id) && !before.done.contains(&a.id))
        {
            let event = json!({
                "type": "achievement",
                "id": achievement.id,
                "name": words.achievements.title(achievement.id),
                "description": words.achievements.description(achievement.id),
                "primogems": achievement.primogems,
            });
            events.push(("achievement", event));
        }
    }
    let made = now.wishes.difference(&before.wishes);
    let made: HashSet<u64> = made.copied().collect();
    if !made.is_empty() {
        events.extend(wished(model, &made));
    }
    if !before.items.is_empty() {
        for (id, count) in &now.items {
            let had = before.items.get(id).copied().unwrap_or_default();
            if *count > had {
                let name = names.material(*id).map_or(id.to_string(), str::to_owned);
                let event = json!({
                    "type": "item",
                    "id": id,
                    "name": name,
                    "gained": count - had,
                    "count": count,
                });
                events.push(("item", event));
            }
        }
    }
    if !before.characters.is_empty() {
        for owned in &model.roster.characters {
            let reached = Level::of(owned);
            let had = before.characters.get(&owned.avatar);
            if had.is_none_or(|had| reached.above(had)) {
                let event = json!({
                    "type": "character",
                    "character": character(owned.avatar, names),
                    "new": had.is_none(),
                    "level": reached.level,
                    "ascension": reached.ascension,
                    "constellations": reached.constellations,
                    "talents": reached.talents,
                });
                events.push(("character", event));
            }
        }
    }
    events
}

fn wished(model: &Model, made: &HashSet<u64>) -> Vec<Event> {
    let all = model.wishes.all_pulls().all;
    let new = all.into_iter().filter(|pull| made.contains(&pull.wish.id));
    let event = |pull: wishes::Pull| {
        let item = pull.wish.item;
        let banner = match pull.wish.banner()? {
            Banner::Character => "character",
            Banner::Weapon => "weapon",
            Banner::Chronicled => "chronicled",
            Banner::Standard => "standard",
            Banner::Beginner => "beginner",
        };
        let luck = pull.luck.map(|luck| match luck {
            Luck::Won => "won",
            Luck::Lost => "lost",
            Luck::Guaranteed => "guaranteed",
        });
        let kind = if wishes::is_character(item) {
            "character"
        } else {
            "weapon"
        };
        let event = json!({
            "type": "wish",
            "banner": banner,
            "kind": kind,
            "id": item,
            "key": good::key(&ENGLISH_NAMES.item(item)),
            "name": model.names.item(item),
            "stars": pull.wish.stars,
            "pity": pull.pity,
            "luck": luck,
        });
        Some(("wish", event))
    };
    new.filter_map(event).collect()
}

#[cfg(test)]
pub mod tests {
    use std::collections::BTreeSet;

    use aaru_core::account::Progress;
    use aaru_core::combat::Element;
    use aaru_core::combat::buffs::{Limits, Stacks, Stat};
    use chrono::DateTime;

    use super::super::tests::{AVATAR, a_fight};
    use super::*;
    use crate::settings::Settings;

    fn kinds(events: &[Event]) -> Vec<&'static str> {
        events.iter().map(|(kind, _)| *kind).collect()
    }

    /// One account that gains a bit of everything.
    fn gains() -> Vec<Event> {
        let mut model = Model::new(&Settings::default()).unwrap();
        let words = Words::load(Lang::English).unwrap();
        let area = AREAS[0];
        let achievement = TABLE.achievements[0].id;
        let mut before = Known::new(&model, 1, Instant::now());
        before.explored = [(area.id, 1)].into();
        before.done = [0].into();
        before.items = [(materials::MORA, 100)].into();
        let level = |level| Level {
            level,
            ascension: 1,
            constellations: 0,
            depot: 1,
            talents: [1; 3],
        };
        before.characters = [(1, level(20))].into();
        model.account.exploration = [(area.id, area.total)].into();
        let done = Progress {
            done: true,
            rewarded: Some(false),
            at: None,
            current: 1,
        };
        model.account.achievements = [(achievement, done)].into();
        let wish = wishes::Wish {
            id: 5,
            gacha: 301,
            time: DateTime::from_timestamp(1_798_390_861, 0)
                .unwrap()
                .naive_utc(),
            stars: 5,
            item: AVATAR,
            name: String::new(),
            pity: Some(76),
            live: true,
        };
        model.wishes.wishes = vec![wish];
        let mut now = Known::new(&model, 1, Instant::now());
        now.items = [(materials::MORA, 350)].into();
        assert!(level(21).above(&level(20)) && !level(20).above(&level(20)));
        // Resonating with an element that has more constellations raises nothing.
        let other = |depot| Level {
            depot,
            constellations: 6,
            ..level(20)
        };
        assert!(!other(2).above(&level(20)) && other(1).above(&level(20)));
        let mut events = gained(&before, &now, &model, &words);
        assert_eq!(events[0].1["explored"], 1.0);
        assert_eq!(events[2].1["pity"], 76);
        assert_eq!(events[3].1["gained"], 250);
        let raised = json!({
            "type": "character",
            "character": character(AVATAR, &model.names),
            "new": false,
            "level": 21,
            "ascension": 1,
            "constellations": 0,
            "talents": [1, 1, 1],
        });
        events.push(("character", raised));
        // The same again is nothing new.
        assert!(gained(&now, &now, &model, &words).is_empty());
        events
    }

    /// As many events as there are types, for the test of the protobuf messages.
    pub fn every_event(names: &Names) -> Vec<Value> {
        let mut follower = Follower::default();
        let mut events = follower.look([a_fight()].iter(), (names, Lang::English), i64::MAX);
        events.extend(gains());
        let told: BTreeSet<_> = kinds(&events).into_iter().collect();
        let all = aaru_core::local::server::EVENTS.into_iter();
        let states = ["state", "fight", "fight_end"];
        let all: BTreeSet<_> = all.filter(|kind| !states.contains(kind)).collect();
        assert_eq!(told, all);
        events.into_iter().map(|(_, event)| event).collect()
    }

    #[test]
    fn a_fight_is_told_once_with_its_corrections() {
        let names = Names::load(Lang::English).unwrap();
        let mut follower = Follower::default();
        let mut fight = a_fight();
        let mut look = |fight: &Fight| {
            follower.look([fight.clone()].iter(), (&names, Lang::English), i64::MAX)
        };
        let first = look(&fight);
        assert_eq!(first[0].1["t"], -1000);
        assert_eq!(first.iter().filter(|(kind, _)| *kind == "hit").count(), 3);
        assert!(look(&fight).is_empty());

        // The server corrects a hit, and the skill turns out to be held.
        fight.hits[1].damage = 10.0;
        fight.casts[0].held = true;
        let corrected = look(&fight);
        assert_eq!(kinds(&corrected), ["action", "hit"]);
        let told = |id: &Value| first.iter().any(|(_, event)| event["id"] == *id);
        assert!(corrected.iter().all(|(_, event)| told(&event["id"])));
        assert_eq!(corrected[0].1["held"], true);
        assert_eq!(corrected[1].1["damage"], 10.0);

        // It takes the hit back, while another one lands.
        let mut hit = fight.hits.pop().unwrap();
        hit.at += 100;
        hit.element = Element::Physical;
        fight.hits.push(hit);
        let events = look(&fight);
        let cancelled: Vec<_> = events.iter().map(|(_, e)| &e["cancelled"]).collect();
        assert_eq!(cancelled, [true, false]);
        assert_eq!(events[0].1["id"], corrected[1].1["id"]);
        assert!(!told(&events[1].1["id"]));
        assert_eq!(events[1].1["element"], "physical");
    }

    #[test]
    fn a_buff_is_told_again_when_it_ends() {
        let names = Names::load(Lang::English).unwrap();
        let mut follower = Follower::default();
        let mut fight = a_fight();
        let mut look = |fight: &Fight, now| {
            let events = follower.look([fight.clone()].iter(), (&names, Lang::English), now);
            (events, follower.waiting)
        };
        fight.buffs[0].end = None;
        let (events, _) = look(&fight, 1_004_000);
        let buff = events.iter().find(|(kind, _)| *kind == "buff").unwrap();
        let id = &buff.1["id"];
        assert!(buff.1["until"].is_null());
        // One hit before it, one after: it was on the enemy already.
        let hits = events.iter().filter(|(kind, _)| *kind == "hit");
        let with: Vec<_> = hits.map(|(_, hit)| hit["buffs"] == json!([id])).collect();
        assert_eq!(with, [false, true, true]);

        // It may be back at once.
        fight.buffs[0].end = Some(1_005_000);
        let (events, waiting) = look(&fight, 1_005_100);
        assert!(events.is_empty() && waiting);
        let (events, waiting) = look(&fight, 1_005_500);
        assert_eq!(kinds(&events), ["buff"]);
        assert_eq!((&events[0].1["id"], waiting), (id, false));
        assert_eq!(events[0].1["until"], 5000);

        // The amount changes: no doubt about the end of the one before.
        let mut next = fight.buffs[0].clone();
        fight.buffs[0].end = Some(1_006_000);
        (next.at, next.end) = (1_006_000, None);
        fight.buffs.push(next);
        let (events, waiting) = look(&fight, 1_006_000);
        assert_eq!((kinds(&events).len(), waiting), (2, false));
        assert!(events.iter().any(|(_, buff)| buff["until"] == 6000));
    }

    #[test]
    fn a_buff_for_one_hit_ends_with_it() {
        let names = Names::load(Lang::English).unwrap();
        let mut follower = Follower::default();
        let mut fight = a_fight();
        let hit = fight.hits[0].clone();
        let mut buff = fight.buffs[0].clone();
        (buff.at, buff.end, buff.target) = (hit.at - 100, None, hit.owner);
        buff.stats = vec![(Stat::FlatDamage, Some(3500.0))];
        buff.bonus = Some(Limits {
            on_field: None,
            stacks: Some(Stacks {
                count: Some(1),
                shared: false,
                since: buff.at,
            }),
            ..Limits::default()
        });
        fight.buffs = vec![buff];
        let events = follower.look([fight].iter(), (&names, Lang::English), hit.at + 100);
        let told = events.iter().find(|(kind, _)| *kind == "buff").unwrap();
        assert_eq!(told.1["hits"], 1);
        assert_eq!(told.1["until"], 0);
        let stat = json!({ "stat": "flat_damage", "value": 3500.0 });
        assert_eq!(told.1["stats"], json!([stat]));
        let hits = events.iter().filter(|(kind, _)| *kind == "hit");
        let with: Vec<_> = hits
            .map(|(_, hit)| hit["buffs"] == json!([told.1["id"]]))
            .collect();
        assert_eq!(with, [true, false, false]);
    }

    #[test]
    fn the_end_of_a_fight_is_told_when_the_next_one_starts() {
        let names = Names::load(Lang::English).unwrap();
        let mut follower = Follower::default();
        let mut first = a_fight();
        follower.look([first.clone()].iter(), (&names, Lang::English), i64::MAX);
        let mut last = first.hits[0].clone();
        last.at += 5000;
        first.hits.push(last.clone());
        let mut second = Fight::default();
        last.at += 90_000;
        second.hits.push(last);
        let events = follower.look(
            [first.clone(), second.clone()].iter(),
            (&names, Lang::English),
            i64::MAX,
        );
        let fights: Vec<_> = events.iter().map(|(_, e)| e["fight"].as_i64()).collect();
        assert_eq!(fights, [first.started(), second.started()]);
        // Not in this fight's list of enemies.
        assert!(events[1].1["to"].is_null());
    }

    #[test]
    fn what_the_login_brings_is_not_a_gain() {
        let mut model = Model::new(&Settings::default()).unwrap();
        let words = Words::load(Lang::English).unwrap();
        let area = AREAS[0];
        let mut gains = Gains::default();
        let mut look = |uid, points, wait| {
            model.account.exploration.insert(area.id, points);
            if wait && let Some(known) = &mut gains.0 {
                known.since = known.since.checked_sub(LOGIN).unwrap();
            }
            gains.follow(uid, &model, &words).len()
        };
        let half = area.total / 2;
        assert_eq!(look(Some(1), 0, false), 0);
        assert_eq!(look(Some(1), half, false), 0);
        assert_eq!(look(Some(1), half, true), 0);
        assert_eq!(look(Some(1), area.total, false), 1);
        // The game is closed, then someone else plays.
        assert_eq!(look(None, area.total, false), 0);
        assert_eq!(look(Some(2), half, false), 0);
        assert_eq!(look(Some(1), area.total, true), 0);
    }
}
