//! What the effects put on characters and enemies change, see `data/buffs.json`.
//!
//! The packets name the effect, its caster and its target. When the two differ, they also
//! give what it changes and by how much; otherwise, it is worked out from the game's data.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::combat::{Element, EntityId, Fight, Hit, Kind, Source};
use crate::ids::by_id;
use crate::lang::Lang;
use crate::origins::hash;
use crate::reactions::Reaction;

/// Some effects are taken off and put back at once, every second for example: a gap this
/// short is not one.
const BLINK_MS: i64 = 300;

const ELEMENTS: [Element; 8] = [
    Element::Physical,
    Element::Pyro,
    Element::Hydro,
    Element::Dendro,
    Element::Electro,
    Element::Cryo,
    Element::Anemo,
    Element::Geo,
];

/// What an effect changes. Ratios are written as in the game: 0.2 is 20%.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Stat {
    Atk,
    AtkRatio,
    Hp,
    HpRatio,
    Def,
    DefRatio,
    IgnoredDef,
    Mastery,
    CritRate,
    CritDamage,
    Recharge,
    Healing,
    HealingReceived,
    AttackSpeed,
    Damage,
    Resist,
    ElementDamage(Element),
    ElementResist(Element),
    ReactionDamage(Reaction),
}

const PLAIN: [(&str, Stat); 16] = [
    ("atk", Stat::Atk),
    ("atk%", Stat::AtkRatio),
    ("hp", Stat::Hp),
    ("hp%", Stat::HpRatio),
    ("def", Stat::Def),
    ("def%", Stat::DefRatio),
    ("ignored_def", Stat::IgnoredDef),
    ("em", Stat::Mastery),
    ("crit_rate", Stat::CritRate),
    ("crit_damage", Stat::CritDamage),
    ("recharge", Stat::Recharge),
    ("healing", Stat::Healing),
    ("healing_received", Stat::HealingReceived),
    ("attack_speed", Stat::AttackSpeed),
    ("damage", Stat::Damage),
    ("resist", Stat::Resist),
];

fn element_key(element: Element) -> &'static str {
    element.key().unwrap_or("physical")
}

