//! The effects of the game, from `data/buffs.json`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Deserialize;

use super::stat::{Attack, Bonus, Scope, Stat, element_bit, element_key, reaction_bit};
use super::{Lasts, Limits, Only, Stacks, Stats};
use crate::account::gear;
use crate::combat::origins::hash;
use crate::combat::{Hit, Kind};
use crate::ids::by_id;
use crate::lang::Lang;

/// What lasts less is a zone, which gives it again as long as the character is inside: that is
/// not when it will end.
const ZONE_MS: f32 = 3_000.;

/// The number of an enemy's first effect, without affixes. Checked on 13 kinds of enemies.
const FIRST_EFFECT: u64 = 2;

pub(super) static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let file: File = serde_json::from_str(include_str!("../../../../../data/buffs.json"))
        .expect("data/buffs.json");
    let stats = file.stats.iter();
    let effects = file.effects.into_iter().map(|(name, effect)| {
        let hash = hash(&name);
        (hash, Effect { name, ..effect })
    });
    let bits = |kinds: &Vec<Attack>| kinds.iter().fold(0, |bits, kind| bits | kind.bit());
    let attacks = file.attacks.iter();
    let attacks = attacks.map(|(name, kinds)| (hash(name), bits(kinds)));
    let gadgets = file.gadgets.iter().map(|(id, kinds)| (*id, bits(kinds)));
    let shields = file.shields.into_iter();
    let shields = shields.map(|(name, steps)| (hash(&name), ShieldSteps { name, ..steps }));
    let heals = file.heals.into_iter();
    let heals = heals.map(|(name, tags)| (hash(&name), (name, tags)));
    Table {
        enemies: file.enemies,
        stats: stats.map(|(name, stat)| (hash(name), *stat)).collect(),
        effects: effects.collect(),
        shields: shields.collect(),
        heals: heals.collect(),
        attacks: attacks.collect(),
        gadgets: gadgets.collect(),
    }
});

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
        names(include_str!("../../../../../data/en/buffs.json")),
        names(include_str!("../../../../../data/fr/buffs.json")),
    )
});

/// Character stats that amounts are worked out from: their numbers in the game.
const FIGHT_PROPS: [(&str, u64); 7] = [
    ("FIGHT_PROP_BASE_ATTACK", 4),
    ("FIGHT_PROP_CHARGE_EFFICIENCY", 23),
    ("FIGHT_PROP_HEAL_ADD", 26),
    ("FIGHT_PROP_ELEMENT_MASTERY", 28),
    ("FIGHT_PROP_MAX_HP", 2000),
    ("FIGHT_PROP_CUR_ATTACK", 2001),
    ("FIGHT_PROP_CUR_DEFENSE", 2002),
];

#[derive(Deserialize)]
pub(super) struct File {
    pub(super) enemies: Enemies,
    pub(super) stats: HashMap<String, Stat>,
    pub(super) effects: HashMap<String, Effect>,
    shields: HashMap<String, ShieldSteps>,
    heals: HashMap<String, Vec<String>>,
    pub(super) attacks: HashMap<String, Vec<Attack>>,
    #[serde(deserialize_with = "by_id")]
    pub(super) gadgets: HashMap<u64, Vec<Attack>>,
}

/// The steps of an effect that are a shield.
#[derive(Deserialize)]
pub(super) struct ShieldSteps {
    #[serde(skip)]
    name: String,
    #[serde(default)]
    team: Vec<u64>,
    #[serde(default)]
    own: Vec<u64>,
}

/// Who a shield protects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Whoever is on the field.
    Team,
    Own,
}

/// The game's internal name for an effect that puts a shield.
pub(crate) fn shield_name(effect: u64) -> Option<&'static str> {
    Some(&TABLE.shields.get(&effect)?.name)
}

pub(crate) fn shield(effect: u64, step: u64) -> Option<Reach> {
    let steps = TABLE.shields.get(&effect)?;
    if steps.team.contains(&step) {
        Some(Reach::Team)
    } else {
        steps.own.contains(&step).then_some(Reach::Own)
    }
}

/// The game's internal name for an effect that heals.
pub(crate) fn heal_name(effect: u64) -> Option<&'static str> {
    Some(&TABLE.heals.get(&effect)?.0)
}

