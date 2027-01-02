//! What surrounds a hit: who was on the field, the buffs, the hits before it.

use std::cell::Cell;
use std::collections::HashMap;
use std::iter::repeat;

use super::expression::work_out;
use super::given::{self, ALWAYS, element_of};
use super::member::Member;
use super::rules::{Blessed, Consumed, Follows, Healthy, Named, RULES, counted_down};
use super::stats::Sheet;
use super::{Raise, alone, phases, thundercloud, verdict};
use crate::file::{self, Blow, Buff, Change, Enemy, File, What};
use crate::report::Reason;
use crate::tables::{Attack, Formula, Limit, Tables, Token};

/// Between a reaction and the hit that it raises.
const TOGETHER: i64 = 200;
/// A hit sent just before the end of a buff can come after it.
const LATE: i64 = 60;
/// Aaru tells nothing of a buff that is put back sooner than this.
const BLINK: i64 = 300;
/// How long after the press a burst can replace what the one before gives.
const REPLACES: i64 = 2000;
/// How much later than its time an effect for those off the field can go: seen up to 147 ms.
const LINGER: i64 = 200;
/// How long before the file tells it someone can already be on the field, or off it.
const EARLY: i64 = 50;
/// How long the damage of a reaction can take to come.
const JUST_BEFORE: i64 = 200;
/// Between a hit and the effect that it brings.
const AT_ONCE: i64 = 100;
const MOST_MAYBE: usize = 3;
/// A file with more has two teams.
const WHOLE_TEAM: usize = 4;
/// The share under which a stat has not changed.
const SAME: f64 = 1e-4;
/// Between an amount and the one worked out for the same moment, as a logarithm.
const MOST_DRIFT: f64 = 0.5;
/// Around a hit, when nothing is sure enough for a finding.
const UNSETTLED: i64 = 100;
const ELEMENTS: [&str; 8] = [
    "pyro", "hydro", "electro", "cryo", "anemo", "geo", "dendro", "physical",
];
/// The substats are rounded.
const SAME_HEALTH: f64 = 0.002;
/// Hits that must fit before a boost is supposed.
const LEAST_FITS: usize = 3;

pub(super) struct Scene<'a> {
    pub file: &'a File,
    tables: &'a Tables,
    sheets: HashMap<&'a str, Sheet<'a>>,
    /// The hits of the team.
    pub strikes: Vec<Strike<'a>>,
    buffs: Vec<(i64, Buff)>,
    swaps: Vec<(i64, &'a str)>,
    /// Of the resistances, by hit.
    shifts: HashMap<usize, f64>,
    /// Whether what Nightsoul's Blessing gives counts: both are tried.
    pub blessed: Cell<bool>,
    /// What is supposed of the buffs.
    pub doubt: Cell<Doubt>,
}

