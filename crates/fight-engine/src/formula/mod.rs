//! The damage of each hit, worked out again from the gear, the talents, the buffs and the
//! enemy, with the game's own formulas.

mod alone;
mod cast;
mod clam;
mod explain;
mod expression;
mod given;
mod member;
mod phases;
mod rules;
mod scene;
mod stats;
mod thundercloud;

use std::collections::HashMap;

use crate::file::{Blow, File};
use crate::report::{Check, Problem, Reason, Topic};
use crate::tables::Tables;
pub(crate) use explain::explain;
use member::{Member, Recipe};
use rules::RULES;
use scene::{Doubt, Given, Scene, Strike};

/// Real hits are within 0.01% of their amount, once the substats are those of their rolls.
const TOLERANCE: f64 = 0.0005;
/// When part of the formula is a guess among a few values.
const GUESSED: f64 = 0.0002;
/// With more different amounts than that, one would fit by chance.
const MOST_GUESSES: usize = 16;
/// Shares of a reaction, each with a CRIT or not, make up to this many.
const MOST_SHARES: usize = 64;
/// Share of a character's hits that must be right before the others say something. Below it,
/// the file lacks a buff, or the formula does not hold for this fight.
const TRUSTED: f64 = 0.9;
/// And how many, at least.
const ENOUGH: usize = 10;

enum Verdict {
    Right,
    /// One of the amounts of the ability, when the game's data does not tell which.
    Among,
    Inferred,
    Wrong(f64),
    Unknown(Reason),
}

impl Verdict {
    fn is_explained(&self) -> bool {
        matches!(self, Self::Right | Self::Among | Self::Inferred)
    }
}

pub fn check(file: &File, tables: &Tables) -> Check {
    let mut check = Check::new(Topic::Formula);
    let scene = Scene::new(file, tables);
    let team = file.team.iter();
    let members: Vec<_> = team
        .filter_map(|member| Member::new(&scene, tables, member))
        .collect();
    let unread = file.team.iter().any(|member| {
        let key = member.key.as_ref();
        key.is_none_or(|key| RULES.unread.contains(key))
    });
    let hits = || {
        scene
            .strikes
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.absorbed)
    };
    for member in &members {
        settle(&scene, member);
        let mut tally = Tally::default();
        for (place, strike) in hits().filter(|(_, s)| member.owns(s.blow)) {
            let (verdict, _) = verdict(&scene, member, place);
            tally.add(&mut check, strike, verdict);
        }
        tally.judge(&mut check, member.is_tried() && !unread);
    }
    let known = |blow: &Blow| members.iter().any(|member| member.owns(blow));
    for (_, strike) in hits().filter(|(_, s)| !known(s.blow)) {
        let from = strike.blow.from.as_deref();
        let has_gear = from.is_some_and(|from| scene.sheet(from).is_some());
        check.leave_out(if has_gear {
            Reason::Character
        } else {
            Reason::Gear
        });
    }
    check
}

fn settle(scene: &Scene, member: &Member) {
    member.settle(|place| {
        let (verdict, _) = verdict(scene, member, place);
        verdict.is_explained()
    });
}

/// The hits of one character.
#[derive(Default)]
struct Tally<'s, 'a> {
    right: usize,
    among: usize,
    inferred: usize,
    by_ability: HashMap<Option<u64>, usize>,
    wrong: Vec<(&'s Strike<'a>, f64)>,
}

impl<'s, 'a> Tally<'s, 'a> {
    fn add(&mut self, check: &mut Check, strike: &'s Strike<'a>, verdict: Verdict) {
        match verdict {
            Verdict::Right | Verdict::Among => {
                match verdict {
                    Verdict::Right => self.right += 1,
                    _ => self.among += 1,
                }
                let ability = strike.blow.ability.hash();
                *self.by_ability.entry(ability).or_default() += 1;
            }
            Verdict::Inferred => self.inferred += 1,
            Verdict::Wrong(expected) => self.wrong.push((strike, expected)),
            Verdict::Unknown(reason) => check.leave_out(reason),
        }
    }

