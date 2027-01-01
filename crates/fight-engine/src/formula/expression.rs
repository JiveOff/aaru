//! The game's formulas. What the game sets during the fight is not in the file: a formula is
//! then worked out with each of the values it can have.

use std::collections::HashMap;

use super::rules::{RULES, at_constellation};
use crate::tables::{Formula, Tables, Token};

/// Above it, a hit would fit by chance.
const MOST_WAYS: usize = 64;
/// What grows more times than this is only tried at its limit.
const MOST_COUNTED: f64 = 12.0;

/// What is known when a hit is worked out.
pub(super) type Talents<'a> = HashMap<&'a str, HashMap<String, &'a [f64]>>;

pub(super) struct Known<'a> {
    pub tables: &'a Tables,
    /// The numbers of each talent, at the level of the character.
    pub talents: &'a HashMap<String, &'a [f64]>,
    pub key: &'a str,
    /// Those of the others, by character: an attack can be from the talent of a teammate.
    pub others: &'a Talents<'a>,
    pub constellation: u32,
    pub params: HashMap<&'a str, Pinned>,
    /// By name, such as `@atk`.
    pub stat: &'a dyn Fn(&str) -> Option<f64>,
}

/// A parameter told by `rules.toml`.
#[derive(Clone)]
pub(super) enum Pinned {
    Value(f64),
    /// One of them, or another that is not known, even when there is only one.
    Among(Vec<f64>),
    /// Which of the values that the game gives it.
    Nth(usize),
}

impl Pinned {
    pub fn one_of(values: Vec<f64>) -> Self {
        match values.as_slice() {
            [value] => Self::Value(*value),
            _ => Self::Among(values),
        }
    }
}

/// One of the values that the game can give to a parameter.
#[derive(PartialEq)]
enum Choice<'a> {
    /// With the ability of its parameters.
    Formula(u64, &'a Formula),
    Amount(f64),
    Any,
}

/// The values of a formula.
#[derive(Debug, Default)]
pub(super) struct Values {
    pub all: Vec<f64>,
    /// It cannot have another one.
    pub sure: bool,
    /// It can be 0 too.
    pub zero: bool,
}

impl Values {
    pub fn one(value: f64) -> Self {
        Self {
            all: vec![value],
            sure: true,
            zero: false,
        }
    }

    /// Either these or the others.
    pub fn or(mut self, others: Self) -> Self {
        let count = self.all.len();
        for value in others.all {
            self.add(value);
        }
        self.sure &= others.sure && self.all.len() == count;
        self
    }

    /// Each of these with each of the others.
    pub fn plus(&self, others: &Self) -> Self {
        let none = (others.zero || others.all.is_empty()).then_some(0.0);
        let others_all = others.all.iter().copied().chain(none);
        let sums = others_all.flat_map(|other| self.all.iter().map(move |value| value + other));
        Self {
            all: sums.collect(),
            sure: self.sure && others.sure && !(others.zero && !others.all.is_empty()),
            zero: false,
        }
    }

    fn add(&mut self, value: f64) {
        let same = |known: &f64| (known / value - 1.0).abs() < 1e-9;
        if !self.all.iter().any(same) {
            self.all.push(value);
        }
    }
}