impl Stat {
    /// "pyro_damage", as in `data/buffs.json`, the saved fights and the fight format.
    pub fn key(self) -> String {
        match self {
            Self::ElementDamage(element) => format!("{}_damage", element_key(element)),
            Self::ElementResist(element) => format!("{}_resist", element_key(element)),
            Self::ReactionDamage(reaction) => {
                format!("{}_reaction", reaction.key().unwrap_or("unknown"))
            }
            plain => {
                let known = PLAIN.iter().find(|(_, stat)| *stat == plain);
                known.map_or("", |(key, _)| key).to_owned()
            }
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        if let Some((_, stat)) = PLAIN.iter().find(|(known, _)| *known == key) {
            return Some(*stat);
        }
        let (name, kind) = key.rsplit_once('_')?;
        let element = || ELEMENTS.into_iter().find(|e| element_key(*e) == name);
        match kind {
            "damage" => element().map(Self::ElementDamage),
            "resist" => element().map(Self::ElementResist),
            "reaction" => Reaction::from_key(name).map(Self::ReactionDamage),
            _ => None,
        }
    }

    pub fn element(self) -> Option<Element> {
        match self {
            Self::ElementDamage(element) | Self::ElementResist(element) => Some(element),
            _ => None,
        }
    }

    /// The same, for another element maybe.
    pub fn same_kind(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// A number of points, not a percentage.
    pub fn is_flat(self) -> bool {
        matches!(self, Self::Atk | Self::Hp | Self::Def | Self::Mastery)
    }

    /// Whether it may matter to a hit of this element: another element's bonus does not.
    fn concerns(self, element: Element) -> bool {
        match self {
            Self::ElementDamage(own) | Self::ElementResist(own) => own == element,
            Self::Recharge | Self::Healing | Self::HealingReceived | Self::AttackSpeed => false,
            _ => true,
        }
    }

    /// Whether it may matter to a hit on whoever has it, rather than to their own hits.
    fn protects(self) -> bool {
        self.is_resist() || matches!(self, Self::Def | Self::DefRatio)
    }

    fn is_resist(self) -> bool {
        matches!(self, Self::Resist | Self::ElementResist(_))
    }
}

impl From<Stat> for String {
    fn from(stat: Stat) -> Self {
        stat.key()
    }
}

impl TryFrom<String> for Stat {
    type Error = String;

    fn try_from(key: String) -> Result<Self, String> {
        Self::from_key(&key).ok_or(key)
    }
}

/// Where an effect comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Attack,
    Skill,
    Burst,
    Passive,
    /// 1 to 6.
    Constellation(u8),
    Weapon(u64),
    Set(u64),
    /// Two characters of the same element in the team.
    Resonance,
    Reaction,
    Moonsign,
}

impl Origin {
    fn new(key: &str) -> Option<Self> {
        if let Some((kind, id)) = key.split_once(':') {
            let id = id.parse().ok()?;
            return match kind {
                "weapon" => Some(Self::Weapon(id)),
                "set" => Some(Self::Set(id)),
                _ => None,
            };
        }
        Some(match key {
            "attack" => Self::Attack,
            "skill" => Self::Skill,
            "burst" => Self::Burst,
            "passive" => Self::Passive,
            "resonance" => Self::Resonance,
            "reaction" => Self::Reaction,
            "moonsign" => Self::Moonsign,
            _ => Self::Constellation(key.strip_prefix('c')?.parse().ok()?),
        })
    }
}

/// What changes, and by how much when it is known.
pub type Stats = Vec<(Stat, Option<f32>)>;

/// An effect that changes stats, from when it is put on someone to when it is taken off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Buff {
    /// Unix milliseconds. It may be before the fight.
    pub at: i64,
    /// `None` while it lasts, and for good if the fight ended first.
    pub end: Option<i64>,
    pub target: EntityId,
    /// The game's number for it on that target. Used again later for others.
    pub number: u64,
    /// Whose effect it is. `Unattributed` when the packets do not tell, as for a
    /// reaction.
    pub source: Source,
    /// Hash of the effect's internal name, and which of its steps.
    pub effect: Option<u64>,
    pub step: u64,
    pub stats: Stats,
}

impl Buff {
    pub fn is_active(&self, at: i64) -> bool {
        self.at <= at && self.end.is_none_or(|end| at < end)
    }

    fn same(&self, other: &Self) -> bool {
        self.target == other.target
            && self.source == other.source
            && (self.effect, self.step) == (other.effect, other.step)
            && self.stats == other.stats
    }

    pub fn origin(&self) -> Option<Origin> {
        Origin::new(self.known()?.from.as_deref()?)
    }

    /// The game's internal name for the effect.
    pub fn ability(&self) -> Option<&'static str> {
        let effect = TABLE.effects.get(&self.effect?)?;
        Some(&effect.name)
    }

    fn known(&self) -> Option<&'static Step> {
        step(self.effect?, self.step).map(|(_, step)| step)
    }

    /// Name of the talent, weapon, set or reaction it comes from.
    pub fn name(&self, lang: Lang) -> Option<&'static str> {
        let names = match lang {
            Lang::English => &NAMES.0,
            Lang::French => &NAMES.1,
        };
        names.get(&self.known()?.name?).map(String::as_str)
    }
}

/// Adds an effect, or goes on with the one it replaces: few add up with themselves.
pub(crate) fn start(buffs: &mut Vec<Buff>, buff: Buff) {
    let stacks = buff.known().is_some_and(|step| step.stacks);
    let before = buffs.iter_mut().rev().find(|b| b.same(&buff));
    if let Some(before) = before
        && before.end.map_or(!stacks, |end| buff.at - end <= BLINK_MS)
    {
        before.end = buff.end;
        before.number = buff.number;
    } else {
        buffs.push(buff);
    }
}