    fn judge(self, check: &mut Check, tried: bool) {
        check.confirmed += self.right;
        check.inferred += self.among + self.inferred;
        let without_guess = self.right + self.among;
        let computed = without_guess + self.inferred + self.wrong.len();
        let trusted = tried
            && without_guess >= ENOUGH
            && (without_guess + self.inferred) as f64 >= computed as f64 * TRUSTED;
        let mut wrong_by_ability: HashMap<_, usize> = HashMap::new();
        for (strike, _) in &self.wrong {
            *wrong_by_ability
                .entry(strike.blow.ability.hash())
                .or_default() += 1;
        }
        for (strike, expected) in self.wrong {
            let ability = strike.blow.ability.hash();
            // An attack that is mostly wrong is one that the formula does not fit.
            let fits = self.by_ability.get(&ability) >= wrong_by_ability.get(&ability);
            if trusted && fits {
                let damage = strike.blow.damage;
                let problem = Problem::WrongDamage { expected, damage };
                check.note(Some((strike.index, strike.t)), Some(problem));
            } else {
                check.leave_out(Reason::Mismatch);
            }
        }
    }
}

/// The amounts that were tried for a hit.
#[derive(Default)]
struct Tried {
    /// The sure ones, then the guesses, without the unlikely ones.
    amounts: Vec<f64>,
    closest: Option<f64>,
    sure: usize,
    guessed: usize,
}

/// What a hit can be worth, by how sure it is.
#[derive(Default)]
struct Amounts {
    known: Vec<f64>,
    guesses: Vec<f64>,
    /// With the stats of another moment.
    others: Vec<f64>,
    unlikely: Vec<f64>,
    /// Once the buffs that end with the hit are gone.
    ended: Vec<f64>,
    /// Those of the very moment of the hit, before and after the buffs that start or end with it.
    moment: Vec<f64>,
}

impl Amounts {
    fn add(&mut self, recipe: &Recipe, t: i64, sure: bool, amount: f64) {
        if recipe.at > t {
            self.ended.push(amount);
        }
        if sure || is_then(recipe, t) {
            add(&mut self.moment, amount);
        }
        let amounts = if sure {
            &mut self.known
        } else if recipe.usual {
            &mut self.guesses
        } else if recipe.unlikely {
            &mut self.unlikely
        } else {
            &mut self.others
        };
        add(amounts, amount);
    }

    /// The same, for the bonuses of the hit itself.
    fn after(&mut self, recipe: &Recipe, t: i64, amounts: Vec<f64>) {
        for amount in amounts {
            self.ended.push(amount);
            if is_then(recipe, t) {
                add(&mut self.moment, amount);
            }
            add(&mut self.unlikely, amount);
        }
    }

    /// Whether a buff that ends with the hit changes its amount.
    fn is_ending(&self) -> bool {
        let same = |a: f64| self.known.iter().any(|&b| is_near(a, b, GUESSED));
        !self.ended.iter().all(|&amount| same(amount))
    }
}

/// Whether the stats are those of the hit itself.
fn is_then(recipe: &Recipe, t: i64) -> bool {
    recipe.usual || recipe.at == t + 1
}

/// Damage read on the screen has nothing after the point: it is cut, not rounded.
fn is_near(damage: f64, amount: f64, within: f64) -> bool {
    let cut = damage.fract().abs() < f64::EPSILON;
    (damage / amount - 1.0).abs() <= within || cut && (0.0..1.0).contains(&(amount - damage))
}

/// Adds an amount, if none is as close.
fn add(amounts: &mut Vec<f64>, new: f64) {
    if !amounts.iter().any(|a| (a / new - 1.0).abs() < GUESSED) {
        amounts.push(new);
    }
}

fn verdict(scene: &Scene, member: &Member, place: usize) -> (Verdict, Tried) {
    let (verdict, tried) = compare(scene, member, place);
    let strike = scene.strikes.get(place);
    if !strike.is_some_and(|strike| phases::can_change(scene, &strike.blow.to)) {
        return (verdict, tried);
    }
    // Even the usual resistance of such an enemy is found from the hits.
    let verdict = match verdict {
        Verdict::Right | Verdict::Among => Verdict::Inferred,
        Verdict::Wrong(_) => Verdict::Unknown(Reason::Guess),
        verdict => verdict,
    };
    (verdict, tried)
}

