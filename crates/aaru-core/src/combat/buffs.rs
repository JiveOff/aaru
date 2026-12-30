//! What the effects put on characters and enemies change, see `data/buffs.json`.
//!
//! The packets name the effect, its caster and its target. When the two differ, they also
//! give what it changes and by how much; otherwise, it is worked out from the game's data.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::account::gear;
use crate::combat::origins::{self, hash};
use crate::combat::reactions::Reaction;
use crate::combat::{Element, EntityId, Fight, Hit, Kind, Source};
use crate::ids::by_id;
use crate::lang::Lang;

/// Some effects are taken off and put back at once, every second for example: a gap this
/// short is not one.
const BLINK_MS: i64 = 300;

/// The hit that uses up a bonus is told up to 93 ms after the end of that bonus.
const LAST_HIT_MS: i64 = 150;

/// What lasts less is a zone, which gives it again as long as the character is inside: that is
/// not when it will end.
const ZONE_MS: f32 = 3_000.;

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
    /// What the whole damage of a reaction is multiplied by.
    ReactionMultiplier(Reaction),
    /// Damage added to a hit, before what multiplies it.
    FlatDamage,
    /// Only for some hits.
    Limited(Bonus, Scope),
}

/// What a bonus for some hits only can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bonus {
    Damage,
    FlatDamage,
    CritRate,
    CritDamage,
}

impl Bonus {
    fn new(stat: Stat) -> Option<Self> {
        Some(match stat {
            Stat::Damage => Self::Damage,
            Stat::FlatDamage => Self::FlatDamage,
            Stat::CritRate => Self::CritRate,
            Stat::CritDamage => Self::CritDamage,
            _ => return None,
        })
    }

    /// The same for every hit.
    pub fn stat(self) -> Stat {
        match self {
            Self::Damage => Stat::Damage,
            Self::FlatDamage => Stat::FlatDamage,
            Self::CritRate => Stat::CritRate,
            Self::CritDamage => Stat::CritDamage,
        }
    }
}

/// The kinds of attacks, as the game sorts them for the bonuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Attack {
    Normal,
    Charged,
    Plunge,
    Skill,
    Burst,
    /// None of these: reactions, passives, weapons...
    Other,
}

impl Attack {
    /// All but the last.
    const NAMED: [(&str, Self); 5] = [
        ("normal", Self::Normal),
        ("charged", Self::Charged),
        ("plunge", Self::Plunge),
        ("skill", Self::Skill),
        ("burst", Self::Burst),
    ];

    /// "normal", as in the fight format.
    pub fn key(self) -> Option<&'static str> {
        let named = Self::NAMED.into_iter().find(|(_, attack)| *attack == self);
        named.map(|(name, _)| name)
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }

    /// What a hit can be: several when we cannot tell.
    fn bits(hit: &Hit) -> u8 {
        // For a projectile, the effect is the one that threw it.
        let thrown = hit.gadget.and_then(|gadget| TABLE.gadgets.get(&gadget));
        let known = thrown.or_else(|| TABLE.attacks.get(&hit.ability?));
        known.copied().unwrap_or_else(|| match hit.origin {
            origins::Origin::Attack => {
                Self::Normal.bit() | Self::Charged.bit() | Self::Plunge.bit()
            }
            origins::Origin::Skill => Self::Skill.bit(),
            origins::Origin::Burst => Self::Burst.bit(),
            _ => Self::Other.bit(),
        })
    }
}

/// The hits a bonus is for: any of these attacks, with any of these elements. Bits, in
/// `Attack::ALL` and `ELEMENTS` order; 0 does not limit anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Scope {
    attacks: u8,
    elements: u8,
}

impl Scope {
    /// "normal+charged:hydro+cryo", either part empty if it limits nothing.
    fn key(self) -> String {
        let attacks: Vec<_> = self.attacks().filter_map(Attack::key).collect();
        let elements: Vec<_> = self.elements().map(element_key).collect();
        format!("{}:{}", attacks.join("+"), elements.join("+"))
    }

    fn from_key(key: &str) -> Option<Self> {
        let (attacks, elements) = key.split_once(':')?;
        let mut scope = Self::default();
        for name in attacks.split('+').filter(|name| !name.is_empty()) {
            let (_, attack) = Attack::NAMED.iter().find(|(known, _)| *known == name)?;
            scope.attacks |= attack.bit();
        }
        for name in elements.split('+').filter(|name| !name.is_empty()) {
            scope.elements |= element_bit(name)?;
        }
        Some(scope)
    }