#[derive(Clone, Copy)]
pub(super) enum Doubt {
    Nothing,
    /// Those that may have been off for an instant do not count.
    Blinking,
    /// Nor do those given from then on.
    Since(i64),
    /// Nor do those that ended just before.
    Ended,
    /// Those that are kept for a while on the field are still there.
    Lingering,
    /// Who takes the field just after already has their own effects of the field.
    Arriving,
    /// Who leaves it just after has nothing of the field left.
    Leaving,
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
    /// Whether it is something that the character left behind, and not an attack of its own.
    pub fn is_launched(&self) -> bool {
        self.blow.summon || self.blow.origin.as_deref() != Some("attack")
    }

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
            shifts: HashMap::new(),
            blessed: Cell::new(false),
            doubt: Cell::new(Doubt::Nothing),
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
        scene.settle_boosts();
        scene.shifts = phases::find(&scene, tables);
        scene
    }

    fn boost(&mut self, name: &str, by: f64) {
        if let Some(sheet) = self.sheets.get_mut(name) {
            sheet.boost(by);
        }
    }

    /// Finds whose base stats are boosted.
    fn settle_boosts(&mut self) {
        for member in &self.file.team {
            let name = member.name.as_str();
            let usual = self.full_health(name);
            self.boost(name, 1.0);
            let boosted = self.full_health(name);
            let told = usual + boosted > 0;
            if told && boosted > usual {
                continue;
            }
            let fits = if told { 0 } else { self.fits(member) };
            self.boost(name, -1.0);
            if fits >= LEAST_FITS && fits > 2 * self.fits(member) {
                self.boost(name, 1.0);
                if let Some(sheet) = self.sheets.get_mut(name) {
                    sheet.supposed = true;
                }
            }
        }
    }

    /// How many times the highest HP that the file tells is the one worked out.
    fn full_health(&self, name: &str) -> usize {
        let told = self
            .file
            .events
            .iter()
            .filter_map(|event| match &event.what {
                What::Hp(level) if level.of == name => Some((event.t, level.max?)),
                _ => None,
            });
        let same = told.filter(|(t, max)| {
            let hp = self.stat("@hp", name, t + 1);
            hp.is_some_and(|hp| (max / hp - 1.0).abs() < SAME_HEALTH)
        });
        same.count()
    }

    /// The hits of a character that the formula explains.
    fn fits(&self, member: &file::Member) -> usize {
        let Some(known) = Member::new(self, self.tables, member) else {
            return 0;
        };
        let own = self.strikes.iter().enumerate();
        let own = own.filter(|(_, strike)| !strike.absorbed && known.owns(strike.blow));
        let fit = own.filter(|(place, _)| {
            let (verdict, _) = verdict(self, &known, *place);
            verdict.is_explained()
        });
        fit.count()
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

    /// Whether who deals a hit triggered this reaction with it.
    pub fn triggers(&self, strike: &Strike, wanted: &str) -> bool {
        self.file.events.iter().any(|event| {
            let same = matches!(&event.what, What::Reaction { from, reaction, .. }
                if *from == strike.blow.from && reaction.as_deref() == Some(wanted));
            same && (event.t - strike.t).abs() <= TOGETHER
        })
    }

    /// When someone last triggered a reaction, a little before its damage.
    pub fn triggered(&self, name: &str, wanted: &str, t: i64) -> Option<i64> {
        let mut before = self.file.events.iter().rev().skip_while(|e| e.t > t);
        before.find_map(|event| match &event.what {
            _ if event.t < t - JUST_BEFORE => Some(None),
            What::Reaction { from, reaction, .. }
                if from.as_deref() == Some(name) && reaction.as_deref() == Some(wanted) =>
            {
                Some(Some(event.t))
            }
            _ => None,
        })?
    }

    fn is_on_field(&self, name: &str, t: i64) -> bool {
        let last = self.swaps.iter().take_while(|(at, _)| *at <= t).last();
        last.is_some_and(|(_, on)| *on == name)
    }

    /// Whether Nightsoul's Blessing would change something for them.
    pub fn can_be_blessed(&self, name: &str) -> bool {
        let mut buffs = self.buffs.iter();
        buffs.any(|(_, buff)| buff.blessed && buff.to == name)
    }

    /// Whether the file tells something that only it gives.
    pub fn is_blessed(&self, name: &str, t: i64) -> bool {
        self.buffs.iter().any(|(start, buff)| {
            let holds = *start <= t && buff.until.is_none_or(|until| until > t);
            let only_there = |rule: &Blessed| {
                let ability = rule.ability.as_ref();
                ability.is_some_and(|ability| ability.is(&buff.ability))
            };
            holds && !buff.blessed && buff.to == name && RULES.blessed.iter().any(only_there)
        })
    }

    fn leaves_out(&self, at: i64, buff: &Buff, t: i64) -> bool {
        match self.doubt.get() {
            Doubt::Ended => buff.until.is_some_and(|until| until < t),
            Doubt::Nothing | Doubt::Lingering | Doubt::Arriving | Doubt::Leaving => false,
            Doubt::Blinking => self.may_blink(at, buff, t),
            Doubt::Since(start) => (start..t).contains(&at),
        }
    }

    /// Whether a buff can have been off for an instant that the file does not tell. Something else
    /// has to show it.
    fn may_blink(&self, at: i64, buff: &Buff, t: i64) -> bool {
        let goes_on = |back| at < t && buff.until.is_none_or(|until| until > back);
        // Its giver put it back on a teammate just after.
        let given_back = self.buffs.iter().any(|(back, other)| {
            let same = other.ability.hash() == buff.ability.hash() && other.from == buff.from;
            (t..=t + BLINK).contains(back) && same && other.to != buff.to && goes_on(*back)
        });
        given_back || goes_on(t) && (self.is_cast_again(at, buff, t) || self.ran_out(buff, t))
    }

    /// Whether the burst that gives a buff started again just before: the new one replaces it.
    fn is_cast_again(&self, at: i64, buff: &Buff, t: i64) -> bool {
        let giver = buff.from.as_deref();
        let giver = giver.filter(|_| buff.origin.as_deref() == Some("burst"));
        let press = giver.and_then(|giver| self.pressed(giver, "burst", t));
        press.is_some_and(|press| press > at && t - press <= REPLACES)
    }

    /// Whether the skill of who gives a buff had not hit for as long as it lasts, and hit again
    /// just after.
    fn ran_out(&self, buff: &Buff, t: i64) -> bool {
        let mut rules = RULES.renewed.iter();
        let Some(rule) = rules.find(|rule| rule.ability.is(&buff.ability)) else {
            return false;
        };
        let hits = self.strikes.iter().filter(|strike| {
            let blow = strike.blow;
            blow.from == buff.from
                && blow.origin.as_deref() == Some("skill")
                && strike.action.is_none()
        });
        let hits = hits.map(|strike| strike.t);
        let before = hits.clone().filter(|hit| *hit <= t).max();
        let mut after = hits.filter(|hit| *hit > t);
        before.is_none_or(|before| t - before > rule.lasts) && after.any(|hit| hit <= t + BLINK)
    }

    /// What can be supposed for a hit that nothing explains.
    pub fn doubts(&self, name: &str, strike: &Strike) -> Vec<Doubt> {
        let t = strike.t;
        let own = || self.buffs.iter().filter(|(_, buff)| buff.to == name);
        let blinks = own().any(|(at, buff)| self.may_blink(*at, buff, t));
        // An attack already on its way does not have what was just given.
        let just = (t - UNSETTLED..t).rev();
        let just = just.filter(|start| strike.blow.summon && own().any(|(at, _)| at == start));
        let just = just.map(Doubt::Since);
        let time = self.time_on_field(name, t);
        let lingers = own().any(|(_, buff)| {
            let untold = RULES.untold.iter().find(|r| r.ability.is(&buff.ability));
            let kept = untold.and_then(|rule| rule.off_field).unwrap_or(buff.kept);
            let over = |time| (kept + 1..=kept + LINGER).contains(&time);
            kept > 0 && time.is_some_and(over)
        });
        let next = self.time_on_field(name, t + EARLY);
        let ended = own().any(|(_, buff)| {
            buff.until
                .is_some_and(|until| (until..=until + late(buff)).contains(&t) && until < t)
        });
        let doubts = [
            (blinks, Doubt::Blinking),
            (ended, Doubt::Ended),
            (lingers, Doubt::Lingering),
            (time.is_none() && next.is_some(), Doubt::Arriving),
            (time.is_some() && next.is_none(), Doubt::Leaving),
        ];
        let doubts = doubts.into_iter().filter(|(can, _)| *can);
        doubts.map(|(_, doubt)| doubt).chain(just).collect()
    }

    /// How long someone has been on the field.
    fn time_on_field(&self, name: &str, t: i64) -> Option<i64> {
        let mut since = None;
        for (at, on) in self.swaps.iter().take_while(|(at, _)| *at <= t) {
            since = (*on == name).then(|| since.unwrap_or(*at));
        }
        since.map(|since| t - since)
    }

    /// Whether an effect for those off the field still is on someone who came on it, when it is
    /// kept for a while.
    fn stays(&self, kept: i64, time: i64) -> bool {
        let lingers = kept > 0 && matches!(self.doubt.get(), Doubt::Lingering);
        time <= kept + if lingers { LINGER } else { 0 }
    }

    /// The buffs on someone, and when they were given.
    pub fn on(&self, name: &str, t: i64) -> impl Iterator<Item = (i64, &Buff)> {
        let active = |(at, buff): &(i64, &Buff)| {
            buff.to == name
                && (!buff.blessed || self.blessed.get())
                && *at < t
                && !self.leaves_out(*at, buff, t)
                && buff.until.is_none_or(|until| t <= until + late(buff))
                && buff.on_field.is_none_or(|on| {
                    let own = on && buff.from.as_deref().is_none_or(|from| from == name);
                    let early = match self.doubt.get() {
                        Doubt::Arriving => own,
                        Doubt::Leaving => true,
                        _ => false,
                    };
                    let time = self.time_on_field(name, if early { t + EARLY } else { t });
                    on == time.is_some()
                        || !on && time.is_some_and(|time| self.stays(buff.kept, time))
                })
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

    /// The sum of a stat given for one reaction only.
    pub fn for_reaction(&self, stat: &str, reaction: &str, name: &str, t: i64) -> Option<f64> {
        let buffs = self.on(name, t);
        let changes = buffs.flat_map(|(_, buff)| &buff.stats);
        changes
            .filter(|change| change.stat == stat && change.reactions.iter().any(|r| r == reaction))
            .map(|change| change.value)
            .sum()
    }

    /// The sum of a stat given for one element only.
    pub fn for_element(&self, stat: &str, element: &str, name: &str, t: i64) -> Option<f64> {
        let buffs = self.on(name, t);
        let changes = buffs.flat_map(|(_, buff)| &buff.stats);
        changes
            .filter(|change| change.stat == stat && change.elements.iter().any(|e| e == element))
            .map(|change| change.value)
            .sum()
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
        // `given` tries it with and without.
        let tried = |buff: &Buff| stat == "crit_damage" && buff.only.is_some();
        let buffs = self.on(name, t).map(|(_, buff)| buff);
        for buff in buffs.filter(|buff| !shares(buff) && !tried(buff)) {
            for change in buff.stats.iter().filter(plain) {
                // It only matters for a hit that the reaction raises.
                let boosted =
                    stat.ends_with("_reaction") && buff.only.as_deref() == Some("boosted");
                let value = change.value.or_else(|| {
                    let formula = change.formula.as_ref()?;
                    work_out(formula, |from| self.stat(from, name, t))
                });
                let value = value.filter(|_| buff.only.is_none() || boosted);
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
            let base = sheet.get(&format!("base_{stat}")) + plain(&format!("base_{stat}"))?;
            Some(base * share + sheet.get(stat) + plain(stat)?)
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

    /// Whether a buff of someone starts or ends at this very moment: the file does not tell if it
    /// counts for a hit of the same moment.
    pub fn turns(&self, name: &str, t: i64) -> bool {
        let mut buffs = self.buffs.iter();
        buffs.any(|(at, buff)| buff.to == name && (*at == t || buff.until == Some(t)))
    }

    /// Whether what raises a hit changes around it: the file can tell an effect a little before or
    /// after it counts, or leave out an amount in between.
    pub fn is_changing(&self, strike: &Strike) -> bool {
        let blow = strike.blow;
        let near = (strike.t - UNSETTLED)..(strike.t + UNSETTLED);
        self.buffs.iter().any(|(at, buff)| {
            let concerned = buff.to == blow.to || Some(&buff.to) == blow.from.as_ref();
            let changes = near.contains(at) || buff.until.is_some_and(|end| near.contains(&end));
            let is_idle = |change: &Change| is_idle(&change.stat, blow);
            let all_idle = !buff.stats.is_empty() && buff.stats.iter().all(is_idle);
            concerned && changes && !all_idle
        })
    }

    /// The latest amount of a stat that does not add up.
    pub fn latest(&self, stat: &str, name: &str, t: i64) -> Option<f64> {
        let changes = self.on(name, t).flat_map(|(_, buff)| &buff.stats);
        changes.filter(|change| change.stat == stat).last()?.value
    }

    pub fn resistance(&self, strike: &Strike, element: &str) -> Option<f64> {
        let (enemy, t) = (strike.blow.to.as_str(), strike.t);
        let enemy_kind = self.enemy(enemy)?;
        let usual = *enemy_kind.resistances.get(element)?;
        let variant = enemy_kind.id.map(|id| id / 100);
        let infused = RULES.infused.iter().filter(|rule| {
            rule.element == element && variant.is_some_and(|variant| rule.of.contains(&variant))
        });
        let usual = infused.fold(usual, |usual, rule| usual.max(rule.least));
        let own = format!("{element}_resist");
        Some(usual + self.plain(&own, enemy, t)? + self.brought(strike, &own)?)
    }

    /// The share of any damage that the enemy avoids: taken from the damage bonuses, unlike a
    /// resistance.
    pub fn avoided(&self, strike: &Strike) -> Option<f64> {
        let sum = self.plain("resist", &strike.blow.to, strike.t)?;
        Some(sum + self.brought(strike, "resist")?)
    }

    /// What a hit brings to the enemy and already has, although the file tells it just after.
    fn brought(&self, strike: &Strike, stat: &str) -> Option<f64> {
        let (enemy, t) = (strike.blow.to.as_str(), strike.t);
        let mut sum = 0.0;
        for (_, buff) in self.buffs.iter().filter(|(at, buff)| {
            (t..=t + AT_ONCE).contains(at) && buff.to == enemy && buff.from == strike.blow.from
        }) {
            let same = |known: &Buff| known.ability.hash() == buff.ability.hash();
            let at_once = |hash| self.tables.at_once.contains(&hash);
            if buff.ability.hash().is_some_and(at_once)
                && !self.on(enemy, t).any(|(_, known)| same(known))
            {
                for change in buff.stats.iter().filter(|c| c.stat == stat) {
                    sum += change.value?;
                }
            }
        }
        Some(sum)
    }

    /// What the hit can be worth if a reaction dealt it.
    pub fn alone(&self, member: &Member, place: usize) -> Result<Vec<f64>, Reason> {
        alone::amounts(self, self.tables, member, place)
    }

    /// What no buff tells of the resistance to a hit.
    pub fn shift(&self, place: usize) -> f64 {
        self.shifts.get(&place).copied().unwrap_or_default()
    }

    /// Whether the file already tells the flat damage of an effect.
    pub fn adds_flat(&self, ability: u64, name: &str, t: i64) -> bool {
        self.on(name, t).any(|(_, buff)| {
            let flat = |change: &Change| change.stat == "flat_damage";
            buff.ability.hash() == Some(ability) && buff.stats.iter().any(flat)
        })
    }

    /// Whether the file tells, at any time, the amount that an effect gives to a stat, or a rule
    /// has it: without its event, it is not there.
    pub fn ever_tells(&self, ability: u64, stat: &str, name: &str) -> bool {
        let untold = RULES.untold.iter().map(|rule| &rule.ability);
        let mut ruled = untold.chain(RULES.grows.iter().map(|rule| &rule.ability));
        let ruled = ruled.any(|of| of.hash() == ability);
        self.buffs.iter().any(|(_, buff)| {
            let tells = |change: &Change| {
                change.stat == stat
                    && (ruled
                        || change.value.is_some()
                        || change.formula.is_some()
                        || self.follows(buff, change).is_some())
            };
            buff.to == name && buff.ability.hash() == Some(ability) && buff.stats.iter().any(tells)
        })
    }

    /// Whether an effect is there without what it gives to a stat.
    pub fn lacks(&self, ability: u64, stat: &str, name: &str, t: i64) -> bool {
        self.on(name, t).any(|(_, buff)| {
            buff.ability.hash() == Some(ability)
                && buff.stats.iter().any(|change| {
                    change.stat == stat && change.value.is_none() && change.formula.is_none()
                })
        })
    }

    /// The share of its HP that an enemy has before an event.
    pub fn health(&self, name: &str, index: usize) -> Option<f64> {
        let mut before = self.file.events.iter().take(index).rev();
        before.find_map(|event| match &event.what {
            What::Hp(level) if level.of == name => Some(level.value / level.max?),
            _ => None,
        })
    }

    /// How many of the team had enough HP, each time that it changed before a hit.
    pub fn healthy(&self, rule: &Healthy, t: i64) -> Option<Vec<usize>> {
        let team = &self.file.team;
        if team.len() > WHOLE_TEAM {
            return None;
        }
        let (from, until) = (t - rule.within, t - rule.after);
        let mut shares = vec![None; team.len()];
        let mut counts = Vec::new();
        let count = |shares: &[Option<f64>]| {
            let known: Option<Vec<_>> = shares.iter().copied().collect();
            known.map(|all| all.iter().filter(|share| **share > rule.above).count())
        };
        for event in self.file.events.iter().take_while(|event| event.t <= until) {
            let What::Hp(level) = &event.what else {
                continue;
            };
            let Some(place) = team.iter().position(|member| member.name == level.of) else {
                continue;
            };
            if event.t > from {
                counts.push(count(&shares)?);
            }
            shares[place] = Some(level.value / level.max?);
        }
        counts.push(count(&shares)?);
        counts.sort_unstable();
        counts.dedup();
        Some(counts)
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

    /// Whether the file counts the special energy of a character.
    fn counts_energy(&self, name: &str) -> bool {
        self.file.events.iter().any(|event| {
            matches!(&event.what, What::SpecialEnergy(level) if level.of == name && level.change.is_some())
        })
    }

    /// Whether a bonus is among the character's stats. `own`: the one of the element of the hit.
    fn is_stat(&self, buff: &Buff, change: &Change, own: &str) -> bool {
        let any = || {
            let ability = buff.ability.hash();
            ability.is_some_and(|ability| self.tables.damage_stats.contains(&ability))
        };
        let mut at_impact = RULES.at_impact.iter();
        change.attacks.is_empty()
            && change.elements.is_empty()
            && !at_impact.any(|ability| ability.is(&buff.ability))
            && (change.stat == own || change.stat == "damage" && any())
    }

    /// The buffs at `t`, which can be just after a hit. A hit ends the buff that it takes the last
    /// charge of: only the others can be read after it.
    fn around(&self, name: &str, t: i64, hit: i64) -> impl Iterator<Item = (i64, &Buff)> {
        let counted = self.on(name, t.min(hit));
        let counted = counted.filter(move |(_, buff)| t <= hit || buff.hits.is_some());
        let others = self.on(name, t);
        counted.chain(others.filter(move |(_, buff)| t > hit && buff.hits.is_none()))
    }

    /// What buffs give to the hit itself. `attack` is the one it can be, with the stats of
    /// `launched`: some bonuses are among them.
    pub fn on_hit(
        &self,
        place: usize,
        (t, launched): (i64, i64),
        kind: Option<&str>,
        attack: &Attack,
    ) -> Option<Given> {
        let reaction = attack.direct.as_deref();
        let strike = self.strikes.get(place)?;
        let blow = strike.blow;
        let (from, element) = (blow.from.as_deref()?, blow.element.as_deref()?);
        let (own, mut given) = (format!("{element}_damage"), Given::default());
        let counted = self.counts_energy(from);
        let now = self.around(from, t, strike.t).zip(repeat(false));
        let then = self.on(from, launched).zip(repeat(true));
        for ((at, buff), stats) in now.chain(then) {
            let (sure, most) = self.taken(at, buff, place);
            let hits = buff.hits.unwrap_or(usize::MAX);
            if buff.on_cryo && !blow.on_cryo || sure >= hits {
                continue;
            }
            if self.is_outdone(buff, from, if stats { launched } else { t }) {
                continue;
            }
            // Worked out with the attack.
            let poured = counted && RULES.poured.iter().any(|r| r.ability.is(&buff.ability));
            let changes = buff.stats.iter().filter(|c| {
                self.is_stat(buff, c, &own) == stats
                    && (c.reach.is_none() || attack.reach.is_none() || c.reach == attack.reach)
                    && !(poured && c.stat == "flat_damage")
            });
            for change in changes {
                let limited = self.allows(buff, change, attack);
                if !applies(change, kind, element, reaction, limited) {
                    continue;
                }
                let near = at == ALWAYS && is_maybe(buff);
                let stat = match change.stat.as_str() {
                    "flat_damage" => Stat::Flat,
                    "crit_damage"
                        if blow.crit == Some(true)
                            && (buff.only.is_some() || is_scoped(change)) =>
                    {
                        Stat::CritDamage
                    }
                    "damage" => Stat::Bonus,
                    "ignored_def" => Stat::IgnoredDef,
                    stat if stat == own => Stat::Bonus,
                    _ => continue,
                };
                let silent = change.value.is_none() && change.formula.is_none();
                let found =
                    || self.has_rule(buff, from, kind, element) || self.is_own(buff, change, from);
                if silent && found() {
                    continue;
                }
                if change.reach.is_some() && attack.reach.is_none() {
                    return None;
                }
                let follows = self.follows(buff, change);
                let grows = &mut RULES.grows.iter().filter(|_| change.value.is_none());
                let grows = grows.find(|r| r.ability.is(&buff.ability));
                let maybe = near
                    || most >= hits
                    || may_miss(buff, blow, limited)
                    || follows.is_some_and(|rule| rule.maybe);
                if let Some(rule) = grows {
                    let press = self.pressed(buff.from.as_deref()?, &rule.press, strike.t)?;
                    let (value, other) = rule.amount(strike.t - press);
                    given.add(stat, value);
                    given.maybe.extend(other.map(|value| Maybe {
                        stat,
                        value,
                        likely: false,
                    }));
                    continue;
                }
                let (value, drift) = self.amount(buff, change, from, (at, t, strike.t))?;
                given.maybe.extend(drift.map(|value| Maybe {
                    stat,
                    value,
                    likely: true,
                }));
                let late = self.before(buff, change, from, t);
                given.maybe.extend(late.into_iter().map(|old| Maybe {
                    stat,
                    value: old - value,
                    likely: false,
                }));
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
        let marked = reaction.and_then(|reaction| self.marked(reaction, t));
        given.maybe.extend(marked.map(|value| Maybe {
            stat: Stat::Flat,
            value,
            likely: false,
        }));
        Some(given)
    }

    /// What a buff given at `at` adds to a hit at `hit` with the stats of `t`, and what has to be
    /// added if its amount has changed since.
    fn amount(
        &self,
        buff: &Buff,
        change: &Change,
        from: &str,
        (at, t, hit): (i64, i64, i64),
    ) -> Option<(f64, Option<f64>)> {
        if let Some(rule) = self.follows(buff, change) {
            let value = match change.value.filter(|_| rule.untold) {
                Some(value) => value,
                None if rule.untold => {
                    self.stat(&rule.stat, buff.from.as_deref()?, at)? * rule.ratio
                }
                None => self.followed(rule, buff, t)?,
            };
            return Some((value, None));
        }
        let mut untold = RULES.untold.iter();
        if let Some(rule) = untold.find(|r| r.ability.is(&buff.ability)) {
            let back = rule.off_field.zip(self.time_on_field(from, hit));
            let gone = back.is_some_and(|(kept, time)| !self.stays(kept, time));
            let usual = if gone { 0.0 } else { rule.value };
            return Some((change.value.unwrap_or(usual), None));
        }
        if let Some(formula) = &change.formula {
            return Some((work_out(formula, |stat| self.stat(stat, from, t))?, None));
        }
        let live = self.live(buff, change, at, t);
        let value = change.value.or(live)?;
        let drift = live.map(|live| live - value);
        Some((
            value,
            drift.filter(|drift| drift.abs() > SAME * value.abs()),
        ))
    }

    /// The other amounts that a bonus can still have, when the game only works it out from time
    /// to time.
    fn before(&self, buff: &Buff, change: &Change, from: &str, t: i64) -> Vec<f64> {
        let mut paced = RULES.paced.iter();
        let paced = paced.find(|rule| rule.ability.is(&buff.ability));
        let (Some(rule), Some(formula)) = (paced, &change.formula) else {
            return Vec::new();
        };
        let amount = |t| work_out(formula, |stat| self.stat(stat, from, t));
        let changes = self.changes(from, t - rule.every, t).into_iter();
        let mut amounts: Vec<_> = amount(t).into_iter().collect();
        for old in changes.filter_map(amount) {
            if amounts.iter().all(|known| (old - known).abs() > SAME) {
                amounts.push(old);
            }
        }
        amounts.split_off(1.min(amounts.len()))
    }

    /// An amount that goes by a stat of who gave it, as it is at the hit: the file has the one of
    /// when the buff was given, if it has one.
    fn live(&self, buff: &Buff, change: &Change, at: i64, t: i64) -> Option<f64> {
        let limits = self.tables.limits.get(&buff.ability.hash()?)?;
        let giver = buff.from.as_deref()?;
        let member = self.file.team.iter().find(|member| member.name == giver)?;
        let member = Member::new(self, self.tables, member)?;
        let amount = |formula: &Formula, t: i64| {
            work_out(formula, |name| match name.strip_prefix('@') {
                Some(_) => self.stat(name, giver, t),
                None => member.given_number(name),
            })
        };
        let formulas = limits.get(&change.stat)?.iter().map(|limit| &limit.live);
        let mut formulas: Vec<_> = formulas.filter(|formula| !formula.is_empty()).collect();
        formulas.dedup();
        let Some(told) = change.value else {
            return (formulas.len() == 1)
                .then(|| amount(formulas.first()?, t))
                .flatten();
        };
        // The effect can have several amounts.
        let gap = |formula: &&Formula| Some((amount(formula, at + 1)? / told).ln().abs());
        let (_, formula) = formulas
            .into_iter()
            .filter_map(|formula| Some((gap(&formula)?, formula)))
            .filter(|(gap, _)| *gap < MOST_DRIFT)
            .min_by(|(a, _), (b, _)| a.total_cmp(b))?;
        amount(formula, t)
    }

    /// Whether the same effect gives more, when only its highest amount counts.
    fn is_outdone(&self, buff: &Buff, name: &str, t: i64) -> bool {
        let value = |buff: &Buff| buff.stats.first().and_then(|change| change.value);
        RULES.highest.iter().any(|r| r.ability.is(&buff.ability))
            && self.on(name, t).any(|(_, other)| {
                other.ability.hash() == buff.ability.hash() && value(other) > value(buff)
            })
    }

    /// The last time that someone started their skill or burst.
    pub fn pressed(&self, name: &str, wanted: &str, t: i64) -> Option<i64> {
        let events = self.file.events.iter().rev();
        let mut before = events.skip_while(|event| event.t > t);
        before.find_map(|event| match &event.what {
            What::Press { by, action, .. } if by == name && action == wanted => Some(event.t),
            _ => None,
        })
    }

    /// What the team may add to the bonus of a reaction, without a word in the file.
    pub fn lent(&self, reaction: &str, name: &str, t: i64) -> f64 {
        let rules = RULES.lent.iter().filter(|rule| {
            let mut team = self.file.team.iter();
            let giver = team.find(|member| member.key.as_ref() == Some(&rule.of));
            let press = giver.and_then(|giver| self.pressed(&giver.name, &rule.press, t));
            press.is_some_and(|press| t - press <= rule.lasts)
                && rule.reactions.iter().any(|known| known == reaction)
                && !self.ever_tells(rule.ability.hash(), &format!("{reaction}_reaction"), name)
        });
        rules.map(|rule| rule.value).sum()
    }

    /// What a mark on the enemy may add to a reaction.
    pub fn marked(&self, reaction: &str, t: i64) -> Option<f64> {
        RULES.marked.iter().find_map(|rule| {
            let mut team = self.file.team.iter();
            let giver = team.find(|member| member.key.as_ref() == Some(&rule.of))?;
            let has = self.sheet(&giver.name)?.character.constellation >= rule.constellation;
            let number = rule.reactions.get(reaction).filter(|_| has)?;
            Some(self.number(&giver.name, number)? * self.stat(&rule.stat, &giver.name, t)?)
        })
    }

    /// A number of a talent of someone.
    fn number(&self, name: &str, number: &str) -> Option<f64> {
        let member = self.file.team.iter().find(|member| member.name == name)?;
        Member::new(self, self.tables, member)?.number(&Token::Name(number.to_owned()))
    }

    fn follows(&self, buff: &Buff, change: &Change) -> Option<&'static Follows> {
        let from = buff.from.as_deref().and_then(|from| self.sheet(from));
        let constellation = from.map_or(0, |sheet| sheet.character.constellation);
        let rules = RULES.follows.iter();
        rules
            .filter(|r| r.ability.is(&buff.ability) && r.constellation <= constellation)
            .filter(|r| {
                r.reaction
                    .as_ref()
                    .is_none_or(|r| change.reactions.contains(r))
            })
            .filter(|r| {
                r.attack.as_ref().is_none_or(|attack| {
                    change.attacks.contains(attack)
                        || change.attacks.is_empty() && attack == "normal"
                })
            })
            .max_by_key(|rule| rule.constellation)
    }

    /// The flat damage that buffs give to what a reaction deals by itself: in full, then without
    /// the buffs that it may not have.
    pub fn flat(&self, reaction: &str, name: &str, t: i64) -> Option<[f64; 2]> {
        let sure = |buff: &Buff| buff.only.is_none();
        let whole = self.flat_from(|_| true, reaction, name, t)?;
        Some([whole, self.flat_from(sure, reaction, name, t)?])
    }

    /// The flat damage that each share of a reaction gets too.
    pub fn flat_on_shares(&self, reaction: &str, name: &str, t: i64) -> Option<f64> {
        let listed = |buff: &Buff| RULES.on_shares.iter().any(|a| a.is(&buff.ability));
        self.flat_from(listed, reaction, name, t)
    }

    fn flat_from(
        &self,
        of: impl Fn(&Buff) -> bool,
        reaction: &str,
        name: &str,
        t: i64,
    ) -> Option<f64> {
        let buffs = self.on(name, t).filter(|(_, buff)| of(buff));
        let changes = buffs.flat_map(|(_, buff)| buff.stats.iter().map(move |c| (buff, c)));
        let given = changes.filter(|(_, change)| {
            change.stat == "flat_damage" && change.reactions.iter().any(|r| r == reaction)
        });
        given
            .map(|(buff, change)| match self.follows(buff, change) {
                Some(rule) => self.followed(rule, buff, t),
                None => change.value,
            })
            .sum()
    }

    /// An amount that follows a stat of who gave it.
    fn followed(&self, rule: &Follows, buff: &Buff, t: i64) -> Option<f64> {
        let giver = buff.from.as_deref()?;
        let number = match &rule.number {
            Some(number) => self.number(giver, number)?,
            None => 0.0,
        };
        let more = self.by_members(rule, giver)?;
        let amount = self.stat(&rule.stat, giver, t)? * (number + more + rule.ratio);
        Some(rule.most.map_or(amount, |most| amount.min(most)))
    }

    fn by_members(&self, rule: &Follows, giver: &str) -> Option<f64> {
        let mut count = 0;
        for member in self.file.team.iter().filter(|_| !rule.members.is_empty()) {
            let element = element_of(member, self.tables)?;
            count += usize::from(rule.members.contains(element));
        }
        let Some(last) = count.min(rule.by_members.len()).checked_sub(1) else {
            return Some(0.0);
        };
        // Nothing before the passive is open.
        let open = self.sheet(giver)?.character.ascension >= 4;
        let number = rule.by_members.get(last).filter(|_| open);
        number.map_or(Some(0.0), |number| self.number(giver, number))
    }

    /// Whether the game's own limits let an attack have a bonus. Nothing if they are not known.
    fn allows(&self, buff: &Buff, change: &Change, attack: &Attack) -> Option<bool> {
        let other = |rule: &Consumed| rule.instead_of.is(&buff.ability) && rule.is_for(attack);
        if RULES.consumed.iter().any(other) {
            return Some(false);
        }
        let limits = self.tables.limits.get(&buff.ability.hash()?)?;
        let limits = limits.get(&change.stat)?;
        if attack.tags.is_empty() {
            return None;
        }
        let event = attack.event.as_ref();
        let has = |tags: &[String]| tags.iter().any(|tag| attack.tags.contains(tag));
        let allows = |limit: &Limit| {
            (limit.events.is_empty() || event.is_some_and(|event| limit.events.contains(event)))
                && (limit.tags.is_empty() || has(&limit.tags))
                && (limit.with.is_empty() || has(&limit.with))
                && !has(&limit.without)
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
        let mut kept: Vec<_> = if limits.iter().any(|limit| same(&limit)) {
            limits.iter().filter(same).collect()
        } else if limits.iter().any(|limit| part(&limit)) {
            limits.iter().filter(part).collect()
        } else if told.is_empty() {
            limits.iter().collect()
        } else {
            return None;
        };
        let counted = |limit: &&Limit| limit.counted == buff.hits.is_some();
        if kept.iter().any(counted) {
            kept.retain(counted);
        }
        let mut open = kept.into_iter().filter(|limit| allows(limit)).peekable();
        if open.peek().is_none() {
            return Some(false);
        }
        open.any(|limit| !limit.plain).then_some(true)
    }

    /// Whether `Member::own` tries what an effect of the character has no amount for.
    fn is_own(&self, buff: &Buff, change: &Change, from: &str) -> bool {
        let key = self.sheet(from).map(|sheet| &sheet.character.key);
        let kind = key.and_then(|key| self.tables.characters.get(key));
        let mut own = kind.into_iter().flat_map(|kind| &kind.own);
        own.any(|raised| {
            Some(raised.ability) == buff.ability.hash()
                && raised.stat == change.stat
                && !self.ever_tells(raised.ability, &raised.stat, from)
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

    /// Whether a limited buff raises a hit.
    pub fn raises(&self, ability: &Named, place: usize) -> bool {
        let Some(strike) = self.strikes.get(place) else {
            return false;
        };
        let from = strike.blow.from.as_deref();
        let mut buffs = from.into_iter().flat_map(|from| self.on(from, strike.t));
        buffs.any(|(at, buff)| {
            let left = |hits| self.taken(at, buff, place).0 < hits;
            ability.is(&buff.ability)
                && takes(buff, strike) == Some(true)
                && buff.hits.is_none_or(left)
        })
    }

    /// How many earlier hits took one of those of a buff, and how many at most: the file does not
    /// tell the kind of some. Most of the time, its holders share them, in the same state on or off
    /// the field, and who gives it takes none.
    fn taken(&self, at: i64, buff: &Buff, place: usize) -> (usize, usize) {
        let Some(hits) = buff.hits else {
            return (0, 0);
        };
        let told = counted_down(buff).is_some();
        let ability = buff.ability.hash();
        let alone = told || ability.is_some_and(|a| self.tables.counted_alone.contains(&a));
        if told && hits > 1 {
            return (0, 0);
        }
        let at = if told {
            at + LATE
        } else {
            self.first_given(at, buff, hits)
        };
        let used = self.strikes.iter().take(place).filter(|strike| {
            let from = &strike.blow.from;
            strike.t > at
                && !(told && self.can_be_direct(strike))
                && !self.is_spared(buff, strike)
                && !thundercloud::deals(strike)
                && if alone {
                    from.as_ref() == Some(&buff.to)
                } else {
                    *from != buff.from
                }
                && from.as_deref().is_some_and(|from| {
                    let on_field = self.is_on_field(from, strike.t);
                    buff.on_field.is_none_or(|on| on == on_field)
                })
        });
        used.fold((0, 0), |(sure, most), strike| match takes(buff, strike) {
            Some(true) => (sure + 1, most + 1),
            None => (sure, most + 1),
            Some(false) => (sure, most),
        })
    }

    /// Whether a constellation of who gives a buff lets this hit have it without taking one.
    fn is_spared(&self, buff: &Buff, strike: &Strike) -> bool {
        let giver = buff.from.as_deref().and_then(|from| self.sheet(from));
        let constellation = giver.map_or(0, |giver| giver.character.constellation);
        RULES.spared.iter().any(|rule| {
            rule.abilities
                .iter()
                .any(|ability| ability.is(&buff.ability))
                && constellation >= rule.constellation
                && strike
                    .kind()
                    .is_some_and(|kind| rule.kinds.iter().any(|known| known == kind))
        })
    }

    /// Whether the hit can be Lunar or Stellar damage, which takes none of these.
    fn can_be_direct(&self, strike: &Strike) -> bool {
        let made = strike.blow.gadget;
        let made = made.and_then(|made| self.tables.gadgets.get(&made));
        let effects = made.into_iter().flatten();
        let mut effects = effects.filter_map(|made| self.tables.abilities.get(made));
        effects.any(|effect| effect.attacks.iter().any(|attack| attack.direct.is_some()))
    }

    /// How much Bond of Life a character has, each time it changes.
    pub fn bonds(&self, name: &str) -> impl Iterator<Item = (i64, f64)> + Clone {
        self.file
            .events
            .iter()
            .filter_map(move |event| match &event.what {
                What::Bond(level) if level.of == name => Some((event.t, level.value)),
                _ => None,
            })
    }

    /// Hits added to a buff that goes on: the file then tells all those since its start.
    fn first_given(&self, mut at: i64, buff: &Buff, mut hits: usize) -> i64 {
        for (earlier, other) in self.buffs.iter().rev() {
            let same = other.ability.hash() == buff.ability.hash() && other.to == buff.to;
            if same && other.from == buff.from && other.until == Some(at) && *earlier < at {
                match other.hits {
                    Some(fewer) if fewer < hits => (at, hits) = (*earlier, fewer),
                    _ => break,
                }
            }
        }
        at
    }
}

/// Whether a hit is one of those that a limited buff is for. Nothing if the file does not tell.
fn takes(buff: &Buff, strike: &Strike) -> Option<bool> {
    let element = strike.blow.element.as_ref();
    let answers = buff.stats.iter().map(|change| {
        let (attacks, elements) = (&change.attacks, &change.elements);
        let of_kind = strike.kind().map(|kind| attacks.iter().any(|a| a == kind));
        if elements.is_empty() {
            // A reaction has neither kind nor ability.
            of_kind
                .or((attacks.is_empty() || strike.blow.ability.hash().is_none()).then_some(false))
        } else {
            let of_element = element.is_some_and(|own| elements.contains(own));
            Some((attacks.is_empty() || of_kind != Some(false)) && of_element)
        }
    });
    let all: Vec<_> = answers.collect();
    let some = |answer| all.contains(&answer);
    (!some(None) || some(Some(true))).then(|| some(Some(true)))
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
    let known = RULES.replaced.iter().any(|rule| {
        let mut stats = buff.stats.iter();
        rule.ability.is(&buff.ability) && stats.any(|c| c.stat.starts_with(&rule.stat))
    });
    let known = known || counted_down(buff).is_some();
    buff.ability.hash().filter(|_| known)
}

fn is_maybe(buff: &Buff) -> bool {
    let mut given = RULES.given.iter().filter(|rule| rule.maybe);
    let mut near = RULES.near.iter();
    near.any(|r| r.ability.is(&buff.ability)) || given.any(|r| r.ability.is(&buff.ability))
}

/// Whether the file does not tell if a hit gets a buff that is not for all of them.
fn may_miss(buff: &Buff, blow: &Blow, limited: Option<bool>) -> bool {
    match buff.only.as_deref() {
        None => false,
        Some("boosted") => blow.reaction.is_none(),
        Some("some_attacks") => limited.is_none(),
        Some(_) => true,
    }
}

/// Whether a bonus is for some hits only.
fn is_scoped(change: &Change) -> bool {
    !change.attacks.is_empty() || !change.elements.is_empty() || !change.reactions.is_empty()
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

/// Whether a stat can't change the damage of a hit.
fn is_idle(stat: &str, blow: &Blow) -> bool {
    let of_element = ["_damage", "_resist"];
    let element = of_element.iter().find_map(|end| stat.strip_suffix(end));
    match stat {
        "healing_received" | "attack_speed" | "crit_rate" => true,
        "crit_damage" => blow.crit == Some(false),
        _ => {
            element.is_some_and(|of| ELEMENTS.contains(&of) && blow.element.as_deref() != Some(of))
        }
    }
}
