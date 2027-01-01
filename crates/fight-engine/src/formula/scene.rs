//! What surrounds a hit: who was on the field, the buffs, the hits before it.

use std::collections::HashMap;

use super::Raise;
use super::expression::work_out;
use super::given::{self, ALWAYS};
use super::rules::{Follows, Named, RULES};
use super::stats::Sheet;
use crate::file::{Blow, Buff, Change, Enemy, File, What};
use crate::tables::{Attack, Limit, Tables};

/// Between a reaction and the hit that it raises.
const TOGETHER: i64 = 200;
/// A hit sent just before the end of a buff can come after it.
const LATE: i64 = 60;
const MOST_MAYBE: usize = 3;

pub(super) struct Scene<'a> {
    pub file: &'a File,
    tables: &'a Tables,
    sheets: HashMap<&'a str, Sheet<'a>>,
    /// The hits of the team.
    pub strikes: Vec<Strike<'a>>,
    buffs: Vec<(i64, Buff)>,
    swaps: Vec<(i64, &'a str)>,
}

pub(super) struct Strike<'a> {
    /// In `events`.
    pub index: usize,
    pub t: i64,
    pub blow: &'a Blow,
    pub absorbed: bool,
    /// `normal`, `charged` or `plunge`.
    pub action: Option<&'a str>,
    pub step: Option<usize>,
    /// For a skill or a burst, that of the last normal attack: it can be one that they change.
    pub near: Option<usize>,
}

impl Strike<'_> {
    pub fn kind(&self) -> Option<&str> {
        let origin = self.blow.origin.as_deref();
        self.action
            .or(origin.filter(|o| matches!(*o, "skill" | "burst")))
    }
}

/// What buffs add to one hit.
#[derive(Default)]
pub(super) struct Given {
    pub flat: f64,
    pub bonus: f64,
    pub crit_damage: f64,
    /// The share of the DEF of the enemy.
    pub ignored_def: f64,
    /// Nothing in the file tells if the hit has these.
    pub maybe: Vec<Maybe>,
}

#[derive(Clone, Copy)]
pub(super) struct Maybe {
    pub stat: Stat,
    pub value: f64,
    /// It usually has it.
    pub likely: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Stat {
    Flat,
    Bonus,
    CritDamage,
    IgnoredDef,
}

impl Given {
    fn add(&mut self, stat: Stat, value: f64) {
        *match stat {
            Stat::Flat => &mut self.flat,
            Stat::Bonus => &mut self.bonus,
            Stat::CritDamage => &mut self.crit_damage,
            Stat::IgnoredDef => &mut self.ignored_def,
        } += value;
    }

    /// Each way to have some of them, and whether it is the usual one. Nothing with too many.
    pub fn ways(self) -> Vec<(Self, bool)> {
        if self.maybe.len() > MOST_MAYBE {
            return Vec::new();
        }
        let mut ways = Vec::new();
        for choice in 0..1_usize << self.maybe.len() {
            let mut way = Self {
                maybe: Vec::new(),
                ..self
            };
            let mut sure = true;
            for (index, maybe) in self.maybe.iter().enumerate() {
                let has = choice >> index & 1 == 1;
                sure &= has && maybe.likely;
                if has {
                    way.add(maybe.stat, maybe.value);
                }
            }
            ways.push((way, sure));
        }
        ways
    }
}

impl<'a> Scene<'a> {
    pub fn new(file: &'a File, tables: &'a Tables) -> Self {
        let mut scene = Self {
            file,
            tables,
            sheets: HashMap::new(),
            strikes: Vec::new(),
            buffs: Vec::new(),
            swaps: Vec::new(),
        };
        if let Some(build) = &file.build {
            let sheets = file.team.iter().filter_map(|member| {
                let sheet = Sheet::new(build, member.key.as_deref()?, tables)?;
                Some((member.name.as_str(), sheet))
            });
            scene.sheets = sheets.collect();
        }
        // Older files do not tell which attack a hit is from: it is the last one started.
        let mut started: HashMap<&str, (&str, Option<usize>)> = HashMap::new();
        for (index, event) in file.events.iter().enumerate() {
            let t = event.t;
            match &event.what {
                What::Hit(blow) | What::Absorbed(blow) if scene.is_ours(blow) => {
                    let absorbed = matches!(event.what, What::Absorbed(_));
                    let told = blow.action.as_deref().map(|action| (action, blow.step));
                    let last = blow.from.as_deref().and_then(|from| started.get(from));
                    let last = last.filter(|_| blow.origin.as_deref() == Some("attack"));
                    let near = blow.from.as_deref().and_then(|from| started.get(from));
                    let near = near.filter(|(action, _)| *action == "normal" && told.is_none());
                    let (action, step) = told.or(last.copied()).unzip();
                    scene.strikes.push(Strike {
                        index,
                        t,
                        blow,
                        absorbed,
                        action,
                        step: step.flatten(),
                        near: near.and_then(|(_, step)| *step),
                    });
                }
                What::Swap { to } => scene.swaps.push((t, to)),
                What::Move { by, action, step }
                    if matches!(action.as_str(), "normal" | "charged" | "plunge") =>
                {
                    started.insert(by, (action, *step));
                }
                _ => {}
            }
        }
        if scene.swaps.is_empty() {
            scene.swaps = actors(file);
        }
        scene.buffs = given::buffs(file, tables, &scene.sheets);
        scene
    }

