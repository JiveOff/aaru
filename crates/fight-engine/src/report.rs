//! What the checks found.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    /// Nothing contradicts anything. See `Check::unchecked` for what was left out.
    pub fn is_consistent(&self) -> bool {
        self.checks.iter().all(|check| check.findings.is_empty())
    }

    pub fn findings(&self) -> impl Iterator<Item = &Finding> {
        self.checks.iter().flat_map(|check| &check.findings)
    }

    pub fn topic(&self, topic: Topic) -> Option<&Check> {
        self.checks.iter().find(|check| check.topic == topic)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// Names and order of the events.
    Shape,
    /// The damage against the HP that the enemies lost.
    Damage,
    /// HP and energy of the team.
    Gauges,
    /// Who acts is on the field.
    Field,
    Buffs,
    /// What the characters wear can exist.
    Gear,
    /// The time between two bursts.
    Cooldowns,
    /// The damage against the stats, talents, buffs and resistances behind it.
    Formula,
}

/// What keeps the damage of a hit from being worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The file has no gear for this character.
    Gear,
    /// The Traveler, or a character that the tables do not have.
    Character,
    /// Melt, Vaporize and the other reactions that raise a hit, or damage that the reaction deals.
    Reaction,
    /// The tables have no formula for it.
    Attack,
    /// Less DEF, or an enemy without its level or resistances.
    Enemy,
    /// A buff without its amount.
    Amount,
    /// Too many amounts are possible, or none of those of a guess fits.
    Guess,
    /// It does not add up, but too little of the character's damage does for that to be telling.
    Mismatch,
    /// It does not add up, but what raises it changes at that moment.
    Changing,
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub topic: Topic,
    pub confirmed: usize,
    /// It adds up with one of the few values that something the file does not tell can have.
    pub inferred: usize,
    /// What the file does not say enough about. It is not suspicious.
    pub unchecked: usize,
    /// Why, for the damage.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub reasons: BTreeMap<Reason, usize>,
    pub findings: Vec<Finding>,
}

impl Check {
    pub(crate) fn new(topic: Topic) -> Self {
        Self {
            topic,
            confirmed: 0,
            inferred: 0,
            unchecked: 0,
            reasons: BTreeMap::new(),
            findings: Vec::new(),
        }
    }

    pub(crate) fn leave_out(&mut self, reason: Reason) {
        self.unchecked += 1;
        *self.reasons.entry(reason).or_default() += 1;
    }

    /// Confirmed, unless there is a problem.
    pub(crate) fn note(&mut self, at: Option<(usize, i64)>, problem: Option<Problem>) {
        match problem {
            None => self.confirmed += 1,
            Some(problem) => self.findings.push(Finding {
                event: at.map(|(event, _)| event),
                t: at.map(|(_, t)| t),
                problem,
            }),
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Finding {
    /// Index in `events`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t: Option<i64>,
    #[serde(flatten)]
    pub problem: Problem,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "problem", rename_all = "snake_case")]
pub enum Problem {
    OutOfOrder,
    UnknownRef { name: String },
    BadDamage { damage: f64 },
    DamageWithoutLoss { damage: f64 },
    LossWithoutDamage { lost: f64 },
    BadSum { expected: f64, value: f64 },
    OutOfRange { value: f64 },
    BurstWithoutEnergy { had: f64, needed: f64 },
    NotOnField { name: String },
    EndsBeforeStart,
    MissingConstellation { needed: u64, has: u32 },
    ImpossibleCharacter { name: String },
    ImpossibleWeapon { name: String },
    ImpossibleArtifact { owner: String, slot: String },
    TwiceTheSlot { owner: String, slot: String },
    WrongDamage { expected: f64, damage: f64 },
    TooSoon(Wait),
}

/// Between two uses, in seconds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Wait {
    /// `skill` or `burst`.
    pub kind: String,
    pub waited: f64,
    pub cooldown: f64,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some(t) = self.t {
            write!(f, "{:.3} s: ", t as f64 / 1000.0)?;
        }
        self.problem.fmt(f)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::OutOfOrder => write!(f, "comes after a later event"),
            Self::UnknownRef { name } => write!(f, "{name} is in neither team nor enemies"),
            Self::BadDamage { damage } => write!(f, "{damage} is not an amount of damage"),
            Self::DamageWithoutLoss { damage } => {
                write!(f, "a hit of {damage:.0} took no HP from the enemy")
            }
            Self::LossWithoutDamage { lost } => {
                write!(f, "the enemy lost {lost:.0} HP that no hit explains")
            }
            Self::BadSum { expected, value } => {
                write!(f, "the amount should be {expected:.2}, not {value:.2}")
            }
            Self::OutOfRange { value } => write!(f, "{value:.2} is below 0 or over the maximum"),
            Self::BurstWithoutEnergy { had, needed } => {
                write!(f, "a burst that needs {needed:.0} was used with {had:.2}")
            }
            Self::NotOnField { name } => write!(f, "{name} acts while off the field"),
            Self::EndsBeforeStart => write!(f, "a buff ends before it starts"),
            Self::MissingConstellation { needed, has } => {
                write!(
                    f,
                    "a buff of constellation {needed}, on a character with {has}"
                )
            }
            Self::ImpossibleCharacter { name } => {
                write!(
                    f,
                    "{name}'s level, ascension, constellation or talents cannot exist"
                )
            }
            Self::ImpossibleWeapon { name } => {
                write!(f, "{name}'s level, ascension or refinement cannot exist")
            }
            Self::ImpossibleArtifact { owner, slot } => {
                write!(f, "{owner}'s {slot} cannot exist")
            }
            Self::TwiceTheSlot { owner, slot } => write!(f, "{owner} wears two of: {slot}"),
            Self::WrongDamage { expected, damage } => {
                write!(f, "a hit of {damage:.0} should deal {expected:.0}")
            }
            Self::TooSoon(Wait {
                kind,
                waited,
                cooldown,
            }) => write!(
                f,
                "a {kind} came back after {waited:.1} s, with a cooldown of {cooldown:.1} s"
            ),
        }
    }
}