    /// Empty when it is for all of them.
    pub fn attacks(self) -> impl Iterator<Item = Attack> {
        let named = Attack::NAMED.into_iter().map(|(_, attack)| attack);
        named.filter(move |attack| self.attacks & attack.bit() != 0)
    }

    /// Empty when it is for all of them.
    pub fn elements(self) -> impl Iterator<Item = Element> {
        let all = ELEMENTS.into_iter().enumerate();
        all.filter(move |(i, _)| self.elements & (1 << i) != 0)
            .map(|(_, element)| element)
    }

    /// Only when we are sure.
    fn includes(self, hit: &Hit) -> bool {
        let attack = self.attacks == 0 || Attack::bits(hit) & !self.attacks == 0;
        attack && (self.elements == 0 || self.elements().any(|e| e == hit.element))
    }
}

const PLAIN: [(&str, Stat); 17] = [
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
    ("flat_damage", Stat::FlatDamage),
    ("resist", Stat::Resist),
];

fn element_bit(key: &str) -> Option<u8> {
    let place = ELEMENTS.iter().position(|e| element_key(*e) == key)?;
    Some(1 << place)
}

pub(crate) fn element_key(element: Element) -> &'static str {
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
            Self::ReactionMultiplier(reaction) => {
                format!("{}_multiplier", reaction.key().unwrap_or("unknown"))
            }
            Self::Limited(bonus, scope) => format!("{}:{}", bonus.stat().key(), scope.key()),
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
        if let Some((bonus, scope)) = key.split_once(':') {
            let bonus = Bonus::new(Self::from_key(bonus)?)?;
            return Some(Self::Limited(bonus, Scope::from_key(scope)?));
        }
        let (name, kind) = key.rsplit_once('_')?;
        let element = || ELEMENTS.into_iter().find(|e| element_key(*e) == name);
        match kind {
            "damage" => element().map(Self::ElementDamage),
            "resist" => element().map(Self::ElementResist),
            "reaction" => Reaction::from_key(name).map(Self::ReactionDamage),
            "multiplier" => Reaction::from_key(name).map(Self::ReactionMultiplier),
            _ => None,
        }
    }

    /// What it changes, and for which hits.
    pub fn parts(self) -> (Self, Scope) {
        match self {
            Self::Limited(bonus, scope) => (bonus.stat(), scope),
            stat => (stat, Scope::default()),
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
        matches!(
            self,
            Self::Atk
                | Self::Hp
                | Self::Def
                | Self::Mastery
                | Self::FlatDamage
                | Self::Limited(Bonus::FlatDamage, _)
        )
    }

    /// Whether it may matter to a hit: another element's bonus does not.
    fn concerns(self, hit: &Hit) -> bool {
        match self {
            Self::ElementDamage(own) | Self::ElementResist(own) => own == hit.element,
            Self::ReactionMultiplier(Reaction::StellarConduct) => {
                matches!(hit.element, Element::Cryo | Element::Electro)
            }
            Self::Limited(_, scope) => scope.includes(hit),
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
    /// For what an effect adds to the hits themselves, not to a stat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bonus: Option<Limits>,
    /// Only while it is followed, not in the saved fights.
    #[serde(skip)]
    pub lasts: Option<Lasts>,
}

/// How long an effect was given for: the packets do not tell, the game's data does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lasts {
    pub from: i64,
    pub until: i64,
}

/// When a bonus applies, besides the kind of hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// Only on the field, or only off it.
    pub on_field: Option<bool>,
    pub stacks: Option<Stacks>,
    /// Stacks of a field, when they set the amounts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// Only on enemies with Cryo or Frozen on them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on_cryo: bool,
    /// Details in `data/buffs.json`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<Only>,
}

/// The hits a bonus is for, when their kind is not enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Only {
    /// On enemies under another effect.
    Against,
    /// Made by some effects of the character.
    SomeAttacks,
    /// Raised by a reaction.
    Boosted,
}

