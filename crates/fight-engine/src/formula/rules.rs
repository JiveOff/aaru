//! `rules.toml`: what the game's formulas need and the file does not tell.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::file::{Ability, Buff, Change, hash};
use crate::tables::{Attack, Token, Worn};

pub(super) static RULES: LazyLock<Rules> =
    LazyLock::new(|| toml::from_str(include_str!("rules.toml")).expect("rules.toml is valid"));

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rules {
    pub tried: Vec<String>,
    pub unread: Vec<String>,
    pub prompt: Vec<Named>,
    pub at_impact: Vec<Named>,
    pub on_shares: Vec<Named>,
    /// Who can be in Nightsoul's Blessing.
    pub nightsoul: Vec<String>,
    /// Who raises the Moonsign: two of them give its second level.
    pub moonsign: Vec<String>,
    pub replaced: Vec<Replaced>,
    pub counted_down: Vec<CountedDown>,
    pub spared: Vec<Spared>,
    pub bond: Vec<Bond>,
    pub consumed: Vec<Consumed>,
    pub follows: Vec<Follows>,
    pub untold: Vec<Untold>,
    pub grows: Vec<Grows>,
    pub resonance: Vec<Resonance>,
    pub given: Vec<Given>,
    pub near: Vec<Near>,
    pub away: Vec<Away>,
    pub blessed: Vec<Blessed>,
    pub brighter: Vec<Brighter>,
    pub unsaid: Vec<Unsaid>,
    pub shared: Vec<Shared>,
    pub raised: Vec<Raised>,
    pub launched: Vec<Launched>,
    pub strengthened: Vec<Strengthened>,
    pub lent: Vec<Lent>,
    pub marked: Vec<Marked>,
    pub highest: Vec<Highest>,
    pub slow: Vec<Slow>,
    pub paced: Vec<Paced>,
    pub renewed: Vec<Renewed>,
    pub allies: Vec<Allies>,
    pub healthy: Vec<Healthy>,
    pub spent: Vec<Spent>,
    pub gathered: Vec<Gathered>,
    pub poured: Vec<Poured>,
    pub count: Vec<Count>,
    pub reserved: Vec<Reserved>,
    pub beside: Vec<Beside>,
    pub stacked: Vec<Stacked>,
    pub bonus: Vec<Bonus>,
    pub critical: Vec<Critical>,
    pub infused: Vec<Infused>,
    pub exposed: Vec<Exposed>,
    pub cast: Vec<Cast>,
    pub phases: Vec<Phases>,
}

/// An ability, by its name or its number.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum Named {
    Name(String),
    Hash(u64),
}

impl Named {
    pub fn is(&self, ability: &Ability) -> bool {
        ability.hash() == Some(self.hash())
    }