/// A hit that nothing explains is tried again with what the file can tell a little wrong about the buffs.
fn compare(scene: &Scene, member: &Member, place: usize) -> (Verdict, Tried) {
    let Some(strike) = scene.strikes.get(place) else {
        return (Verdict::Unknown(Reason::Attack), Tried::default());
    };
    let explains =
        |verdict: &Verdict| matches!(verdict, Verdict::Right | Verdict::Among | Verdict::Inferred);
    let first = compare_with(scene, member, place, strike);
    if explains(&first.0) {
        return first;
    }
    let from = strike.blow.from.as_deref().unwrap_or_default();
    let again = scene.doubts(from, strike).into_iter().find_map(|doubt| {
        scene.doubt.set(doubt);
        let (verdict, tried) = compare_with(scene, member, place, strike);
        explains(&verdict).then_some((Verdict::Inferred, tried))
    });
    scene.doubt.set(Doubt::Nothing);
    again.unwrap_or(first)
}

/// What the recipes of a hit give.
struct Cooked {
    found: Amounts,
    missing: Option<Reason>,
    /// Nothing else is possible.
    whole: bool,
    is_empty: bool,
}

fn cook(scene: &Scene, member: &Member, place: usize, strike: &Strike) -> Cooked {
    let mut missing = None;
    let told = strike.blow.reaction.as_deref();
    // Older files only tell that there was one.
    let near = told.is_none().then(|| scene.raised_by(strike)).flatten();
    let mut found = Amounts::default();
    let from = strike.blow.from.as_deref().unwrap_or_default();
    let blessings = match (scene.can_be_blessed(from), scene.is_blessed(from, strike.t)) {
        (false, _) => &[false][..],
        (true, true) => &[true],
        (true, false) => &[false, true],
    };
    let (mut whole, mut is_empty) = (!scene.can_be_blessed(from), true);
    for &blessed in blessings {
        scene.blessed.set(blessed);
        let (recipes, all) = member.recipes(place);
        whole &= all;
        is_empty &= recipes.is_empty();
        let ways = recipes.iter().flat_map(|recipe| {
            let other = near.map(|reaction| (recipe, Some(reaction), false));
            std::iter::once((recipe, told, recipe.sure && near.is_none())).chain(other)
        });
        for (recipe, reaction, sure) in ways {
            let expected = match expected(scene, member, place, recipe, reaction, strike.t) {
                Ok(ways) => ways,
                Err(reason) => {
                    missing = missing.or(Some(reason));
                    whole = false;
                    continue;
                }
            };
            for (expected, usual) in expected {
                let sure = sure && usual;
                whole &= sure || !recipe.usual;
                found.add(recipe, strike.t, sure, expected);
            }
            found.after(
                recipe,
                strike.t,
                after(scene, member, place, recipe, reaction),
            );
        }
    }
    scene.blessed.set(false);
    Cooked {
        found,
        missing,
        whole,
        is_empty,
    }
}

fn compare_with(scene: &Scene, member: &Member, place: usize, strike: &Strike) -> (Verdict, Tried) {
    let damage = strike.blow.damage;
    let gap = |expected: f64| (damage / expected - 1.0).abs();
    let from = strike.blow.from.as_deref().unwrap_or_default();
    let Cooked {
        found,
        mut missing,
        mut whole,
        is_empty,
    } = cook(scene, member, place, strike);
    let is_ending = found.is_ending();
    let Amounts {
        mut known,
        mut guesses,
        mut others,
        mut unlikely,
        moment,
        ..
    } = found;
    // The amounts of the attack itself, when a reaction has many more.
    let mut first = None;
    match scene.alone(member, place) {
        Ok(amounts) if amounts.is_empty() => {}
        Ok(amounts) => {
            whole = false;
            first = (amounts.len() > MOST_GUESSES).then(|| known.clone());
            amounts.iter().for_each(|amount| add(&mut known, *amount));
        }
        Err(reason) => missing = missing.or(Some(reason)),
    }
    let sure = first.as_ref().map_or(known.len(), Vec::len);
    let all = known.iter().chain(&guesses).chain(&others).copied();
    let mut tried = Tried {
        amounts: all.clone().collect(),
        closest: all
            .chain(unlikely.iter().copied())
            .min_by(|a, b| gap(*a).total_cmp(&gap(*b))),
        sure,
        guessed: known.len() - sure + guesses.len() + others.len() + unlikely.len(),
    };
    let supposed = scene.sheet(from).is_some_and(|sheet| sheet.supposed);
    if supposed || scene.shift(place) != 0.0 {
        guesses.append(&mut known);
        (whole, first) = (false, None);
    }
    let fits = |amounts: &[f64], within| amounts.iter().any(|&a| is_near(damage, a, within));
    if first.is_some_and(|first| first.len() <= MOST_GUESSES && fits(&first, GUESSED)) {
        return (Verdict::Among, tried);
    }
    if let Some(verdict) = by_known(damage, &known) {
        let doubtful = is_ending && matches!(verdict, Verdict::Right);
        let verdict = if doubtful { Verdict::Inferred } else { verdict };
        return (verdict, tried);
    }
    // The likely ones first: the limit is for those that had to be looked at.
    if missing.is_none() && fits(&moment, GUESSED) && moment.len() <= MOST_GUESSES {
        tried.guessed = moment.len();
        return (Verdict::Inferred, tried);
    }
    for more in [&mut Vec::new(), &mut others, &mut unlikely] {
        guesses.append(more);
        if fits(&guesses, GUESSED) && guesses.len() <= MOST_GUESSES {
            tried.guessed = guesses.len();
            return (Verdict::Inferred, tried);
        }
    }
    let closest = known.into_iter().min_by(|a, b| gap(*a).total_cmp(&gap(*b)));
    let verdict = match closest {
        Some(_) if whole && !fits(&guesses, TOLERANCE) && scene.is_changing(strike) => {
            Verdict::Unknown(Reason::Changing)
        }
        Some(expected) if whole && !fits(&guesses, TOLERANCE) => Verdict::Wrong(expected),
        _ if !member.knows(place) => Verdict::Unknown(missing.unwrap_or(Reason::Attack)),
        // None of its stats could be worked out.
        _ if is_empty => Verdict::Unknown(missing.unwrap_or(Reason::Amount)),
        _ => Verdict::Unknown(missing.unwrap_or(Reason::Guess)),
    };
    (verdict, tried)
}

