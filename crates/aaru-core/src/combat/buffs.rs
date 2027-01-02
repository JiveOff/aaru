//! What the effects put on characters and enemies change, see `data/buffs.json`.
//!
//! The packets name the effect, its caster and its target. When the two differ, they also
//! give what it changes and by how much; otherwise, it is worked out from the game's data.

mod figures;
mod lines;
mod stat;
mod table;

use serde::{Deserialize, Serialize};

pub use self::figures::{Figure, Figures};
pub use self::lines::{Line, sum};
pub(crate) use self::stat::element_key;
pub use self::stat::{Attack, Bonus, Scope, Stat};
pub(crate) use self::table::{
    Known, MASTERY, OwnEffects, Reach, Token, bonuses, computed, depends, driver, evaluate,
    fight_prop, follows, has_bonuses, heal_name, heal_tagged, heals_as, is_burst_energy, is_cryo,
    is_resonance, lasting_resist, lasts, shield, shield_name, told, uses_event,
};
use self::table::{Step, TABLE, names, step};
use crate::combat::origins::hash;
use crate::combat::{EntityId, Source};
use crate::lang::Lang;

/// Some effects are taken off and put back at once, every second for example: a gap this
/// short is not one.
const BLINK_MS: i64 = 300;
/// When a shared effect changes, each share moves in turn: an amount replaced this fast was only
/// on its way to the next one.
const FLASH_MS: i64 = 5;

impl From<Stat> for String {
    fn from(stat: Stat) -> Self {
        stat.key()
    }
}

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
    Resonance,
    Reaction,
    Moonsign,
    /// Of a domain, the Spiral Abyss or an event.
    LeyLine,
    /// Chosen by the player in the Spiral Abyss.
    Benediction(u64),
}

impl Origin {
    fn new(key: &str) -> Option<Self> {
        if let Some((kind, id)) = key.split_once(':') {
            let id = id.parse().ok()?;
            return match kind {
                "weapon" => Some(Self::Weapon(id)),
                "set" => Some(Self::Set(id)),
                "benediction" => Some(Self::Benediction(id)),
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
            "ley_line" => Self::LeyLine,
            _ => Self::Constellation(key.strip_prefix('c')?.parse().ok()?),
        })
    }
}

pub type Stats = Vec<(Stat, Option<f32>)>;

/// An effect that changes stats, from when it is put on someone to when it is taken off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Buff {
    /// Unix milliseconds. It may be before the fight.
    pub at: i64,
    /// `None` while it lasts, and for good if the fight ended first.
    pub end: Option<i64>,
    pub target: EntityId,
    /// The game's number for it on that target. Used again later for others. See
    /// `effects::instance`.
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
    /// Its length in the game's data: hits that slow it down move `from` and `until`.
    whole: i64,
    /// Its timer counts seconds.
    seconds: bool,
}

impl Lasts {
    /// The time that a hundred takes at the rate of a timer in percent.
    const SECONDS: i64 = 100_000;

    pub(crate) fn new(from: i64, until: i64) -> Self {
        Self {
            from,
            until,
            whole: until - from,
            seconds: false,
        }
    }

    /// Some timers count seconds, one by one, and not percent. While hits slow them down, only
    /// what came before tells.
    pub(crate) fn same_unit(self, before: Option<Self>) -> Self {
        let hundred = self.until - self.from;
        let before = self.seconds || before.is_some_and(|before| before.seconds);
        let seconds = hundred == Self::SECONDS || before && hundred > Self::SECONDS;
        Self { seconds, ..self }
    }

    /// What the game told of this one. In seconds, a hundred is not the whole.
    pub(crate) fn retold(self, timer: Self) -> Self {
        let Self { until, seconds, .. } = timer.same_unit(Some(self));
        let hundred = timer.until - timer.from;
        let length = if seconds {
            hundred * self.whole / Self::SECONDS
        } else {
            hundred
        };
        Self {
            from: until - length,
            until,
            whole: self.whole,
            seconds,
        }
    }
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
    Against,
    SomeAttacks,
    Boosted,
    Enemy,
}

impl Only {
    /// "some_attacks", as in the saved fights and the fight format.
    pub fn key(self) -> &'static str {
        match self {
            Self::Against => "against",
            Self::SomeAttacks => "some_attacks",
            Self::Boosted => "boosted",
            Self::Enemy => "enemy",
        }
    }
}