/// The value taken by each parameter that can have many, and how many it has.
#[derive(Default)]
struct Way<'a> {
    taken: Vec<((u64, &'a str), usize, usize)>,
    /// Being worked out, as some refer to themselves.
    open: Vec<(u64, &'a str)>,
    /// One of the values is only likely.
    supposed: bool,
}

impl<'a> Way<'a> {
    /// Which of its values a parameter has, among this many.
    fn take(&mut self, param: (u64, &'a str), count: usize) -> usize {
        if let Some((_, taken, _)) = self.taken.iter().find(|(known, ..)| *known == param) {
            return *taken;
        }
        self.taken.push((param, 0, count));
        0
    }

    /// `false` after the last one.
    fn next(&mut self) -> bool {
        while let Some((_, taken, count)) = self.taken.last_mut() {
            *taken += 1;
            if taken < count {
                return true;
            }
            self.taken.pop();
        }
        false
    }
}

impl<'a> Known<'a> {
    /// Without 0: the hit happened.
    pub fn values(&self, ability: u64, formula: &'a Formula) -> Values {
        if formula.is_empty() {
            return Values {
                all: Vec::new(),
                sure: true,
                zero: false,
            };
        }
        let mut way = Way::default();
        let mut found = Values::default();
        let mut lost = false;
        for _ in 0..MOST_WAYS {
            way.open.clear();
            match self.value(ability, formula, &mut way) {
                Some(value) if value > 0.0 => found.add(value),
                Some(_) => found.zero = true,
                None => lost = true,
            }
            if !way.next() {
                found.sure = found.all.len() <= 1 && !lost && !way.supposed;
                return found;
            }
        }
        Values::default()
    }

    fn value(&self, ability: u64, formula: &'a Formula, way: &mut Way<'a>) -> Option<f64> {
        let mut stack = Vec::new();
        for token in formula {
            let value = match token {
                Token::Number(number) => *number,
                Token::Name(name) => match operation(name) {
                    Some(operation) => {
                        let (second, first) = (stack.pop()?, stack.pop()?);
                        operation(first, second)
                    }
                    None if name.starts_with('@') => (self.stat)(name)?,
                    None => self.param(ability, name, way)?,
                },
            };
            stack.push(value);
        }
        stack.pop().filter(|_| stack.is_empty())
    }

    /// A parameter with only one value.
    pub fn single_param(&self, ability: u64, name: &'a str) -> Option<f64> {
        let mut way = Way::default();
        let value = self.param(ability, name, &mut way);
        value.filter(|_| way.taken.is_empty())
    }

    /// A formula with only one value.
    pub fn single(
        &self,
        ability: u64,
        formula: &'a Formula,
        open: &[(u64, &'a str)],
    ) -> Option<f64> {
        let open = open.to_vec();
        let mut way = Way {
            open,
            ..Way::default()
        };
        let value = self.value(ability, formula, &mut way);
        value.filter(|_| way.taken.is_empty())
    }

    fn param(&self, ability: u64, name: &'a str, way: &mut Way<'a>) -> Option<f64> {
        let pinned = self.params.get(name);
        if let Some(Pinned::Value(value)) = pinned {
            return Some(*value);
        }
        if let Some(Pinned::Among(values)) = pinned {
            way.supposed = true;
            let taken = way.take((ability, name), values.len());
            return values.get(taken).copied();
        }
        let param = self.tables.abilities.get(&ability)?.params.get(name)?;
        if let Some(Pinned::Nth(index)) = pinned {
            let (there, formula, _) = param.values.get(*index)?.as_ref()?;
            return self.value(*there, formula, way);
        }
        let open = |needs: &[String]| has(needs, |talent| self.talents.contains_key(talent));
        let listed = param.values.iter().filter(|value| match value {
            Some((.., needs)) => open(needs),
            None => true,
        });
        let mut values: Vec<_> = listed
            .map(|value| match value {
                Some((_, formula, _)) if let [Token::Number(amount)] = formula.as_slice() => {
                    Choice::Amount(*amount)
                }
                Some((there, formula, _)) => Choice::Formula(*there, formula),
                None => Choice::Any,
            })
            .collect();
        let own = if param.start.is_none() && param.changes.is_empty() {
            None
        } else {
            Some(self.changed(param)?)
        };
        // A stat that the game keeps aside.
        let stat = values.iter().find_map(|value| match value {
            Choice::Formula(there, formula) => match formula.as_slice() {
                [Token::Name(name)] if name.starts_with('@') => Some((*there, *formula)),
                _ => None,
            },
            _ => None,
        });
        if let Some((there, formula)) = stat {
            return self.value(there, formula, way);
        }
        let here = (ability, name);
        if way.open.contains(&here) {
            return None;
        }
        way.open.push(here);
        for (there, most, _, each) in param.counted.iter().filter(|(.., needs, _)| open(needs)) {
            let most = self.single(*there, most, &way.open);
            let each = self.single(*there, each, &way.open);
            let count = most.zip(each).map(|(most, each)| most / each);
            match count.zip(each).filter(|(count, _)| *count <= MOST_COUNTED) {
                Some((count, each)) => {
                    let all = (1..=count as usize).map(|n| n as f64 * each);
                    values.extend(all.map(Choice::Amount));
                }
                None => values.extend(most.map(Choice::Amount).into_iter().chain([Choice::Any])),
            }
        }
        way.open.pop();
        // It may not have grown yet.
        let starts = own.is_some() || !param.counted.is_empty();
        let rule = RULES.count.iter().find(|rule| rule.param == name);
        if let Some(most) = rule.and_then(|rule| at_constellation(&rule.most, self.constellation)) {
            values.extend((1..=most).map(|n| Choice::Amount(n as f64)));
        }
        let mut kept: Vec<Choice> = Vec::new();
        for value in values {
            if !kept.contains(&value) {
                kept.push(value);
            }
        }
        let values = kept;
        let index = match (values.len(), own) {
            // What sets it is for others: it stays as it was.
            (0, None) if !(param.values.is_empty() && param.counted.is_empty()) => {
                return Some(0.0);
            }
            (0, own) => return own,
            (1, _) if !starts => 1,
            (count, _) => way.take(here, count + 1),
        };
        let Some(index) = index.checked_sub(1) else {
            return Some(own.unwrap_or_default());
        };
        match values.get(index)? {
            Choice::Amount(amount) => Some(*amount),
            Choice::Any => None,
            Choice::Formula(there, formula) => {
                way.open.push(here);
                let value = self.value(*there, formula, way);
                way.open.pop();
                value
            }
        }
    }

    /// What the talents of the character make of a parameter.
    fn changed(&self, param: &'a crate::tables::Param) -> Option<f64> {
        let mut value = param.start.unwrap_or_default();
        for (key, talent, ratio, delta) in &param.changes {
            let talents = if key == self.key {
                Some(self.talents)
            } else {
                self.others.get(key.as_str())
            };
            let numbers = talents.and_then(|talents| talents.get(talent));
            if let Some(numbers) = numbers {
                let of = |formula: &Option<Formula>| match formula {
                    Some(formula) => numbered(formula, numbers),
                    None => Some(0.0),
                };
                value = value * (1.0 + of(ratio)?) + of(delta)?;
            }
        }
        Some(value)
    }
}

/// Whether the talents let something happen. With a `!`, the talent replaces it.
pub(super) fn has(needs: &[String], open: impl Fn(&str) -> bool) -> bool {
    needs.iter().all(|need| match need.strip_prefix('!') {
        Some(other) => !open(other),
        None => open(need),
    })
}

/// A formula with only the numbers of a talent.
fn numbered(formula: &Formula, numbers: &[f64]) -> Option<f64> {
    work_out(formula, |name| number(name.strip_prefix('%')?, numbers))
}

pub(super) fn work_out(formula: &Formula, named: impl Fn(&str) -> Option<f64>) -> Option<f64> {
    let mut stack = Vec::new();
    for token in formula {
        let value = match token {
            Token::Number(number) => *number,
            Token::Name(name) => match operation(name) {
                Some(operation) => {
                    let (second, first) = (stack.pop()?, stack.pop()?);
                    operation(first, second)
                }
                None => named(name)?,
            },
        };
        stack.push(value);
    }
    stack.pop().filter(|_| stack.is_empty())
}

/// From 1. The table has no zeros at the end.
pub(super) fn number(index: &str, numbers: &[f64]) -> Option<f64> {
    let index = index.parse::<usize>().ok()?.checked_sub(1)?;
    Some(numbers.get(index).copied().unwrap_or_default())
}

fn operation(name: &str) -> Option<fn(f64, f64) -> f64> {
    Some(match name {
        "+" => |a, b| a + b,
        "-" => |a, b| a - b,
        "*" => |a, b| a * b,
        "/" => |a, b| a / b,
        "max" => f64::max,
        "min" => f64::min,
        _ => return None,
    })
}