/// Whether an effect has a heal with this tag.
pub(crate) fn heals_as(effect: u64, tag: &str) -> bool {
    let heal = TABLE.heals.get(&effect);
    heal.is_some_and(|(_, tags)| tags.iter().any(|own| own == tag))
}

/// The only effect that has a heal with this tag.
pub(crate) fn heal_tagged(tag: &str) -> Option<u64> {
    let mut found = TABLE.heals.keys().filter(|effect| heals_as(**effect, tag));
    let effect = found.next()?;
    found.next().is_none().then_some(*effect)
}

/// The enemies that change their own resistances: armour, stages...
#[derive(Deserialize)]
pub(super) struct Enemies {
    /// How many effects come first for each affix.
    #[serde(deserialize_with = "by_id")]
    affixes: HashMap<u64, u64>,
    /// What a monster always adds to the resistances that the game tells.
    #[serde(deserialize_with = "by_id")]
    always: HashMap<u64, HashMap<String, f32>>,
    /// Place in `configs`.
    #[serde(deserialize_with = "by_id")]
    monsters: HashMap<u64, usize>,
    configs: Vec<Config>,
}

/// In `gear::RESISTS` order.
pub(crate) fn lasting_resist(monster: u64, place: usize) -> f32 {
    let added = TABLE.enemies.always.get(&monster);
    let element = gear::RESISTS.get(place).map(|e| element_key(*e));
    added
        .zip(element)
        .and_then(|(added, element)| added.get(element).copied())
        .unwrap_or_default()
}

#[derive(Debug, Deserialize)]
pub(super) struct Config {
    /// How many steps each effect has, -1 if it is not known.
    pub(super) steps: Vec<i64>,
    #[serde(deserialize_with = "by_id")]
    pub(super) resists: HashMap<u64, String>,
}

/// Finds an enemy's effects from their numbers alone: the packets do not name those it
/// puts on itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OwnEffects {
    config: &'static Config,
    first: u64,
}

impl OwnEffects {
    pub(crate) fn new(monster: u64, affixes: &[u64]) -> Option<Self> {
        let enemies = &TABLE.enemies;
        let config = enemies.configs.get(*enemies.monsters.get(&monster)?)?;
        let before = affixes.iter().filter_map(|a| enemies.affixes.get(a));
        let first = FIRST_EFFECT + before.sum::<u64>();
        Some(Self { config, first })
    }

    /// Whether the game's data has such a step. If not, the numbers are not what we think.
    /// Those after the last effect that matters do not tell: the Iniquitous Baptist's are
    /// one lower from there on, for a reason we do not know.
    pub(crate) fn fits(self, number: u64, step: u64) -> bool {
        let Some(place) = number.checked_sub(self.first) else {
            return true;
        };
        if self.config.resists.keys().all(|last| place > *last) {
            return true;
        }
        let steps = self.config.steps.get(place as usize);
        steps.is_none_or(|steps| *steps < 0 || (step as i64) < *steps)
    }

    pub(crate) fn has(self, effect: u64) -> bool {
        self.config
            .resists
            .values()
            .any(|name| hash(name) == effect)
    }

    /// Hash of the effect's name, for those that change resistances.
    pub(crate) fn effect(self, number: u64) -> Option<u64> {
        let place = number.checked_sub(self.first)?;
        self.config.resists.get(&place).map(|name| hash(name))
    }
}

#[derive(Deserialize)]
pub(super) struct Effect {
    #[serde(skip)]
    pub(super) name: String,
    params: HashMap<String, f32>,
    #[serde(deserialize_with = "by_id")]
    pub(super) steps: HashMap<u64, Step>,
}

#[derive(Deserialize)]
pub(super) struct Step {
    props: HashMap<String, Vec<Token>>,
    pub(super) from: Option<String>,
    pub(super) name: Option<u64>,
    pub(super) icon: Option<String>,
    /// In seconds.
    pub(super) lasts: Option<Vec<Token>>,
    /// The step that gives this one again and again, and how long that one lasts.
    driver: Option<(u64, Vec<Token>)>,
    /// Adds up with itself.
    #[serde(default)]
    pub(super) stacks: bool,
    #[serde(default)]
    pub(super) bonuses: Vec<Given>,
}

impl Step {
    pub(super) fn raises_base(&self) -> bool {
        self.props.contains_key("Actor_BaseAttackDelta")
    }

    pub(super) fn given(&self, only: Only) -> Option<&Given> {
        self.bonuses.iter().find(|given| given.only() == Some(only))
    }
}