/// `None` if it is none of the amounts worked out without a guess.
fn by_known(damage: f64, known: &[f64]) -> Option<Verdict> {
    let fits = |within| known.iter().any(|&amount| is_near(damage, amount, within));
    match known.len() {
        1 => fits(TOLERANCE).then_some(Verdict::Right),
        2..=MOST_GUESSES => fits(GUESSED).then_some(Verdict::Among),
        // The more there are, the closer one has to be.
        most @ ..=MOST_SHARES if fits(GUESSED * MOST_GUESSES as f64 / most as f64) => {
            Some(Verdict::Inferred)
        }
        _ => fits(GUESSED).then_some(Verdict::Unknown(Reason::Guess)),
    }
}

/// What a hit is worth once the buffs of that very moment have started and ended, if there are any.
fn after(
    scene: &Scene,
    member: &Member,
    place: usize,
    recipe: &Recipe,
    raised: Option<&str>,
) -> Vec<f64> {
    let Some(strike) = scene.strikes.get(place) else {
        return Vec::new();
    };
    let from = strike.blow.from.as_deref().unwrap_or_default();
    if !scene.turns(from, strike.t) {
        return Vec::new();
    }
    let ways = expected(scene, member, place, recipe, raised, strike.t + 1).unwrap_or_default();
    ways.into_iter().map(|(amount, _)| amount).collect()
}