    pub fn hash(&self) -> u64 {
        match self {
            Self::Name(name) => hash(name),
            Self::Hash(hash) => *hash,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Replaced {
    pub ability: Named,
    /// The start of its name.
    pub stat: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CountedDown {
    pub ability: Named,
    pub lasts: i64,
}

/// What the Bond of Life gives to a parameter: its share of the Max HP, times a number of a
/// talent.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bond {
    pub of: String,
    #[serde(default)]
    pub constellation: u32,
    pub param: String,
    /// A parameter with the ATK of the last change, or a later one.
    pub atk: Option<String>,
    /// From this share, the attacks are those of the animations with this ending.
    pub state: Option<(f64, String)>,
    /// For each 1%.
    pub each: Option<String>,
    pub most: Option<String>,
    /// The effect that tells the same in the file, and is not needed then.
    pub instead_of: Option<Named>,
}

/// An attack that takes several charges at once, and is raised by a share of a stat for each. The
/// file does not tell how many there are: each count is tried.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Consumed {
    pub of: String,
    pub constellation: u32,
    /// In the formula of the attack.
    pub param: String,
    pub stat: String,
    pub each: String,
    pub most: String,
    /// By constellation.
    pub times: BTreeMap<String, f64>,
    /// The buff of the same charges for the other hits.
    pub instead_of: Named,
}

impl Consumed {
    pub fn is_for(&self, attack: &Attack) -> bool {
        let same = |token: &Token| matches!(token, Token::Name(name) if *name == self.param);
        attack.formula.iter().any(same)
    }
}

/// Hits that have a limited buff without taking one of its own, from a constellation of who gives
/// it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Spared {
    pub abilities: Vec<Named>,
    #[serde(default)]
    pub constellation: u32,
    pub kinds: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Follows {
    pub ability: Named,
    /// Only the amount for this reaction.
    pub reaction: Option<String>,
    /// Or for this kind of attack.
    pub attack: Option<String>,
    pub stat: String,
    #[serde(default)]
    pub ratio: f64,
    /// Added to `ratio`: a number of a talent of the giver, such as `burst%4`.
    pub number: Option<String>,
    /// Added too: the number for one member of these elements in the team, then for two...
    #[serde(default)]
    pub by_members: Vec<String>,
    #[serde(default)]
    pub members: Vec<String>,
    pub most: Option<f64>,
    /// The amount never changes, but the file may not have it: the stat is that of the start.
    #[serde(default)]
    pub untold: bool,
    /// Of the giver: the highest one that they have.
    #[serde(default)]
    pub constellation: u32,
    /// Only some of the hits have it, and nothing tells which ones.
    #[serde(default)]
    pub maybe: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Untold {
    pub ability: Named,
    pub value: f64,
    /// Only away from the field, and that long after coming back.
    pub off_field: Option<i64>,
}

/// An amount that grows with time, from an action of its giver.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Grows {
    pub of: String,
    pub ascension: u32,
    pub ability: Named,
    pub stats: Vec<Change>,
    pub press: String,
    pub lasts: i64,
    /// From the press to the first amount.
    pub wait: i64,
    pub every: i64,
    pub first: f64,
    pub step: f64,
    pub most: f64,
}

impl Grows {
    /// The amount this long after the press, and what the step before or after would change, near
    /// it.
    pub fn amount(&self, since: i64) -> (f64, Option<f64>) {
        let at = |since: i64| {
            let steps = (since - self.wait).max(0) / self.every;
            (self.first + self.step * steps as f64).min(self.most)
        };
        let amount = at(since);
        let around = [at(since - AROUND), at(since + AROUND)];
        let other = around
            .into_iter()
            .find(|other| (other - amount).abs() > 1e-9);
        (amount, other.map(|other| other - amount))
    }
}

/// How far a step can be from its usual time.
pub(super) const AROUND: i64 = 90;

/// What two characters of an element give a full team, used when the file does not have it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Resonance {
    pub element: String,
    pub ability: Named,
    pub stats: Vec<Change>,
}

/// An effect that never ends, used when the file does not have it. Of those of an ability, the one
/// with the highest constellation that they have.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Given {
    #[serde(default)]
    pub of: String,
    /// Instead of `of`: whoever holds it.
    pub weapon: Option<String>,
    #[serde(default)]
    pub constellation: u32,
    #[serde(default)]
    pub ascension: u32,
    pub ability: Named,
    /// To everyone, or only to who gives it.
    #[serde(default)]
    pub team: bool,
    /// To everyone but who gives it.
    #[serde(default)]
    pub others: bool,
    /// Nothing tells if the hit has it, but it usually does.
    #[serde(default)]
    pub maybe: bool,
    /// How many of those who raise the Moonsign it needs.
    #[serde(default)]
    pub moonsign: usize,
    /// Its amount is only known when the file has this effect, on anyone.
    pub seen_with: Option<Named>,
    /// Not when the three others all have one of these elements.
    #[serde(default)]
    pub unless_all: Vec<String>,
    /// Its amount is only known in a fight against a single enemy.
    #[serde(default)]
    pub one_enemy: bool,
    pub stats: Vec<Worn>,
    /// The amount with one element in the team, then with two...
    #[serde(default)]
    pub by_elements: Vec<f64>,
    /// The amount, or `refined` in the formulas.
    #[serde(default)]
    pub by_refinement: Vec<f64>,
}

/// A weapon's damage bonus that lasts as long as an enemy is near, used when the file does not
/// have it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Near {
    pub weapon: String,
    pub ability: Named,
    /// By refinement.
    pub values: Vec<f64>,
}

/// What four pieces of a set give away from the field. The file only tells it once it came back:
/// before that, it was there from the start.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Away {
    pub set: String,
    pub ability: Named,
    /// How long it stays once they are on the field.
    pub kept: i64,
    pub stats: Vec<Change>,
    /// As in `Given`.
    pub seen_with: Named,
}

/// What gear or a talent gives in Nightsoul's Blessing: no file tells it, nor who is in it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Blessed {
    #[serde(default)]
    pub of: String,
    #[serde(default)]
    pub constellation: u32,
    /// Two pieces.
    pub set: Option<String>,
    #[serde(default)]
    pub on_field: bool,
    /// Newer files tell it, a base stat as flat one.
    pub ability: Option<Named>,
    pub stats: Vec<Change>,
}