/// Each hit takes one. The packets give the number at the start, not each one used.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stacks {
    /// `None` if it is not known.
    pub count: Option<u32>,
    pub shared: bool,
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

    fn replaces_flash(&self, before: &Self) -> bool {
        let same = (self.target, self.source, self.effect)
            == (before.target, before.source, before.effect);
        let at_once = |from: i64, to: i64| (0..=FLASH_MS).contains(&(to - from));
        let flash = |end| at_once(before.at, end) && at_once(end, self.at);
        same && self.effect.is_some() && before.end.is_some_and(flash)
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
        let Lasts { from, until, .. } = self.lasts?;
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

    /// Its ATK goes to the base.
    fn raises_base(&self) -> bool {
        self.bonus.is_none() && self.known().is_some_and(Step::raises_base)
    }

    fn known(&self) -> Option<&'static Step> {
        step(self.effect?, self.step).map(|(_, step)| step)
    }

    pub fn name(&self, lang: Lang) -> Option<&'static str> {
        names(lang).get(&self.known()?.name?).map(String::as_str)
    }
}

/// Adds an effect, or goes on with the one it replaces: few add up with themselves.
pub(crate) fn start(buffs: &mut Vec<Buff>, buff: Buff) {
    let stacks = buff.known().is_some_and(|step| step.stacks);
    if !stacks {
        buffs.retain(|before| !buff.replaces_flash(before));
    }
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

#[cfg(test)]
mod tests {
    use super::stat::{ELEMENTS, PLAIN};
    use super::*;
    use crate::combat::reactions::Reaction;

    #[test]
    fn every_stat_has_a_key() {
        let reactions = Reaction::NAMED.map(Stat::ReactionDamage);
        let elements = ELEMENTS.map(Stat::ElementDamage);
        let resists = ELEMENTS.map(Stat::ElementResist);
        let plain = PLAIN.map(|(_, stat)| stat);
        let multipliers = Reaction::NAMED.map(Stat::ReactionMultiplier);
        let elevations = Reaction::NAMED.map(Stat::ReactionElevation);
        let reactions = [reactions, multipliers, elevations].concat();
        for stat in [&reactions[..], &elements, &resists, &plain].concat() {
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
    fn amounts_replaced_at_once_are_left_out() {
        let buff = |at, end, amount| Buff {
            at,
            end,
            target: 1,
            number: 1,
            source: Source::Monster(2),
            effect: Some(hash("Avatar_Anastasya_Constellation_1")),
            step: 5,
            stats: vec![(Stat::AtkRatio, Some(amount))],
            bonus: None,
            lasts: None,
        };
        let mut buffs = Vec::new();
        for given in [
            buff(0, Some(9000), 0.15),
            buff(9000, Some(9001), 0.225),
            buff(9001, Some(15000), 0.3),
            buff(15000, Some(15000), 0.225),
            buff(15001, None, 0.15),
        ] {
            start(&mut buffs, given);
        }
        let times: Vec<_> = buffs.iter().map(|b| (b.at, b.end)).collect();
        let expected = [(0, Some(9000)), (9001, Some(15000)), (15001, None)];
        assert_eq!(times, expected);
    }

    #[test]
    fn every_origin_is_understood() {
        let steps = TABLE.effects.values().flat_map(|e| e.steps.values());
        for from in steps.filter_map(|step| step.from.as_deref()) {
            assert!(Origin::new(from).is_some(), "{from}");
        }
    }

    #[test]
    fn names_a_ley_line_disorder() {
        let buff = |name| Buff {
            at: 0,
            end: None,
            target: 1,
            number: 1,
            source: Source::Unattributed,
            effect: Some(hash(name)),
            step: 2,
            stats: vec![],
            bonus: None,
            lasts: None,
        };
        let domain = buff("LevelBuff_LoopDungeon_StarRection_7_3");
        // As in a fight recorded on 7.3.
        assert_eq!(domain.effect, Some(3433884917));
        assert_eq!(domain.origin(), Some(Origin::LeyLine));
        assert_eq!(domain.name(Lang::English), Some("Ley Line Disorder"));
        assert_eq!(domain.name(Lang::French), Some("Anomalie énergétique"));
        let stats = computed(hash("LevelBuff_LoopDungeon_StarRection_7_3"), 2, |_| None);
        assert!(stats.unwrap().contains(&(Stat::AtkRatio, Some(0.2))));
        // Those of the halves of the Spiral Abyss.
        let abyss = buff("LevelBuff_TowerBuff_StarReactionUp_7_1");
        let origin = Buff { step: 0, ..abyss }.origin();
        assert_eq!(origin, Some(Origin::LeyLine));
        let step = |step| Buff {
            step,
            ..buff("Atk_Dungeon")
        };
        assert_eq!(step(6).origin(), Some(Origin::Benediction(701001)));
        assert_eq!(step(6).name(Lang::English), Some("Character ATK +20%"));
        // Given by another step, below half HP.
        assert_eq!(step(2).origin(), Some(Origin::Benediction(701026)));
    }
}