impl Only {
    /// "some_attacks", as in the saved fights and the fight format.
    pub fn key(self) -> &'static str {
        match self {
            Self::Against => "against",
            Self::SomeAttacks => "some_attacks",
            Self::Boosted => "boosted",
        }
    }
}

/// Each hit takes one. The packets give the number at the start, not each one used.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stacks {
    /// `None` if it is not known.
    pub count: Option<u32>,
    /// The whole team takes from the same ones.
    pub shared: bool,
    /// When they were given.
    pub since: i64,
}

impl Stacks {
    /// A team gets the same ones a few milliseconds apart.
    fn same(self, other: Self) -> bool {
        (self.count, self.shared) == (other.count, other.shared)
            && (self.since - other.since).abs() <= BLINK_MS
    }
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
            && self.bonus == other.bonus
    }

    pub fn origin(&self) -> Option<Origin> {
        Origin::new(self.known()?.from.as_deref()?)
    }

    /// The game's internal name for the effect.
    pub fn ability(&self) -> Option<&'static str> {
        let effect = TABLE.effects.get(&self.effect?)?;
        Some(&effect.name)
    }

    /// Name of the talent's image on the site, see `images::TALENTS`.
    pub fn talent_image(&self) -> Option<&'static str> {
        self.known()?.icon.as_deref()
    }

    pub fn on_field(&self) -> Option<bool> {
        self.bonus?.on_field
    }

    /// Share and milliseconds left. `None` too when it goes on after its end: it was given
    /// again without a word.
    pub(crate) fn time_left(&self, now: i64) -> Option<(f32, i64)> {
        let Lasts { from, until } = self.lasts?;
        let left = until - now;
        (left > 0).then(|| ((left as f32 / (until - from) as f32).min(1.), left))
    }

    /// Whether both come from the same talent, weapon or set of the same character.
    pub(crate) fn comes_with(&self, other: &Self) -> bool {
        self.family() == other.family()
    }

    fn family(&self) -> impl PartialEq + use<> {
        let step = self.known().filter(|step| step.name.is_some());
        let named = step.map(|step| (step.name, step.from.as_deref()));
        (self.source, named.ok_or(self.effect))
    }

    pub fn stacks(&self) -> Option<Stacks> {
        self.bonus?.stacks
    }

    /// The talent that an enemy must be under, for `Only::Against`.
    pub fn against(&self, lang: Lang) -> Option<&'static str> {
        let (effect, steps) = self.known()?.given(Only::Against)?.against.as_ref()?;
        let (_, step) = step(hash(effect), *steps.first()?)?;
        names(lang).get(&step.name?).map(String::as_str)
    }

    fn known(&self) -> Option<&'static Step> {
        step(self.effect?, self.step).map(|(_, step)| step)
    }

    /// Name of the talent, weapon, set or reaction it comes from.
    pub fn name(&self, lang: Lang) -> Option<&'static str> {
        names(lang).get(&self.known()?.name?).map(String::as_str)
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
        before.lasts = buff.lasts;
    } else {
        buffs.push(buff);
    }
}

/// Adds what was put on someone while a fight was thought to be over, and still is there.
pub(crate) fn catch_up(buffs: &mut Vec<Buff>, now: Vec<Buff>) {
    for buff in now {
        let known = |b: &Buff| b.end.is_none() && b.number == buff.number && b.same(&buff);
        if !buffs.iter().any(known) {
            start(buffs, buff);
        }
    }
}

/// An effect can be there several times: what it changes, and each of its bonuses.
pub(crate) fn end(buffs: &mut [Buff], target: EntityId, number: u64, at: i64) {
    for buff in running(buffs, target, number) {
        buff.end = Some(at);
    }
}

/// Only its bonuses, before others take their place.
pub(crate) fn end_bonuses(buffs: &mut [Buff], target: EntityId, number: u64, at: i64) {
    for buff in running(buffs, target, number).filter(|b| b.bonus.is_some()) {
        buff.end = Some(at);
    }
}

fn running(buffs: &mut [Buff], target: EntityId, number: u64) -> impl Iterator<Item = &mut Buff> {
    let same = move |b: &&mut Buff| (b.target, b.number, b.end) == (target, number, None);
    buffs.iter_mut().filter(same)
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
    /// Only counts while its holder is on the field, or off it.
    pub on_field: Option<bool>,
    /// How many hits it is for, if that is limited.
    pub hits: Option<u32>,
    /// The most stacks of its field.
    pub level: Option<u32>,
    /// Only counts on enemies with Cryo or Frozen on them.
    pub on_cryo: bool,
    /// Not told behind a hit.
    pub only: Option<Only>,
    /// Start and end, in order and apart from each other.
    pub spans: Vec<(i64, i64)>,
}