    fn is_ours(&self, blow: &Blow) -> bool {
        let from = blow.from.as_ref();
        self.file.team.iter().any(|m| Some(&m.name) == from) && self.enemy(&blow.to).is_some()
    }

    pub fn sheet(&self, name: &str) -> Option<&Sheet<'a>> {
        self.sheets.get(name)
    }

    pub fn enemy(&self, name: &str) -> Option<&'a Enemy> {
        self.file.enemies.iter().find(|enemy| enemy.name == name)
    }

    /// The reaction that may have raised a hit, when the hit does not tell.
    pub fn raised_by(&self, strike: &Strike) -> Option<&'a str> {
        let blow = strike.blow;
        let events = self.file.events.iter();
        let mut around = events.filter(|event| (event.t - strike.t).abs() <= TOGETHER);
        around.find_map(|event| match &event.what {
            What::Reaction { from, to, reaction } => {
                let reaction = reaction.as_deref()?;
                let same = *from == blow.from && to.as_ref() == Some(&blow.to);
                let raises = Raise::new(reaction, blow.element.as_deref()?).is_some();
                (same && raises).then_some(reaction)
            }
            _ => None,
        })
    }

    fn is_on_field(&self, name: &str, t: i64) -> bool {
        let last = self.swaps.iter().take_while(|(at, _)| *at <= t).last();
        last.is_some_and(|(_, on)| *on == name)
    }

    /// How long someone has been on the field.
    fn time_on_field(&self, name: &str, t: i64) -> Option<i64> {
        let mut since = None;
        for (at, on) in self.swaps.iter().take_while(|(at, _)| *at <= t) {
            since = (*on == name).then(|| since.unwrap_or(*at));
        }
        since.map(|since| t - since)
    }

    /// The buffs on someone, and when they were given.
    pub fn on(&self, name: &str, t: i64) -> impl Iterator<Item = (i64, &Buff)> {
        let active = |(at, buff): &(i64, &Buff)| {
            buff.to == name
                && *at < t
                && buff.until.is_none_or(|until| t <= until + late(buff))
                && buff
                    .on_field
                    .is_none_or(|on| on == self.is_on_field(name, t))
        };
        let all = self.buffs.iter().map(|(at, buff)| (*at, buff));
        let active: Vec<_> = all.filter(active).collect();
        let latest = |ability| {
            let same = active.iter().filter(|(_, buff)| step(buff) == ability);
            same.map(|(at, _)| *at).max()
        };
        let kept = active.iter().filter(|(at, buff)| {
            let ability = step(buff);
            ability.is_none() || latest(ability) == Some(*at)
        });
        kept.copied().collect::<Vec<_>>().into_iter()
    }

    /// The sum of a stat given for every attack.
    pub fn plain(&self, stat: &str, name: &str, t: i64) -> Option<f64> {
        self.sum(stat, name, t, None, false)
    }

    /// With `untold` instead of an amount that the file does not have. `own`: without what
    /// effects give as a share of another stat.
    fn sum(&self, stat: &str, name: &str, t: i64, untold: Option<f64>, own: bool) -> Option<f64> {
        let shares = |buff: &Buff| {
            let ability = buff.ability.hash().filter(|_| own);
            let extra = ability.and_then(|ability| self.tables.extra.get(&ability));
            extra.is_some_and(|stats| stats.iter().any(|extra| extra == stat))
        };
        let plain = |change: &&Change| {
            change.stat == stat
                && change.attacks.is_empty()
                && change.elements.is_empty()
                && change.reactions.is_empty()
        };
        let mut sum = 0.0;
        for (_, buff) in self.on(name, t).filter(|(_, buff)| !shares(buff)) {
            for change in buff.stats.iter().filter(plain) {
                // It only matters for a hit that the reaction raises.
                let boosted =
                    stat.ends_with("_reaction") && buff.only.as_deref() == Some("boosted");
                let value = change.value.filter(|_| buff.only.is_none() || boosted);
                sum += value.or(untold)?;
            }
        }
        Some(sum)
    }

    /// A stat of `@` formulas.
    pub fn stat(&self, stat: &str, name: &str, t: i64) -> Option<f64> {
        self.stat_with(stat, name, t, None)
    }

    /// Enough to know that a stat reaches a limit, without all the amounts.
    pub fn stat_at_least(&self, stat: &str, name: &str, t: i64) -> Option<f64> {
        self.stat_with(stat, name, t, Some(0.0))
    }

    fn stat_with(&self, stat: &str, name: &str, t: i64, untold: Option<f64>) -> Option<f64> {
        let sheet = self.sheet(name)?;
        let own = stat.strip_prefix("@own_");
        let plain = |stat: &str| self.sum(stat, name, t, untold, own.is_some());
        let grown = |stat: &str| {
            let share = 1.0 + sheet.get(&format!("{stat}_")) + plain(&format!("{stat}%"))?;
            Some(sheet.get(&format!("base_{stat}")) * share + sheet.get(stat) + plain(stat)?)
        };
        match own.or(stat.strip_prefix('@'))? {
            stat @ ("atk" | "hp" | "def") => grown(stat),
            "base_atk" => Some(sheet.get("base_atk")),
            "em" => Some(sheet.get("eleMas") + plain("em")?),
            "recharge" => Some(sheet.get("enerRech_") + plain("recharge")?),
            "heal" => Some(sheet.get("heal_") + plain("healing")?),
            _ => None,
        }
    }

    /// When the buffs of someone changed, the latest first.
    pub fn changes(&self, name: &str, from: i64, to: i64) -> Vec<i64> {
        let own = self.buffs.iter().filter(|(_, buff)| buff.to == name);
        let times = own.flat_map(|(at, buff)| [Some(*at), buff.until]);
        let mut times: Vec<_> = times.flatten().filter(|t| (from..to).contains(t)).collect();
        times.sort_unstable_by(|a, b| b.cmp(a));
        times.dedup();
        times
    }

    /// The latest amount of a stat that does not add up.
    pub fn latest(&self, stat: &str, name: &str, t: i64) -> Option<f64> {
        let changes = self.on(name, t).flat_map(|(_, buff)| &buff.stats);
        changes.filter(|change| change.stat == stat).last()?.value
    }

    pub fn resistance(&self, enemy: &str, element: &str, t: i64) -> Option<f64> {
        let usual = *self.enemy(enemy)?.resistances.get(element)?;
        let own = format!("{element}_resist");
        Some(usual + self.plain("resist", enemy, t)? + self.plain(&own, enemy, t)?)
    }

    /// Whether the file already tells the flat damage of an effect.
    pub fn adds_flat(&self, ability: u64, name: &str, t: i64) -> bool {
        self.on(name, t).any(|(_, buff)| {
            let flat = |change: &Change| change.stat == "flat_damage";
            buff.ability.hash() == Some(ability) && buff.stats.iter().any(flat)
        })
    }

    /// Whether the file tells an amount of this effect.
    pub fn tells(&self, ability: &Named, name: &str, t: i64) -> bool {
        self.on(name, t).any(|(_, buff)| {
            ability.is(&buff.ability) && buff.stats.iter().any(|change| change.value.is_some())
        })
    }

    /// What is left of the DEF of an enemy.
    pub fn defense(&self, enemy: &str, t: i64) -> Option<f64> {
        if self.plain("def", enemy, t)? != 0.0 {
            return None;
        }
        Some((1.0 + self.plain("def%", enemy, t)?).max(0.1))
    }

    /// What buffs give to the hit itself. `attack` is the one it can be.
    pub fn on_hit(
        &self,
        place: usize,
        t: i64,
        kind: Option<&str>,
        attack: &Attack,
    ) -> Option<Given> {
        let reaction = attack.direct.as_deref();
        let strike = self.strikes.get(place)?;
        let blow = strike.blow;
        let (from, element) = (blow.from.as_deref()?, blow.element.as_deref()?);
        let own = format!("{element}_damage");
        let mut given = Given::default();
        for (at, buff) in self.on(from, t) {
            if buff.on_cryo && !blow.on_cryo || self.is_used_up(at, buff, place) {
                continue;
            }
            let own_reach =
                |c: &Change| c.reach.is_none() || attack.reach.is_none() || c.reach == attack.reach;
            for change in buff.stats.iter().filter(|change| own_reach(change)) {
                let limited = self.allows(buff, change, attack);
                if !applies(change, kind, element, reaction, limited) {
                    continue;
                }
                let scoped = !change.attacks.is_empty()
                    || !change.elements.is_empty()
                    || !change.reactions.is_empty();
                let near = at == ALWAYS && RULES.near.iter().any(|r| r.ability.is(&buff.ability));
                let stat = match change.stat.as_str() {
                    "flat_damage" => Stat::Flat,
                    "crit_damage" if scoped && blow.crit == Some(true) => Stat::CritDamage,
                    "damage" => Stat::Bonus,
                    "ignored_def" => Stat::IgnoredDef,
                    stat if stat == own => Stat::Bonus,
                    _ => continue,
                };
                if change.value.is_none() && self.has_rule(buff, from, kind, element) {
                    continue;
                }
                if change.reach.is_some() && attack.reach.is_none() {
                    return None;
                }
                let only = match buff.only.as_deref() {
                    None => false,
                    Some("boosted") if blow.reaction.is_some() => false,
                    Some("some_attacks") => limited.is_none(),
                    Some(_) => true,
                };
                let follows = self.follows(buff);
                let untold = RULES.untold.iter().find(|r| r.ability.is(&buff.ability));
                let maybe = near || only || follows.is_some_and(|rule| rule.maybe);
                let value = match (follows, untold) {
                    (Some(rule), _) if rule.untold => match change.value {
                        Some(value) => value,
                        None => self.stat(&rule.stat, buff.from.as_deref()?, at)? * rule.ratio,
                    },
                    (Some(rule), _) => {
                        let amount = self.stat(&rule.stat, buff.from.as_deref()?, t)? * rule.ratio;
                        rule.most.map_or(amount, |most| amount.min(most))
                    }
                    (_, Some(rule)) => change.value.unwrap_or_else(|| {
                        let back = rule.off_field.zip(self.time_on_field(from, strike.t));
                        let gone = back.is_some_and(|(kept, time)| time > kept);
                        if gone { 0.0 } else { rule.value }
                    }),
                    _ => match &change.formula {
                        Some(formula) => work_out(formula, |stat| self.stat(stat, from, t))?,
                        None => change.value?,
                    },
                };
                if maybe {
                    let likely = near;
                    given.maybe.push(Maybe {
                        stat,
                        value,
                        likely,
                    });
                } else {
                    given.add(stat, value);
                }
            }
        }
        Some(given)
    }

    fn follows(&self, buff: &Buff) -> Option<&'static Follows> {
        let from = buff.from.as_deref().and_then(|from| self.sheet(from));
        let constellation = from.map_or(0, |sheet| sheet.character.constellation);
        let rules = RULES.follows.iter();
        rules
            .filter(|r| r.ability.is(&buff.ability) && r.constellation <= constellation)
            .max_by_key(|rule| rule.constellation)
    }

    /// Whether the game's own limits let an attack have a bonus. Nothing if they are not known.
    fn allows(&self, buff: &Buff, change: &Change, attack: &Attack) -> Option<bool> {
        let limits = self.tables.limits.get(&buff.ability.hash()?)?;
        let limits = limits.get(&change.stat)?;
        if attack.tags.is_empty() {
            return None;
        }
        let allows = |limit: &Limit| {
            (limit.tags.is_empty() || limit.tags.iter().any(|tag| attack.tags.contains(tag)))
                && (limit.reach.is_none() || attack.reach.is_none() || limit.reach == attack.reach)
                && (!limit.blunt || attack.blunt)
                && (!limit.strong || !attack.weak)
        };
        // The effect can give several bonuses of a kind: what the file tells picks one.
        let told = &change.attacks;
        let same = |limit: &&Limit| limit.attacks == *told;
        let part = |limit: &&Limit| {
            !limit.attacks.is_empty() && limit.attacks.iter().all(|kind| told.contains(kind))
        };
        Some(if limits.iter().any(|limit| same(&limit)) {
            limits.iter().filter(same).any(allows)
        } else if limits.iter().any(|limit| part(&limit)) {
            limits.iter().filter(part).any(allows)
        } else {
            limits.iter().any(allows)
        })
    }

    /// Whether `Member::bonus` works out what this buff has no amount for.
    fn has_rule(&self, buff: &Buff, from: &str, kind: Option<&str>, element: &str) -> bool {
        let key = self.sheet(from).map(|sheet| &sheet.character.key);
        RULES.bonus.iter().any(|rule| {
            let started = rule.started.as_ref().map(|started| &started.buff);
            let told_by = started.or(rule.told_by.as_ref());
            told_by.is_some_and(|told_by| told_by.is(&buff.ability))
                && key == Some(&rule.of)
                && kind == Some(&rule.kind)
                && rule.element.as_deref().is_none_or(|known| known == element)
        })
    }

    /// Whether earlier hits took all those of a buff. Its holders share them, in the same state
    /// on or off the field. Who gives it takes none.
    fn is_used_up(&self, at: i64, buff: &Buff, place: usize) -> bool {
        let Some(hits) = buff.hits else {
            return false;
        };
        let used = self.strikes.iter().take(place).filter(|strike| {
            let (from, element) = (&strike.blow.from, strike.blow.element.as_deref());
            strike.t > at
                && *from != buff.from
                && buff.stats.iter().any(|change| {
                    element.is_some_and(|element| change.elements.iter().any(|e| e == element))
                })
                && from.as_deref().is_some_and(|from| {
                    let on_field = self.is_on_field(from, strike.t);
                    buff.on_field.is_none_or(|on| on == on_field)
                })
        });
        used.count() >= hits
    }
}