pub(crate) fn end(buffs: &mut [Buff], target: EntityId, number: u64, at: i64) {
    let mut running = buffs.iter_mut().rev();
    let found = running.find(|b| (b.target, b.number, b.end) == (target, number, None));
    if let Some(buff) = found {
        buff.end = Some(at);
    }
}

/// What one talent, weapon or set of a character gives to a target: all its steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Line<'a> {
    /// One of its effects, for the names.
    pub buff: &'a Buff,
    /// At their highest.
    pub stats: Stats,
    /// It was lower at times, as with Furina's burst.
    pub varies: bool,
    /// Start and end, in order and apart from each other.
    pub spans: Vec<(i64, i64)>,
}

impl Fight {
    /// Everything put on `target`, up to `end`: first what others gave, then its own.
    /// Amounts are the highest reached.
    pub fn buff_lines(&self, target: EntityId, end: i64) -> Vec<Line<'_>> {
        let start = self.started().unwrap_or_default();
        let on = self.buffs.iter().filter(|b| b.target == target);
        let on = on.filter(|b| b.at < end && b.end.is_none_or(|end| end > start));
        let mut lines = group(on);
        for line in &mut lines {
            for (at, stop) in &mut line.spans {
                (*at, *stop) = ((*at).max(start), (*stop).min(end));
            }
        }
        lines
    }

    /// What was changing the attacker's stats, then the enemy's, when a hit landed. The
    /// game sometimes keeps the stats of the moment when the attack was made: the packets
    /// do not tell.
    pub fn hit_buffs(&self, hit: &Hit) -> [Vec<Line<'_>>; 2] {
        let on = |target, matters: fn(Stat) -> bool| {
            let active = self.buffs.iter();
            let active = active.filter(move |b| b.target == target && b.is_active(hit.at));
            let mut lines = group(active);
            for line in &mut lines {
                line.stats
                    .retain(|(stat, _)| matters(*stat) && stat.concerns(hit.element));
            }
            lines.retain(|line| !line.stats.is_empty());
            lines
        };
        [
            on(hit.owner, |stat| !stat.is_resist()),
            on(hit.target, Stat::protects),
        ]
    }
}

fn group<'a>(buffs: impl Iterator<Item = &'a Buff>) -> Vec<Line<'a>> {
    let mut lines: Vec<Vec<&Buff>> = Vec::new();
    for buff in buffs {
        let key = |b: &Buff| {
            let step = b.known().filter(|step| step.name.is_some());
            let named = step.map(|step| (step.name, step.from.as_deref()));
            (b.source, named.ok_or(b.effect))
        };
        match lines.iter_mut().find(|line| key(line[0]) == key(buff)) {
            Some(line) => line.push(buff),
            None => lines.push(vec![buff]),
        }
    }
    let own = |line: &Vec<&Buff>| line[0].source.entity() == Some(line[0].target);
    lines.sort_by_key(|line| (own(line), line[0].at));
    let lines = lines.into_iter().map(|buffs| {
        let mut spans: Vec<(i64, i64)> = Vec::new();
        let mut stats = Stats::new();
        let mut moments: Vec<(i64, Stats)> = Vec::new();
        for buff in &buffs {
            let end = buff.end.unwrap_or(i64::MAX);
            match spans.last_mut() {
                Some(last) if buff.at - last.1 <= BLINK_MS => last.1 = last.1.max(end),
                _ => spans.push((buff.at, end)),
            }
            let together = buffs.iter().filter(|b| b.is_active(buff.at));
            let now = sum(together.flat_map(|b| &b.stats));
            for (stat, value) in &now {
                match stats.iter_mut().find(|(known, _)| known == stat) {
                    Some((_, best)) => {
                        *best = [*best, *value]
                            .into_iter()
                            .flatten()
                            .max_by(|a, b| a.abs().total_cmp(&b.abs()));
                    }
                    None => stats.push((*stat, *value)),
                }
            }
            // The steps of one effect can come one after the other.
            if moments
                .last()
                .is_some_and(|(at, _)| buff.at - at <= BLINK_MS)
            {
                moments.pop();
            }
            moments.push((buff.at, now));
        }
        let varies = moments.iter().any(|(_, now)| {
            let lower = |(stat, best): &(Stat, Option<f32>)| {
                let now = now.iter().find(|(known, _)| known == stat);
                best.is_some_and(|best| {
                    let now = now.and_then(|(_, value)| *value).unwrap_or_default();
                    now.abs() < best.abs() * 0.999
                })
            };
            stats.iter().any(lower)
        });
        Line {
            buff: buffs[0],
            stats,
            varies,
            spans,
        }
    });
    lines.collect()
}