impl Line<'_> {
    /// It only lowers stats: a debuff when it is on a character.
    pub fn lowers(&self) -> bool {
        let lower = |(_, value): &(Stat, Option<f32>)| value.is_some_and(|value| value < 0.0);
        self.stats.iter().all(lower)
    }
}

impl Fight {
    /// Everything put on `target`, from the opening up to `end`: first what others gave,
    /// then its own. Amounts are the highest reached.
    pub fn buff_lines(&self, target: EntityId, end: i64) -> Vec<Line<'_>> {
        let start = self.opening().unwrap_or_default();
        let on = self.buffs.iter().filter(|b| b.target == target);
        let on = on.filter(|b| b.at < end && b.end.is_none_or(|end| end > start));
        let mut lines = group(on, |b| {
            let over = b.end.map_or(end, |over| over.min(end));
            let over = self.used_up(b).map_or(over, |used| used.min(over));
            self.presence(b, b.at.max(start), over)
        });
        // It may never have been on the field, or off it, when it had to.
        lines.retain(|line| !line.spans.is_empty());
        lines
    }

    /// The parts of this time when a buff counts, for one that needs its holder to be on
    /// the field or off it.
    fn presence(&self, buff: &Buff, start: i64, end: i64) -> Vec<(i64, i64)> {
        let Some(wanted) = buff.bonus.and_then(|b| b.on_field) else {
            return vec![(start, end)];
        };
        let next = self.field.iter().skip(1).map(|(at, _)| *at);
        let turns = self.field.iter().zip(next.chain([i64::MAX]));
        let turns = turns.filter(|((_, active), _)| (*active == buff.target) == wanted);
        let turns = turns.map(|((from, _), to)| (start.max(*from), end.min(to)));
        turns.filter(|(from, to)| from < to).collect()
    }

    /// An enemy's resistances at that time, in `gear::RESISTS` order: what the server told
    /// when it appeared, then what every effect on it changes. Those with an amount we do
    /// not know are left out.
    pub fn resists(&self, enemy: EntityId, at: i64) -> Option<[f32; 8]> {
        let mut values = self.enemies.get(&enemy)?.resists?;
        let active = self.buffs.iter();
        let active = active.filter(|b| b.target == enemy && b.is_active(at));
        for (stat, value) in active.flat_map(|b| &b.stats) {
            let element = gear::RESISTS.iter().position(|e| match stat {
                Stat::ElementResist(element) => element == e,
                _ => false,
            });
            if let Some(element) = element {
                values[element] += value.unwrap_or_default();
            }
        }
        Some(values)
    }

    /// What was changing the attacker's stats, then the enemy's, when a hit landed. The
    /// game sometimes keeps the stats of the moment when the attack was made: the packets
    /// do not tell.
    pub fn hit_buffs(&self, hit: &Hit) -> [Vec<Line<'_>>; 2] {
        let on = |target, matters: fn(Stat) -> bool| {
            let active = self.buffs.iter();
            let active = active.filter(|b| match b.bonus {
                Some(_) => b.target == target && self.gives(b, hit),
                None => b.target == target && b.is_active(hit.at),
            });
            let mut lines = group(active, |b| vec![(b.at, b.end.unwrap_or(i64::MAX))]);
            for line in &mut lines {
                // For some attacks, the kind of the hit is already known.
                let sure = line.only == Some(Only::SomeAttacks);
                line.stats
                    .retain(|(stat, _)| matters(*stat) && (sure || stat.concerns(hit)));
                // This hit is one of them.
                line.only = None;
            }
            lines.retain(|line| !line.stats.is_empty());
            lines
        };
        [
            on(hit.owner, |stat| !stat.is_resist()),
            on(hit.target, Stat::protects),
        ]
    }

    /// Whether a bonus was for this hit: the right kind, and hits left.
    pub fn gives(&self, buff: &Buff, hit: &Hit) -> bool {
        if !self.reaches(buff, hit) {
            return false;
        }
        let Some(stacks) = buff.stacks() else {
            return true;
        };
        self.takers(buff, stacks).is_some_and(|t| t.contains(&hit))
    }

    /// The same, whatever was used before.
    fn reaches(&self, buff: &Buff, hit: &Hit) -> bool {
        let on_field = buff.bonus.and_then(|b| b.on_field);
        buff.target == hit.owner
            && (hit.on_cryo || !buff.bonus.is_some_and(|b| b.on_cryo))
            && (buff.is_active(hit.at) || self.took_the_last(buff, hit))
            && self.is_for(buff, hit)
            && on_field.is_none_or(|wanted| {
                let known = self.field.partition_point(|(at, _)| *at <= hit.at);
                let active = known.checked_sub(1).map(|last| self.field[last].1);
                active.is_some_and(|active| (active == hit.owner) == wanted)
            })
    }

    fn is_for(&self, buff: &Buff, hit: &Hit) -> bool {
        let Some(only) = buff.bonus.and_then(|b| b.only) else {
            return buff.stats.iter().any(|(stat, _)| stat.concerns(hit));
        };
        let Some(given) = buff.known().and_then(|step| step.given(only)) else {
            return false;
        };
        let concerns = || buff.stats.iter().any(|(stat, _)| stat.concerns(hit));
        match only {
            Only::Against => {
                let under = |(name, steps): &(String, Vec<u64>)| {
                    let effect = Some(hash(name));
                    let on = self.buffs.iter().filter(|b| b.target == hit.target);
                    let mut on = on.filter(|b| b.effect == effect && steps.contains(&b.step));
                    on.any(|b| b.is_active(hit.at))
                };
                concerns() && given.against.as_ref().is_some_and(under)
            }
            Only::Boosted => {
                let reaction = hit.boost.and_then(Reaction::key);
                concerns() && reaction.is_some() && reaction == given.boosted.as_deref()
            }
            Only::SomeAttacks => given.made(hit),
        }
    }

    /// The game can take a limited bonus off just before it tells the hit that used it up.
    /// If the bonus was given again in between, the hit is for the new one.
    fn took_the_last(&self, buff: &Buff, hit: &Hit) -> bool {
        let since = hit.at - LAST_HIT_MS;
        buff.stacks().is_some()
            && buff.end.is_some_and(|end| (since..=hit.at).contains(&end))
            && !self.buffs.iter().any(|b| {
                (b.target, b.effect, b.step) == (buff.target, buff.effect, buff.step)
                    && b.at > buff.at
                    && b.is_active(hit.at)
            })
    }

    /// The hits a limited bonus was for, in order. `None` if their number is not known.
    fn takers<'a>(&'a self, buff: &Buff, stacks: Stacks) -> Option<Vec<&'a Hit>> {
        // Shared by the team, or put back on the same character before the end.
        let given = self.buffs.iter().filter(|b| {
            (b.source, b.effect, b.step) == (buff.source, buff.effect, buff.step)
                && b.stacks().is_some_and(|other| other.same(stacks))
                && (stacks.shared || b.target == buff.target)
        });
        let given: Vec<&Buff> = given.collect();
        let first = given.iter().filter_map(|b| b.stacks()).map(|s| s.since);
        let first = first.min().unwrap_or(stacks.since);
        let ends = given.iter().map(|b| b.end.unwrap_or(i64::MAX));
        let last = ends.max().unwrap_or(i64::MAX).saturating_add(LAST_HIT_MS);
        let during = |hits: &'a [Hit]| {
            let from = hits.partition_point(|h| h.at < first);
            let to = hits.partition_point(|h| h.at <= last);
            &hits[from..to.max(from)]
        };
        let hits = during(&self.hits);
        // A shield that takes only a part of a hit leaves the rest in the other list.
        let whole = during(&self.absorbed).iter().filter(|h| {
            let from = hits.partition_point(|other| other.at < h.at);
            let mut others = hits[from..].iter().take_while(|other| other.at == h.at);
            !others.any(|other| (other.attacker, other.target) == (h.attacker, h.target))
        });
        let hits = hits.iter().chain(whole);
        let mut takers: Vec<&Hit> = hits
            .filter(|h| given.iter().any(|b| self.reaches(b, h)))
            .collect();
        takers.sort_by_key(|h| h.at);
        takers.truncate(stacks.count? as usize);
        Some(takers)
    }

    /// Share of the hits of a limited bonus that are left.
    pub(crate) fn hits_left(&self, buff: &Buff) -> Option<f32> {
        let stacks = buff.stacks()?;
        let used = self.takers(buff, stacks)?.len() as f32;
        Some(1. - used / stacks.count? as f32)
    }

    /// When the last hit of a limited bonus was used.
    pub fn used_up(&self, buff: &Buff) -> Option<i64> {
        let stacks = buff.stacks()?;
        let takers = self.takers(buff, stacks)?;
        let last = takers
            .last()
            .filter(|_| Some(takers.len() as u32) == stacks.count);
        last.map(|h| h.at)
    }
}