/// An effect that gives a share more in Nightsoul's Blessing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Brighter {
    pub ability: Named,
    pub more: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Unsaid {
    pub ability: Named,
    pub stat: String,
    pub reactions: Vec<String>,
    /// By refinement. None for an amount that `[[follows]]` works out.
    #[serde(default)]
    pub values: Vec<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Shared {
    pub of: String,
    pub ability: Named,
    pub stat: String,
    /// What each member brings.
    pub each: f64,
    /// Those who bring it, if not everyone.
    #[serde(default)]
    pub elements: Vec<String>,
    /// The constellation that changes it.
    pub before: u32,
    /// The effect that tells who has it, and its amount when everyone does.
    pub told_by: Named,
    pub usual: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Raised {
    pub of: String,
    pub talent: String,
    pub by: u32,
    /// Only with a team of these elements, all of them.
    #[serde(default)]
    pub team: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Launched {
    pub of: String,
    pub abilities: Vec<Named>,
    pub after: Vec<String>,
    #[serde(default)]
    pub landed: bool,
    /// Keeps the buffs too, and never uses the stats of the hit.
    #[serde(default)]
    pub all: bool,
    /// From the press to the launch.
    #[serde(default)]
    pub wait: i64,
    pub within: i64,
}

/// A share of a stat that the passive of a quest adds to some hits. Another hit of that passive
/// comes right after them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Strengthened {
    pub of: String,
    pub abilities: Vec<Named>,
    pub stat: String,
    /// A number of a talent, such as `extra%1`.
    pub ratio: String,
    pub followed_by: Named,
    pub within: i64,
    /// The shortest time between two.
    pub every: i64,
}

/// A reaction bonus that the whole team may have for a while after an action of its giver: nothing
/// in the file tells if the quest that gives it is done.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lent {
    pub of: String,
    pub ability: Named,
    pub press: String,
    pub lasts: i64,
    pub reactions: Vec<String>,
    pub value: f64,
}

/// A mark on enemies that adds flat damage to the next reaction on them, whoever deals it. The file
/// does not tell it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Marked {
    pub of: String,
    pub constellation: u32,
    /// Of who left it.
    pub stat: String,
    /// The share of that stat, a number of a talent, by reaction.
    pub reactions: BTreeMap<String, String>,
}

/// What a skill or a burst leaves behind takes its stats longer than usual after the press.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Slow {
    pub of: String,
    pub press: String,
    pub within: i64,
}

/// A bonus that goes by a stat of its owner, but that the game only works out from time to time.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Paced {
    pub ability: Named,
    pub every: i64,
}

/// An effect that each hit of its giver's skill gives again, for a time.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Renewed {
    pub ability: Named,
    pub lasts: i64,
}

/// An effect whose amounts do not add up: a hit only has the highest one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Highest {
    pub ability: Named,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Allies {
    pub params: Vec<String>,
    pub elements: Vec<String>,
    pub within: i64,
}

/// A parameter that goes from 1 with each member of the team who had more of their HP than `above`,
/// between `within` and `after` before the hit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Healthy {
    pub gadget: u64,
    pub param: String,
    pub above: f64,
    pub each: f64,
    pub within: i64,
    pub after: i64,
}

/// A share of ATK that each point of `param` adds to a kind of attack.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Poured {
    pub of: String,
    pub ability: Named,
    pub param: String,
    pub kind: String,
    /// A number of a talent, such as `burst%5`.
    pub ratio: String,
    /// Only for the attacks that the tables list for this ability.
    #[serde(default)]
    pub listed: bool,
}

/// A parameter that the game counts, from 0 to `most`, by constellation.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Count {
    pub param: String,
    pub most: BTreeMap<String, usize>,
    /// An effect that is only there with all of them, and the action that spends them.
    pub full: Option<(Named, String)>,
}

/// When the attacks that have one of these parameters can come.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Beside {
    pub of: String,
    pub params: Vec<String>,
    pub beside: Mark,
    /// Since it, or until it for `Before`.
    pub span: [i64; 2],
    /// For `Before`, and no other one in this span.
    pub without: Option<[i64; 2]>,
    /// They can't come then, instead of only then.
    #[serde(default)]
    pub never: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mark {
    /// A hit of this ability.
    Before(Named),
    /// The last press of this action.
    Press(String),
    /// The last hit of this kind whose ability the file does not have, `APART` before at least.
    Nameless(String),
}

/// Formulas with all these pieces need a constellation.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reserved {
    pub of: String,
    pub constellation: u32,
    pub with: Vec<Token>,
}

/// A parameter that hits raise by one each, from an action to the hit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stacked {
    pub of: String,
    #[serde(default)]
    pub constellation: u32,
    pub param: String,
    pub since: String,
    /// The action takes what was gathered since the one before.
    #[serde(default)]
    pub taken: bool,
    /// Of the character's own hits.
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Or the hits of anyone that one of these raises.
    #[serde(default)]
    pub with: Vec<Named>,
    /// Between two that count.
    pub every: i64,
    /// The first hit of the action, which does not count, nor what came before it.
    pub after: Option<Named>,
    /// No hit counts in that time before the end, and it is not sure in the second one.
    pub lands: Option<[i64; 2]>,
    /// A number of a talent.
    pub most: String,
    /// By constellation: how many it starts with, and how many more each hit can give.
    #[serde(default)]
    pub first: BTreeMap<String, usize>,
    #[serde(default)]
    pub more: BTreeMap<String, usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Spent {
    pub param: String,
    pub over: f64,
    pub most: BTreeMap<String, f64>,
    /// How long it counts for the other attacks after the last hit of the burst, until its owner
    /// leaves the field. They have no points then.
    pub lasts: Option<i64>,
}