/// Older files have no `swap`: who acts is on the field.
fn actors(file: &File) -> Vec<(i64, &str)> {
    let acts = file.events.iter().filter_map(|event| match &event.what {
        What::Press { by, .. } | What::Move { by, .. } => Some((event.t, by.as_str())),
        _ => None,
    });
    acts.collect()
}

/// The effect whose amounts replace each other.
fn step(buff: &Buff) -> Option<u64> {
    let gives_atk = buff
        .stats
        .iter()
        .any(|change| change.stat.starts_with("atk"));
    let mut replaced = RULES.replaced.iter().filter(|_| gives_atk);
    let known = replaced.any(|ability| ability.is(&buff.ability));
    buff.ability.hash().filter(|_| known)
}

fn late(buff: &Buff) -> i64 {
    if buff.hits.is_some() { LATE } else { 0 }
}

/// `limited`: what the game's own limits say, if they are known.
fn applies(
    change: &Change,
    kind: Option<&str>,
    element: &str,
    reaction: Option<&str>,
    limited: Option<bool>,
) -> bool {
    limited.unwrap_or_else(|| {
        change.attacks.is_empty() || change.attacks.iter().any(|a| Some(a.as_str()) == kind)
    }) && (change.elements.is_empty() || change.elements.iter().any(|e| e == element))
        && (change.reactions.is_empty()
            || change
                .reactions
                .iter()
                .any(|r| Some(r.as_str()) == reaction))
}