/// `spans` tells when each one counts.
fn group<'a>(
    buffs: impl Iterator<Item = &'a Buff>,
    spans: impl Fn(&Buff) -> Vec<(i64, i64)>,
) -> Vec<Line<'a>> {
    let mut lines: Vec<Vec<&Buff>> = Vec::new();
    for buff in buffs {
        let key = |b: &Buff| {
            (
                b.family(),
                b.on_field(),
                b.bonus.and_then(|bonus| bonus.only),
            )
        };
        match lines.iter_mut().find(|line| key(line[0]) == key(buff)) {
            Some(line) => line.push(buff),
            None => lines.push(vec![buff]),
        }
    }
    let own = |line: &Vec<&Buff>| line[0].source.entity() == Some(line[0].target);
    lines.sort_by_key(|line| (own(line), line[0].at));
    let lines = lines.into_iter().map(|buffs| {
        let mut parts: Vec<(i64, i64)> = buffs.iter().flat_map(|b| spans(b)).collect();
        parts.sort_unstable();
        let mut spans: Vec<(i64, i64)> = Vec::new();
        for (at, end) in parts {
            match spans.last_mut() {
                Some(last) if at - last.1 <= BLINK_MS => last.1 = last.1.max(end),
                _ => spans.push((at, end)),
            }
        }
        let mut stats = Stats::new();
        let mut moments: Vec<(i64, Stats)> = Vec::new();
        for buff in &buffs {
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
            on_field: buffs[0].bonus.and_then(|b| b.on_field),
            hits: buffs.iter().filter_map(|b| b.stacks()?.count).max(),
            level: buffs.iter().filter_map(|b| b.bonus?.level).max(),
            on_cryo: buffs[0].bonus.is_some_and(|b| b.on_cryo),
            only: buffs[0].bonus.and_then(|b| b.only),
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
    enemies: Enemies,
    stats: HashMap<String, Stat>,
    effects: HashMap<String, Effect>,
    attacks: HashMap<String, Vec<Attack>>,
    #[serde(deserialize_with = "by_id")]
    gadgets: HashMap<u64, Vec<Attack>>,
}

/// The enemies that change their own resistances: armour, stages...
#[derive(Deserialize)]
struct Enemies {
    /// How many effects come first for each affix.
    #[serde(deserialize_with = "by_id")]
    affixes: HashMap<u64, u64>,
    /// Place in `configs`.
    #[serde(deserialize_with = "by_id")]
    monsters: HashMap<u64, usize>,
    configs: Vec<Config>,
}

#[derive(Debug, Deserialize)]
struct Config {
    /// How many steps each effect has, -1 if it is not known.
    steps: Vec<i64>,
    /// The effects that matter here, by place.
    #[serde(deserialize_with = "by_id")]
    resists: HashMap<u64, String>,
}

/// The number of an enemy's first effect, without affixes. Checked on 13 kinds of enemies.
const FIRST_EFFECT: u64 = 2;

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
    /// Image of the talent.
    icon: Option<String>,
    /// In seconds.
    lasts: Option<Vec<Token>>,
    /// The step that gives this one again and again, and how long that one lasts.
    driver: Option<(u64, Vec<Token>)>,
    /// Adds up with itself.
    #[serde(default)]
    stacks: bool,
    #[serde(default)]
    bonuses: Vec<Given>,
}

impl Step {
    fn given(&self, only: Only) -> Option<&Given> {
        self.bonuses.iter().find(|given| given.only() == Some(only))
    }
}

/// What an effect adds to the hits themselves: the packets never tell it.
#[derive(Deserialize)]
struct Given {
    stat: Stat,
    value: Vec<Token>,
    /// The amount for each `value`, from 0.
    table: Option<Vec<f32>>,
    #[serde(default)]
    attacks: Vec<Attack>,
    #[serde(default)]
    elements: Vec<String>,
    /// Only on the field, or only off it.
    field: Option<bool>,
    /// Not for whoever gives it.
    #[serde(default)]
    others: bool,
    /// How many hits it is for.
    count: Option<Vec<Token>>,
    #[serde(default)]
    shared: bool,
    #[serde(default)]
    on_cryo: bool,
    /// What a value of whoever has it must be. It is 0 until the game tells it.
    when: Option<(String, f32)>,
    /// An effect that must be on the enemy, in one of these steps.
    against: Option<(String, Vec<u64>)>,
    /// The effects that make the hits, and with which elements: any of them if it is empty.
    made_by: Option<HashMap<String, Vec<String>>>,
    /// The animations that make them too.
    #[serde(default)]
    events: Vec<String>,
    /// The reaction that must raise the hit.
    boosted: Option<String>,
}

impl Given {
    /// One for each element when it is only about them, as for the stats of a character.
    fn stats(&self) -> Option<Vec<Stat>> {
        let mut scope = Scope::default();
        for attack in &self.attacks {
            scope.attacks |= attack.bit();
        }
        for name in &self.elements {
            scope.elements |= element_bit(name)?;
        }
        Some(match self.stat {
            stat if scope == Scope::default() => vec![stat],
            Stat::Damage if scope.attacks == 0 => {
                scope.elements().map(Stat::ElementDamage).collect()
            }
            stat => vec![Stat::Limited(Bonus::new(stat)?, scope)],
        })
    }

    fn only(&self) -> Option<Only> {
        self.against
            .as_ref()
            .map(|_| Only::Against)
            .or_else(|| self.made_by.as_ref().map(|_| Only::SomeAttacks))
            .or_else(|| self.boosted.as_ref().map(|_| Only::Boosted))
    }

    /// Whether one of its effects made this hit. When only the one that threw a projectile is
    /// told, its kind can still show that it is not the right one.
    fn made(&self, hit: &Hit) -> bool {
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
        let names = tokens.filter_map(|token| match token {
            Token::Name(name) => Some(name),
            Token::Number(_) => None,
        });
        let mut names = names.chain(self.when.iter().map(|(name, _)| name));
        names.any(|name| hash(name) == param)
    }
}

/// Part of a formula, in reverse Polish notation.
#[derive(Deserialize)]
#[serde(untagged)]
enum Token {
    Number(f32),
    Name(String),
}

struct Table {
    enemies: Enemies,
    /// By hash of the property's name.
    stats: HashMap<u64, Stat>,
    effects: HashMap<u64, Effect>,
    /// The kinds of attacks each effect makes, as bits.
    attacks: HashMap<u64, u8>,
    /// The same for projectiles and summons, by the game's type of object.
    gadgets: HashMap<u64, u8>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let file: File =
        serde_json::from_str(include_str!("../../../../data/buffs.json")).expect("data/buffs.json");
    let stats = file.stats.iter();
    let effects = file.effects.into_iter().map(|(name, effect)| {
        let hash = hash(&name);
        (hash, Effect { name, ..effect })
    });
    let bits = |kinds: &Vec<Attack>| kinds.iter().fold(0, |bits, kind| bits | kind.bit());
    let attacks = file.attacks.iter();
    let attacks = attacks.map(|(name, kinds)| (hash(name), bits(kinds)));
    let gadgets = file.gadgets.iter().map(|(id, kinds)| (*id, bits(kinds)));
    Table {
        enemies: file.enemies,
        stats: stats.map(|(name, stat)| (hash(name), *stat)).collect(),
        effects: effects.collect(),
        attacks: attacks.collect(),
        gadgets: gadgets.collect(),
    }
});

