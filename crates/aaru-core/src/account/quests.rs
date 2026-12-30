//! The game's quests, from `data/quests.json`, and the points of the official map that stand
//! for them.

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use anyhow::Result;
use serde::Deserialize;

use crate::account::Account;
use crate::account::roster::Roster;
use crate::lang::Lang;

/// On the site: the group "Experience", and World Quests in it.
pub const GROUP: u64 = 51;

pub const LABEL: u64 = 52;

/// In the order of the game's chapters.
pub static QUESTS: LazyLock<Vec<Quest>> = LazyLock::new(|| {
    let rows: Vec<Row> = serde_json::from_str(include_str!("../../../../data/quests.json"))
        .expect("data/quests.json");
    let quest = |Row(
        ids,
        kind,
        region,
        chapter,
        start,
        before,
        rank,
        waits,
        primogems,
        is_over,
        character,
    ): Row| {
        Quest {
            point: best_point(&ids),
            instead: given_instead(&ids),
            ids,
            kind,
            region,
            chapter,
            start: start.map(|(scene, x, y, z)| (scene, [x, y, z])),
            before,
            rank,
            waits,
            primogems,
            is_over,
            character,
        }
    };
    rows.into_iter().map(quest).collect()
});

/// By number of the point on the site.
static POINTS: LazyLock<HashMap<u64, Point>> = LazyLock::new(|| {
    let scenes: HashMap<String, HashMap<String, Vec<Wanted>>> =
        toml::from_str(include_str!("../../../../config/quest_points.toml"))
            .expect("config/quest_points.toml");
    let number = |id: &str| id.parse().expect("a number");
    let mut found = HashMap::new();
    for (scene, points) in scenes {
        let scene = number(&scene);
        let points = points.into_iter();
        found.extend(points.map(|(id, quests)| (number(&id), Point { scene, quests })));
    }
    found
});

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Archon,
    /// Of a character.
    Story,
    World,
    /// Those that need a character, World Quests in the game.
    Homework,
    Revelation,
    Naturalist,
    TeaParty,
}

/// As in `data/quests.json`.
#[derive(Deserialize)]
struct Row(
    Vec<u64>,
    Kind,
    u64,
    u64,
    /// Scene, then coordinates.
    Option<(u64, f32, f32, f32)>,
    /// The quests before it, then the Adventure Rank.
    Vec<u64>,
    u64,
    /// The steps that only wait.
    Vec<u64>,
    /// Primogems.
    u64,
    /// Whether its event is over.
    bool,
    /// The character to own, and its level or 0.
    Option<(u64, u32)>,
);

/// What the player can do about a quest.
#[derive(Clone, Copy)]
pub enum Status {
    Done,
    /// Received and not finished: the only sure sign that it can be done now.
    Open,
    /// Received too, but for the next day, or for another quest.
    Waiting,
    /// The Adventure Rank it needs.
    Rank(u64),
    /// The character, and the level that it needs.
    Level(u64, u32),
    /// Another one comes first.
    After(&'static Quest),
    /// The game's conditions are not in its public data.
    Unknown,
}

pub struct Quest {
    /// Several when others have the same title: the game gives one of them.
    ids: Vec<u64>,
    pub kind: Kind,
    /// The game's city, 0 elsewhere. Only for World Quests.
    pub region: u64,
    pub chapter: u64,
    /// Where the game sends the player first: scene, then coordinates.
    pub start: Option<(u64, [f32; 3])>,
    /// Its point on the official map: scene, then number.
    pub point: Option<(u64, u64)>,
    before: Vec<u64>,
    rank: u64,
    waits: Vec<u64>,
    /// Its reward. The chests on the way are not in it.
    pub primogems: u64,
    is_over: bool,
    character: Option<(u64, u32)>,
    /// The ones that the game can give in its place.
    instead: Vec<u64>,
}

pub fn find(id: u64) -> Option<&'static Quest> {
    QUESTS.iter().find(|quest| quest.ids.contains(&id))
}

impl Quest {
    pub fn id(&self) -> u64 {
        self.ids[0]
    }

    pub fn is_done(&self, finished: &BTreeSet<u64>) -> bool {
        self.ids.iter().any(|id| finished.contains(id))
    }

    /// Received and not finished.
    pub fn is_received(&self, account: &Account) -> bool {
        let is_open = |id| account.open_quests.contains(id);
        !self.is_done(&account.quests) && self.ids.iter().any(is_open)
    }

    /// Whether the player has nothing to do until something else happens. False when the game
    /// has not told the steps.
    fn is_waiting(&self, account: &Account) -> bool {
        let is_own = |step: &&u64| self.ids.contains(&(**step / 100));
        let mut steps = account.quest_steps.iter().filter(is_own);
        !account.quest_steps.is_empty() && steps.all(|step| self.waits.contains(step))
    }

    pub fn is_open(&self, account: &Account) -> bool {
        self.is_received(account) && !self.is_waiting(account)
    }

    pub fn status(&self, account: &Account, roster: &Roster) -> Status {
        if self.is_done(&account.quests) {
            return Status::Done;
        }
        if self.is_received(account) {
            return match self.is_waiting(account) {
                true => Status::Waiting,
                false => Status::Open,
            };
        }
        let mut before = self.before.iter().filter_map(|id| find(*id));
        if let Some(first) = before.find(|quest| !quest.is_done(&account.quests)) {
            return Status::After(first);
        }
        let level_of = |avatar| roster.character(avatar).map_or(0, |c| c.level);
        if let Some((avatar, level)) = self.character
            && level_of(avatar) < level
        {
            return Status::Level(avatar, level);
        }
        match &account.profile {
            Some(profile) if profile.rank < self.rank => Status::Rank(self.rank),
            _ => Status::Unknown,
        }
    }