/// What an effect adds to the hits themselves: the packets never tell it.
#[derive(Deserialize)]
pub(super) struct Given {
    stat: Stat,
    value: Vec<Token>,
    /// The amount for each `value`, from 0.
    table: Option<Vec<f32>>,
    #[serde(default)]
    pub(super) attacks: Vec<Attack>,
    #[serde(default)]
    pub(super) elements: Vec<String>,
    #[serde(default)]
    reactions: Vec<String>,
    /// Only on the field, or only off it.
    pub(super) field: Option<bool>,
    /// Not for whoever gives it.
    #[serde(default)]
    others: bool,
    pub(super) count: Option<Vec<Token>>,
    #[serde(default)]
    pub(super) shared: bool,
    #[serde(default)]
    pub(super) on_cryo: bool,
    #[serde(default)]
    when: Vec<Test>,
    /// It needs something that the packets do not tell for sure: its amount is not told.
    #[serde(default)]
    unsure: bool,
    /// It depends on the enemy's HP, or on what is on it.
    #[serde(default)]
    enemy: bool,
    /// An effect that must be on the enemy, in one of these steps.
    pub(super) against: Option<(String, Vec<u64>)>,
    /// The effects that make the hits, and with which elements: any of them if it is empty.
    made_by: Option<HashMap<String, Vec<String>>>,
    /// The animations that make them too.
    #[serde(default)]
    events: Vec<String>,
    /// The reaction that must raise the hit.
    pub(super) boosted: Option<String>,
}

/// What a value of whoever has the bonus must be, against an amount of the effect.
#[derive(Deserialize)]
struct Test(Vec<Token>, Comparison, Vec<Token>);

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Comparison {
    Is,
    Above,
    AtLeast,
    Below,
    AtMost,
}

impl Comparison {
    fn holds(self, a: f32, b: f32) -> bool {
        match self {
            Self::Is => a == b,
            Self::Above => a > b,
            Self::AtLeast => a >= b,
            Self::Below => a < b,
            Self::AtMost => a <= b,
        }
    }
}

impl Given {
    /// One for each element when it is only about them, as for the stats of a character.
    pub(super) fn stats(&self) -> Option<Vec<Stat>> {
        let mut scope = Scope::default();
        for attack in &self.attacks {
            scope.attacks |= attack.bit();
        }
        for name in &self.elements {
            scope.elements |= element_bit(name)?;
        }
        for name in &self.reactions {
            scope.reactions |= reaction_bit(name)?;
        }
        Some(match self.stat {
            stat if scope == Scope::default() => vec![stat],
            Stat::Damage if scope.attacks == 0 && scope.reactions == 0 => {
                scope.elements().map(Stat::ElementDamage).collect()
            }
            stat => vec![Stat::Limited(Bonus::new(stat)?, scope)],
        })
    }

    pub(super) fn only(&self) -> Option<Only> {
        self.against
            .as_ref()
            .map(|_| Only::Against)
            .or_else(|| self.made_by.as_ref().map(|_| Only::SomeAttacks))
            .or_else(|| self.boosted.as_ref().map(|_| Only::Boosted))
            .or_else(|| self.enemy.then_some(Only::Enemy))
    }

    /// Whether one of its effects made this hit. When only the one that threw a projectile is
    /// told, its kind can still show that it is not the right one.
    pub(super) fn made(&self, hit: &Hit) -> bool {
        if hit.event.is_some() && self.events.iter().any(|e| Some(hash(e)) == hit.event) {
            return true;
        }
        let kinds = self.attacks.iter().fold(0, |bits, kind| bits | kind.bit());
        let made_by = self.made_by.iter().flatten();
        let mut made_by = made_by.filter(|(name, _)| Some(hash(name)) == hit.ability);
        (kinds == 0 || Attack::bits(hit) & kinds != 0)
            && made_by.any(|(_, elements)| {
                elements.is_empty() || elements.iter().any(|e| e == element_key(hit.element))
            })
    }

    fn uses(&self, param: u64) -> bool {
        let tokens = self.value.iter().chain(self.count.iter().flatten());
        let tests = self.when.iter().flat_map(|Test(a, _, b)| a.iter().chain(b));
        let mut names = tokens.chain(tests).filter_map(|token| match token {
            Token::Name(name) => Some(name),
            Token::Number(_) => None,
        });
        names.any(|name| hash(name) == param)
    }
}