type Names = HashMap<u64, String>;

fn names(lang: Lang) -> &'static Names {
    match lang {
        Lang::English => &NAMES.0,
        Lang::French => &NAMES.1,
    }
}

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
        names(include_str!("../../../../data/en/buffs.json")),
        names(include_str!("../../../../data/fr/buffs.json")),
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

/// The step that gives this one, whose time it follows.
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
        (ms >= ZONE_MS && until > at).then_some(Lasts { from, until })
    };
    let driver = step.driver.as_ref();
    let driver = driver.and_then(|(driver, formula)| {
        let (from, timer) = started(*driver)?;
        let timer = timer.filter(|timer| timer.until > at);
        timer.or_else(|| lasts(from, formula))
    });
    driver.or_else(|| lasts(at, step.lasts.as_ref()?))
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
/// whoever gives it.
pub(crate) fn bonuses(
    effect: u64,
    number: u64,
    at: i64,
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
        let fits = given
            .when
            .as_ref()
            .is_none_or(|(name, wanted)| known.theirs(hash(name)).unwrap_or_default() == *wanted);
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
        let stacks = given.count.as_ref().map(|count| Stacks {
            count: evaluate(count, value).map(|count| count.round() as u32),
            shared: given.shared,
            since: match &count[..] {
                [Token::Name(name)] => known.told_at(hash(name)).unwrap_or(at),
                _ => at,
            },
        });
        let only = given.only();
        // Some are there without the talent that sets their amount.
        let nothing = amount == Some(0.0)
            || amount.is_none() && only.is_some()
            || stacks.is_some_and(|s| s.count == Some(0));
        if !fits || nothing || (own && given.others) {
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
            Some((known, _)) => known.extend(stats),
            None => sorted.push((stats.collect(), limits)),
        }
    }
    sorted
}