/// Adds up the amounts of each stat. One that is not known makes the sum unknown.
pub fn sum<'a>(stats: impl Iterator<Item = &'a (Stat, Option<f32>)>) -> Stats {
    let mut total = Stats::new();
    for (stat, value) in stats {
        match total.iter_mut().find(|(known, _)| known == stat) {
            Some((_, sum)) => *sum = sum.zip(*value).map(|(a, b)| a + b),
            None => total.push((*stat, *value)),
        }
    }
    total
}

#[derive(Deserialize)]
struct File {
    stats: HashMap<String, Stat>,
    effects: HashMap<String, Effect>,
}

#[derive(Deserialize)]
struct Effect {
    #[serde(skip)]
    name: String,
    params: HashMap<String, f32>,
    #[serde(deserialize_with = "by_id")]
    steps: HashMap<u64, Step>,
}

#[derive(Deserialize)]
struct Step {
    props: HashMap<String, Vec<Token>>,
    from: Option<String>,
    name: Option<u64>,
    /// Adds up with itself.
    #[serde(default)]
    stacks: bool,
}

/// Part of a formula, in reverse Polish notation.
#[derive(Deserialize)]
#[serde(untagged)]
enum Token {
    Number(f32),
    Name(String),
}

struct Table {
    /// By hash of the property's name.
    stats: HashMap<u64, Stat>,
    effects: HashMap<u64, Effect>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let file: File =
        serde_json::from_str(include_str!("../data/buffs.json")).expect("data/buffs.json");
    let stats = file.stats.iter();
    let effects = file.effects.into_iter().map(|(name, effect)| {
        let hash = hash(&name);
        (hash, Effect { name, ..effect })
    });
    Table {
        stats: stats.map(|(name, stat)| (hash(name), *stat)).collect(),
        effects: effects.collect(),
    }
});

type Names = HashMap<u64, String>;

/// English, French.
static NAMES: LazyLock<(Names, Names)> = LazyLock::new(|| {
    let names = |text| {
        let names: HashMap<String, String> = serde_json::from_str(text).expect("buffs.json");
        let names = names.into_iter();
        names
            .filter_map(|(id, name)| Some((id.parse().ok()?, name)))
            .collect()
    };
    (
        names(include_str!("../data/en/buffs.json")),
        names(include_str!("../data/fr/buffs.json")),
    )
});

fn step(effect: u64, step: u64) -> Option<(&'static Effect, &'static Step)> {
    let effect = TABLE.effects.get(&effect)?;
    Some((effect, effect.steps.get(&step)?))
}

/// What the packets say an effect changes: hashes of the properties, and amounts. Those
/// that change nothing are left out.
pub(crate) fn told(properties: impl Iterator<Item = (u64, f32)>) -> Stats {
    let stats = properties.filter(|(_, value)| *value != 0.0);
    let stats = stats.filter_map(|(name, value)| Some((*TABLE.stats.get(&name)?, Some(value))));
    tidy(stats.collect())
}

/// The damage bonus an effect adds itself, in `data/buffs.json`: the packets never tell it.
const UNTOLD: &str = "EffectDamageBonus";