/// What the Energy that the others spend gives to the next burst.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Gathered {
    pub of: String,
    /// The parameters, and the number of a talent that each is a multiple of.
    pub params: BTreeMap<String, String>,
    /// For each point of Energy.
    pub each: String,
    /// More of it, for an element then for the others.
    pub element: String,
    pub more: [String; 2],
    /// For each particle, this many milliseconds apart.
    pub particle: String,
    pub every: i64,
    pub most: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bonus {
    pub of: String,
    /// Four pieces of it.
    pub set: Option<String>,
    pub kind: String,
    #[serde(default)]
    pub constellation: u32,
    pub element: Option<String>,
    /// Only these, if there are some.
    #[serde(default)]
    pub abilities: Vec<Named>,
    /// How many of the team pick the value.
    pub by_member: Option<ByMember>,
    /// Nothing tells if the hit has it.
    #[serde(default)]
    pub maybe: bool,
    /// Only when the file does not tell the Bond of Life.
    #[serde(default)]
    pub without_bond: bool,
    /// Numbers, or `talent%number`.
    #[serde(default)]
    pub values: Vec<Token>,
    /// Instead of `values`: an amount for each of something that the file does not count, and how
    /// many at most, by constellation.
    pub each: Option<Token>,
    #[serde(default)]
    pub most: BTreeMap<String, usize>,
    /// The buff that can have the amount.
    pub told_by: Option<Named>,
    pub stopped_by: Option<String>,
    #[serde(default)]
    pub stopped_for: i64,
    pub started: Option<Started>,
    /// How many of these hits picks the value.
    pub counted: Option<Counted>,
}

/// The first value is for one member of an element, and nothing without any.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ByMember {
    pub element: String,
    /// The constellation that counts one more.
    pub more: u32,
}

/// CRIT DMG of one attack only, told by a parameter of its formula.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Critical {
    pub of: String,
    pub constellation: u32,
    pub param: String,
    /// A number of a talent.
    pub value: Token,
    /// Only while this buff is there. The attack can bring it: tried both ways without it.
    pub with: Option<Named>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Started {
    pub skill: u64,
    pub lasts: i64,
    pub hits: usize,
    /// Tells the exact time, from this constellation on.
    pub buff: Named,
    pub constellation: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Counted {
    pub abilities: Vec<Named>,
    /// Before or after the start.
    pub around: i64,
}

pub(super) fn counted_down(buff: &Buff) -> Option<&'static CountedDown> {
    let mut rules = RULES.counted_down.iter();
    rules.find(|rule| rule.ability.is(&buff.ability))
}

/// The value for a constellation, of those that raise it.
pub(super) fn at_constellation<T: Copy + PartialOrd>(
    values: &BTreeMap<String, T>,
    constellation: u32,
) -> Option<T> {
    let open = |needed: &String| needed.parse::<u32>().is_ok_and(|n| n <= constellation);
    let values = values.iter().filter(|(needed, _)| open(needed));
    values
        .map(|(_, value)| *value)
        .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
}

/// A resistance that what someone summons lowers around it, used when the file does not have it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exposed {
    pub of: String,
    pub ascension: u32,
    pub ability: Named,
    pub stat: String,
    /// At each level of the Moonsign.
    pub values: [f64; 2],
    pub presses: Vec<String>,
    pub lasts: i64,
}

/// An effect for the whole team, from the presses of its giver, used when the file never has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cast {
    pub of: String,
    pub ascension: u32,
    /// How many of those who raise the Moonsign it needs.
    #[serde(default)]
    pub moonsign: usize,
    pub ability: Named,
    pub press: String,
    /// For so many hits at most.
    pub hits: Option<usize>,
    /// An action that starts it again while it lasts.
    pub renewed: Option<String>,
    /// From the press.
    pub lasts: i64,
    pub stats: Vec<Change>,
}

/// A resistance that a variant always has on top of those that the game tells.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Infused {
    /// The game's IDs, without the last two digits: the variant.
    pub of: Vec<u64>,
    pub element: String,
    pub least: f64,
}

/// The changes of resistance of a boss, seen in real fights.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Phases {
    /// The game's IDs, without the last two digits: the variant.
    pub of: Vec<u64>,
    pub changes: Vec<f64>,
}