/// `raised` is the reaction that raised the hit, `t` when its own bonuses are read. Each amount
/// that it can have, and whether it is the usual one.
fn expected(
    scene: &Scene,
    member: &Member,
    place: usize,
    recipe: &Recipe,
    raised: Option<&str>,
    t: i64,
) -> Result<Vec<(f64, bool)>, Reason> {
    let strike = scene.strikes.get(place).ok_or(Reason::Attack)?;
    let blow = strike.blow;
    let element = blow.element.as_deref().ok_or(Reason::Attack)?;
    let from = blow.from.as_deref().ok_or(Reason::Character)?;
    let sheet = scene.sheet(from).ok_or(Reason::Gear)?;
    let kind = recipe.attack.kind.as_deref().or(strike.action);
    let read = if recipe.kept { recipe.at } else { t };
    let direct = recipe.attack.direct.as_deref();
    // The character's own attacks do not keep their bonuses, without a rule that says so.
    let stats = if !strike.is_launched() && !recipe.usual {
        t
    } else {
        recipe.at
    };
    let given = scene.on_hit(place, (read, stats), kind, recipe.attack);
    let ways = given.ok_or(Reason::Amount)?.ways();
    if ways.is_empty() {
        return Err(Reason::Amount);
    }
    let plain = |stat: &str| scene.plain(stat, from, recipe.at).ok_or(Reason::Amount);
    let own_crit = if blow.crit.ok_or(Reason::Attack)? {
        Some(1.0 + sheet.get("critDMG_") + plain("crit_damage")? + recipe.crit_damage)
    } else {
        None
    };
    let crit = |given: &Given| own_crit.map_or(1.0, |own| own + given.crit_damage);
    let resisted =
        resisted(scene.resistance(strike, element).ok_or(Reason::Enemy)? + scene.shift(place));
    if let Some(reaction) = direct {
        let mastery = scene.stat("@em", from, recipe.at);
        let mastery = mastery.ok_or(Reason::Amount)?;
        let multiplier = scene.latest(&format!("{reaction}_multiplier"), from, strike.t);
        let bonus =
            1.0 + 6.0 * mastery / (mastery + 2000.0) + plain(&format!("{reaction}_reaction"))?;
        let bonus = bonus + recipe.bonus;
        let factors = member.team_factors(reaction, strike.t);
        let (more, all) = factors.ok_or(Reason::Amount)?;
        let multiplier = multiplier.unwrap_or(match reaction {
            "lunar_charged" => 3.0,
            "lunar_crystallize" => 1.6,
            _ => 1.0,
        });
        let hit = |given: &Given| {
            let hit = recipe.base * more * multiplier * bonus + given.flat + recipe.added;
            hit * all * crit(given) * resisted
        };
        return Ok(ways
            .iter()
            .map(|(given, sure)| (hit(given), *sure))
            .collect());
    }
    let (mut flat, mut times) = (recipe.added, 1.0);
    if let Some(reaction) = raised {
        let raise = Raise::new(reaction, element).ok_or(Reason::Reaction)?;
        let read = match raise {
            Raise::Times(_) => recipe.at,
            Raise::Plus(_) => strike.t,
        };
        let mastery = scene.stat("@em", from, read);
        let mastery = mastery.ok_or(Reason::Amount)?;
        let more = plain(&format!("{reaction}_reaction"))?;
        match raise {
            Raise::Times(multiplier) => {
                times = multiplier * (1.0 + 2.78 * mastery / (mastery + 1400.0) + more);
            }
            Raise::Plus(share) => {
                let level = member.reaction_level().ok_or(Reason::Reaction)?;
                flat += share * level * (1.0 + 5.0 * mastery / (mastery + 1200.0) + more);
            }
        }
    }
    let level = f64::from(sheet.character.level);
    let own = 1.0 + sheet.get("dmg_") + sheet.get(&format!("{element}_dmg_")) + recipe.bonus
        - scene.avoided(strike).ok_or(Reason::Enemy)?;
    let amounts = ways.iter().map(|(given, sure)| {
        let defended = defended(strike, scene, level, given.ignored_def + recipe.ignored_def)?;
        let hit = (recipe.base + flat + given.flat) * times * (own + given.bonus);
        Ok((hit * crit(given) * defended * resisted, *sure))
    });
    amounts.collect()
}

/// What a reaction does to the hit that triggers it.
enum Raise {
    Times(f64),
    /// Flat damage: a share of an amount that goes by the character's level.
    Plus(f64),
}

impl Raise {
    fn new(reaction: &str, element: &str) -> Option<Self> {
        Some(match (reaction, element) {
            ("vaporize", "hydro") | ("melt", "pyro") => Self::Times(2.0),
            ("vaporize", "pyro") | ("melt", "cryo") => Self::Times(1.5),
            ("aggravate", "electro") => Self::Plus(1.15),
            ("spread", "dendro") => Self::Plus(1.25),
            _ => return None,
        })
    }
}

/// What the DEF of the enemy leaves.
fn defended(strike: &Strike, scene: &Scene, level: f64, ignored: f64) -> Result<f64, Reason> {
    let enemy = &strike.blow.to;
    let known = scene.enemy(enemy).and_then(|enemy| enemy.level);
    let left = scene.defense(enemy, strike.t).ok_or(Reason::Amount)?;
    let defense = f64::from(known.ok_or(Reason::Enemy)?) + 100.0;
    Ok((level + 100.0) / (level + 100.0 + defense * left * (1.0 - ignored).max(0.0)))
}

/// What is left of the damage.
fn resisted(resistance: f64) -> f64 {
    if resistance < 0.0 {
        1.0 - resistance / 2.0
    } else if resistance < 0.75 {
        1.0 - resistance
    } else {
        1.0 / (1.0 + 4.0 * resistance)
    }
}