/// Part of a formula, in reverse Polish notation.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Token {
    Number(f32),
    Name(String),
}

pub(super) struct Table {
    pub(super) enemies: Enemies,
    pub(super) stats: HashMap<u64, Stat>,
    pub(super) effects: HashMap<u64, Effect>,
    shields: HashMap<u64, ShieldSteps>,
    /// The name of each effect that heals, and the tags that the packet repeats.
    heals: HashMap<u64, (String, Vec<String>)>,
    /// The kinds of attacks each effect makes, as bits.
    pub(super) attacks: HashMap<u64, u8>,
    /// The same for projectiles and summons, by the game's type of object.
    pub(super) gadgets: HashMap<u64, u8>,
}

pub(super) type Names = HashMap<u64, String>;

pub(super) fn names(lang: Lang) -> &'static Names {
    match lang {
        Lang::English => &NAMES.0,
        Lang::French => &NAMES.1,
    }
}

pub(super) fn step(effect: u64, step: u64) -> Option<(&'static Effect, &'static Step)> {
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

/// The same from the game's data. `param` gives the parameters known, by hash.
pub(crate) fn computed(
    effect: u64,
    number: u64,
    param: impl Fn(u64) -> Option<f32>,
) -> Option<Stats> {
    let (effect, step) = step(effect, number)?;
    let value = |name: &str| param(hash(name)).or_else(|| effect.params.get(name).copied());
    let stats = step.props.iter().filter_map(|(name, formula)| {
        let stat = *TABLE.stats.get(&hash(name))?;
        Some((stat, evaluate(formula, value)))
    });
    let stats = stats.filter(|(_, value)| *value != Some(0.0));
    Some(tidy(stats.collect()))
}

pub(crate) fn driver(effect: u64, number: u64) -> Option<u64> {
    let (_, step) = step(effect, number)?;
    step.driver.as_ref().map(|(driver, _)| *driver)
}

/// Until when an effect put on now lasts, if the game's data tells. `started` tells when
/// another step of the same effect was put on: Furina's burst gives its bonus again each time
/// it changes, but ends with the step that does so.
pub(crate) fn lasts(
    effect: u64,
    number: u64,
    at: i64,
    param: impl Fn(u64) -> Option<f32>,
    started: impl Fn(u64) -> Option<(i64, Option<Lasts>)>,
) -> Option<Lasts> {
    let (effect, step) = step(effect, number)?;
    let value = |name: &str| param(hash(name)).or_else(|| effect.params.get(name).copied());
    let lasts = |from: i64, formula: &[Token]| {
        let ms = evaluate(formula, value)? * 1000.;
        let until = from + ms as i64;
        (ms >= ZONE_MS).then_some(Lasts::new(from, until))
    };
    let running = |lasts: &Lasts| lasts.until > at;
    let driver = step.driver.as_ref();
    let driver = driver.and_then(|(driver, formula)| {
        let (from, timer) = started(*driver)?;
        let known = lasts(from, formula);
        let timer = timer.filter(running);
        let timer = timer.map(|timer| known.map_or(timer, |known| known.retold(timer)));
        timer.or_else(|| known.filter(running))
    });
    driver.or_else(|| lasts(at, step.lasts.as_ref()?).filter(running))
}

/// Where the amounts of a bonus come from, by hash of their name.
pub(crate) trait Known {
    fn param(&self, name: u64) -> Option<f32>;
    /// A value of whoever has the bonus.
    fn theirs(&self, name: u64) -> Option<f32>;
    /// When the game last told this parameter.
    fn told_at(&self, name: u64) -> Option<i64>;
}

/// What a step adds to the hits themselves, sorted by what limits it. `own` when it is on
/// whoever gives it. `since`: when a count starts, if the game does not tell.
pub(crate) fn bonuses(
    effect: u64,
    number: u64,
    since: i64,
    own: bool,
    known: &impl Known,
) -> Vec<(Stats, Limits)> {
    let mut sorted: Vec<(Stats, Limits)> = Vec::new();
    let Some((effect, step)) = step(effect, number) else {
        return sorted;
    };
    let value = |name: &str| {
        let param = known.param(hash(name));
        param.or_else(|| effect.params.get(name).copied())
    };
    for given in &step.bonuses {
        // `None` when an amount that the test needs is not known.
        let passes = |Test(a, comparison, b): &Test| {
            let a = evaluate(a, |name| known.theirs(hash(name)))?;
            Some(comparison.holds(a, evaluate(b, value)?))
        };
        let tests: Vec<_> = given.when.iter().map(passes).collect();
        if tests.contains(&Some(false)) {
            continue;
        }
        let (amount, level) = match &given.table {
            // The game counts on whoever has the bonus.
            Some(table) => {
                let level = evaluate(&given.value, |name| known.theirs(hash(name)));
                let level = level.map(|level| level.round() as u32);
                let amount = level.and_then(|level| table.get(level as usize).copied());
                (amount, level)
            }
            None => (evaluate(&given.value, value), None),
        };
        // Some are there without the talent that sets their amount.
        let none = amount == Some(0.0);
        let amount = amount.filter(|_| !given.unsure && !tests.contains(&None));
        let stacks = given.count.as_ref().map(|count| Stacks {
            count: evaluate(count, value).map(|count| count.round() as u32),
            shared: given.shared,
            since: match &count[..] {
                [Token::Name(name)] => known.told_at(hash(name)).unwrap_or(since),
                _ => since,
            },
        });
        let only = given.only();
        let nothing = none
            || amount.is_none() && only.is_some()
            || stacks.is_some_and(|s| s.count == Some(0));
        if nothing || (own && given.others) {
            continue;
        }
        let stats = given.stats().unwrap_or_default();
        let stats = stats.into_iter().map(|stat| (stat, amount));
        let limits = Limits {
            on_field: given.field,
            stacks,
            level,
            on_cryo: given.on_cryo,
            only,
        };
        match sorted.iter_mut().find(|(_, known)| *known == limits) {
            Some((known, _)) => {
                // Without its amount, one of several steps is like another.
                for stat in stats {
                    if stat.1.is_some() || !known.contains(&stat) {
                        known.push(stat);
                    }
                }
            }
            None => sorted.push((stats.collect(), limits)),
        }
    }
    sorted
}

pub(crate) fn has_bonuses(effect: u64, number: u64) -> bool {
    step(effect, number).is_some_and(|(_, step)| !step.bonuses.is_empty())
}

pub(crate) fn is_resonance(effect: u64, number: u64) -> bool {
    let from = step(effect, number).and_then(|(_, step)| step.from.as_deref());
    from == Some("resonance")
}

pub(crate) fn depends(effect: u64, number: u64, param: u64) -> bool {
    let step = step(effect, number).map(|(_, step)| step);
    step.is_some_and(|step| step.bonuses.iter().any(|given| given.uses(param)))
}

pub(crate) static MASTERY: LazyLock<u64> = LazyLock::new(|| hash("FIGHT_PROP_ELEMENT_MASTERY"));

/// Whether this is the energy that a burst needs, for Raiden Shogun's skill.
pub(crate) fn is_burst_energy(name: u64) -> bool {
    static NAME: LazyLock<u64> = LazyLock::new(|| hash("_ABILITY_Shougun_LocalAvatarEnergy"));
    name == *NAME
}

pub(crate) fn fight_prop(param: u64) -> Option<u64> {
    let mut props = FIGHT_PROPS.into_iter();
    props
        .find(|(name, _)| hash(name) == param)
        .map(|(_, id)| id)
}

fn tidy(mut stats: Stats) -> Stats {
    stats.sort_by_key(|(stat, _)| stat.key());
    stats.dedup();
    stats
}

/// `None` if a parameter is unknown.
pub(crate) fn evaluate(formula: &[Token], value: impl Fn(&str) -> Option<f32>) -> Option<f32> {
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

pub(crate) fn is_cryo(effect: u64) -> bool {
    static NAMES: LazyLock<[u64; 2]> =
        LazyLock::new(|| ["ElementAbility_Ice", "ElementAbility_Freeze"].map(hash));
    NAMES.contains(&effect)
}

pub(crate) fn uses_event(event: u64) -> bool {
    static EVENTS: LazyLock<HashSet<u64>> = LazyLock::new(|| {
        let steps = TABLE.effects.values().flat_map(|e| e.steps.values());
        let events = steps
            .flat_map(|s| &s.bonuses)
            .flat_map(|given| &given.events);
        events.map(|event| hash(event)).collect()
    });
    EVENTS.contains(&event)
}

pub(crate) fn follows(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::Avatar(_) | Kind::Monster(_)))
}