/// The same from the game's data: what the packets can tell, and what they never do.
/// `param` gives the parameters known, by hash.
pub(crate) fn computed(
    effect: u64,
    number: u64,
    param: impl Fn(u64) -> Option<f32>,
) -> Option<[Stats; 2]> {
    let (effect, step) = step(effect, number)?;
    let value = |name: &str| param(hash(name)).or_else(|| effect.params.get(name).copied());
    let stats = |untold| {
        let props = step.props.iter();
        let props = props.filter(move |(name, _)| (*name == UNTOLD) == untold);
        let stats = props.filter_map(|(name, formula)| {
            let stat = *TABLE.stats.get(&hash(name))?;
            Some((stat, evaluate(formula, value)))
        });
        tidy(stats.filter(|(_, v)| *v != Some(0.0)).collect())
    };
    Some([stats(false), stats(true)])
}

/// Several properties can be one stat, such as each kind of Swirl.
fn tidy(mut stats: Stats) -> Stats {
    stats.sort_by_key(|(stat, _)| stat.key());
    stats.dedup();
    stats
}

/// `None` if a parameter is unknown.
fn evaluate(formula: &[Token], value: impl Fn(&str) -> Option<f32>) -> Option<f32> {
    let mut stack = Vec::new();
    for token in formula {
        let result = match token {
            Token::Number(number) => *number,
            Token::Name(name) => match name.as_str() {
                "ADD" | "SUB" | "MUL" | "DIV" => {
                    let (b, a): (f32, f32) = (stack.pop()?, stack.pop()?);
                    match name.as_str() {
                        "ADD" => a + b,
                        "SUB" => a - b,
                        "MUL" => a * b,
                        _ => a / b,
                    }
                }
                name => value(name)?,
            },
        };
        stack.push(result);
    }
    stack.pop().filter(|value| value.is_finite())
}

/// Whether this can be buffed or weakened in a way that matters here.
pub(crate) fn follows(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::Avatar(_) | Kind::Monster(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stat_has_a_key() {
        let reactions = Reaction::NAMED.map(Stat::ReactionDamage);
        let elements = ELEMENTS.map(Stat::ElementDamage);
        let resists = ELEMENTS.map(Stat::ElementResist);
        let plain = PLAIN.map(|(_, stat)| stat);
        for stat in [&reactions[..], &elements, &resists, &plain].concat() {
            assert_eq!(Stat::from_key(&stat.key()), Some(stat));
        }
    }

    #[test]
    fn names_bennetts_burst() {
        let bennett = hash("Avatar_Bennett_ElementalBurst_Gadget");
        let param = |name| {
            let known = [
                ("AttackUpRatio", 1.19),
                ("Bennett_WarmField_BaseAttack", 800.0),
            ];
            let mut known = known.into_iter();
            known.find(|(n, _)| hash(n) == name).map(|(_, v)| v)
        };
        assert_eq!(
            computed(bennett, 2, param),
            Some([vec![(Stat::Atk, Some(1.19 * 800.0))], vec![]])
        );
        // The amount depends on the character.
        assert_eq!(
            computed(bennett, 2, |_| None),
            Some([vec![(Stat::Atk, None)], vec![]])
        );
        let buff = Buff {
            at: 0,
            end: None,
            target: 1,
            number: 1,
            source: Source::Unattributed,
            effect: Some(bennett),
            step: 2,
            stats: Vec::new(),
        };
        assert_eq!(buff.origin(), Some(Origin::Burst));
        assert_eq!(buff.name(Lang::French), Some("Merveilleux voyage"));
    }

    #[test]
    fn every_origin_is_understood() {
        let steps = TABLE.effects.values().flat_map(|e| e.steps.values());
        for from in steps.filter_map(|step| step.from.as_deref()) {
            assert!(Origin::new(from).is_some(), "{from}");
        }
    }
}