    /// The ones that the player cannot do only count once received: those of past events, of a
    /// character that they do not own, and most of those that the game does not place anywhere.
    pub fn is_shown(&self, account: &Account, roster: &Roster) -> bool {
        let is_placed = self.point.is_some() || self.start.is_some() || self.chapter != 0;
        let has = |(avatar, _)| roster.character(avatar).is_some();
        let can_come = is_placed
            && !self.is_over
            && self.character.is_none_or(has)
            && !self.is_replaced(&account.quests);
        can_come || self.is_done(&account.quests) || self.is_received(account)
    }

    /// Whether it only waits for a character that the player does not own: listed, not counted.
    pub fn is_out_of_reach(&self, account: &Account, roster: &Roster) -> bool {
        matches!(self.kind, Kind::Homework | Kind::Revelation) && !self.is_shown(account, roster)
    }

    /// Whether the game gave another one instead.
    fn is_replaced(&self, finished: &BTreeSet<u64>) -> bool {
        self.instead.iter().any(|id| finished.contains(id))
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Wanted {
    One(u64),
    /// The game only gives one of them.
    Either(Vec<u64>),
}

impl Wanted {
    fn ids(&self) -> &[u64] {
        match self {
            Self::One(id) => std::slice::from_ref(id),
            Self::Either(ids) => ids,
        }
    }
}

struct Point {
    scene: u64,
    quests: Vec<Wanted>,
}

/// The one that says the most about these quests: with the fewest others, then the oldest.
fn best_point(ids: &[u64]) -> Option<(u64, u64)> {
    let has = |point: &Point| {
        let mut wanted = point.quests.iter().flat_map(Wanted::ids);
        wanted.any(|id| ids.contains(id))
    };
    let points = POINTS.iter().filter(|(_, point)| has(point));
    let best = points.min_by_key(|(id, point)| (point.quests.len(), **id));
    best.map(|(id, point)| (point.scene, *id))
}

fn given_instead(ids: &[u64]) -> Vec<u64> {
    let wanted = POINTS.values().flat_map(|point| &point.quests);
    let wanted = wanted.map(Wanted::ids);
    let either = wanted.filter(|either| either.iter().any(|id| ids.contains(id)));
    let others = either.flatten().filter(|id| !ids.contains(id));
    others.copied().collect()
}

/// Whether nothing is left to do at this point: all its quests are among the finished ones.
/// False for a point whose quests are not known.
pub fn is_done(point: u64, finished: &BTreeSet<u64>) -> bool {
    let quests = POINTS.get(&point).map(|point| &point.quests);
    let is_finished = |wanted: &Wanted| wanted.ids().iter().any(|id| finished.contains(id));
    quests.is_some_and(|quests| !quests.is_empty() && quests.iter().all(is_finished))
}

/// Whether something can be done now at this point.
pub fn is_open(point: u64, account: &Account) -> bool {
    at(point).iter().any(|quest| quest.is_open(account))
}

/// The quests of a point, without those that Aaru has no name for.
pub fn at(point: u64) -> Vec<&'static Quest> {
    let wanted = POINTS.get(&point).into_iter().flat_map(|p| &p.quests);
    let mut quests: Vec<&Quest> = Vec::new();
    for wanted in wanted {
        let quest = wanted.ids().iter().find_map(|id| find(*id));
        // Two numbers can have the same title.
        quests.extend(quest.filter(|q| quests.iter().all(|other| other.id() != q.id())));
    }
    quests
}

/// How many points of this scene are done.
pub fn points_done(scene: u64, finished: &BTreeSet<u64>) -> usize {
    let here = POINTS.iter().filter(|(_, point)| point.scene == scene);
    here.filter(|(id, _)| is_done(**id, finished)).count()
}

#[derive(Default, Deserialize)]
pub struct Texts {
    regions: HashMap<u64, String>,
    /// Title and description.
    quests: HashMap<u64, (String, String)>,
    /// Such as "Prologue: Act I", often nothing, then its title.
    chapters: HashMap<u64, (String, String)>,
}

impl Texts {
    pub fn load(lang: Lang) -> Result<Self> {
        Ok(serde_json::from_str(match lang {
            Lang::English => include_str!("../../../../data/en/quests.json"),
            Lang::French => include_str!("../../../../data/fr/quests.json"),
        })?)
    }

    pub fn title(&self, quest: &Quest) -> &str {
        self.quests.get(&quest.id()).map_or("", |q| &q.0)
    }

    pub fn description(&self, quest: &Quest) -> &str {
        self.quests.get(&quest.id()).map_or("", |q| &q.1)
    }

    pub fn region(&self, id: u64) -> Option<&str> {
        self.regions.get(&id).map(String::as_str)
    }

    /// Of the game, by number.
    pub fn regions(&self) -> Vec<u64> {
        let mut regions: Vec<u64> = self.regions.keys().copied().collect();
        regions.sort_unstable();
        regions
    }

    pub fn chapter(&self, quest: &Quest) -> Option<String> {
        let (number, title) = self.chapters.get(&quest.chapter)?;
        let parts = [number, title].into_iter().filter(|part| !part.is_empty());
        let words = parts.map(String::as_str).collect::<Vec<_>>().join(" · ");
        (!words.is_empty()).then_some(words)
    }
}