/// Whether a step adds something to the hits themselves.
pub(crate) fn has_bonuses(effect: u64, number: u64) -> bool {
    step(effect, number).is_some_and(|(_, step)| !step.bonuses.is_empty())
}

/// Whether it comes from the elements of the team.
pub(crate) fn is_resonance(effect: u64, number: u64) -> bool {
    let from = step(effect, number).and_then(|(_, step)| step.from.as_deref());
    from == Some("resonance")
}

/// Whether that depends on this parameter.
pub(crate) fn depends(effect: u64, number: u64, param: u64) -> bool {
    let step = step(effect, number).map(|(_, step)| step);
    step.is_some_and(|step| step.bonuses.iter().any(|given| given.uses(param)))
}

/// Character stats that amounts are worked out from: their numbers in the game.
const FIGHT_PROPS: [(&str, u64); 6] = [
    ("FIGHT_PROP_BASE_ATTACK", 4),
    ("FIGHT_PROP_HEAL_ADD", 26),
    ("FIGHT_PROP_ELEMENT_MASTERY", 28),
    ("FIGHT_PROP_MAX_HP", 2000),
    ("FIGHT_PROP_CUR_ATTACK", 2001),
    ("FIGHT_PROP_CUR_DEFENSE", 2002),
];

/// The number of the stat that a parameter stands for.
pub(crate) fn fight_prop(param: u64) -> Option<u64> {
    let mut props = FIGHT_PROPS.into_iter();
    props
        .find(|(name, _)| hash(name) == param)
        .map(|(_, id)| id)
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

/// Whether an effect is Cryo or Frozen on an enemy.
pub(crate) fn is_cryo(effect: u64) -> bool {
    static NAMES: LazyLock<[u64; 2]> =
        LazyLock::new(|| ["ElementAbility_Ice", "ElementAbility_Freeze"].map(hash));
    NAMES.contains(&effect)
}

/// Whether a bonus is for the hits of this animation.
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
        let multipliers = Reaction::NAMED.map(Stat::ReactionMultiplier);
        for stat in [&reactions[..], &multipliers, &elements, &resists, &plain].concat() {
            assert_eq!(Stat::from_key(&stat.key()), Some(stat));
        }
        let steps = TABLE.effects.values().flat_map(|e| e.steps.values());
        for given in steps.flat_map(|step| &step.bonuses) {
            for stat in given.stats().expect("known elements and stat") {
                assert_eq!(Stat::from_key(&stat.key()), Some(stat));
            }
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
            Some(vec![(Stat::Atk, Some(1.19 * 800.0))])
        );
        // The amount depends on the character.
        assert_eq!(
            computed(bennett, 2, |_| None),
            Some(vec![(Stat::Atk, None)])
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
            bonus: None,
            lasts: None,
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
