//! What the rules and the talents say of one character of the team, and of its hits.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use super::expression::{Known, Pinned, Talents, Values, has, number};
use super::given::element_of;
use super::rules::{
    Bond, Bonus, Count, Counted, Critical, Gathered, Launched, Mark, RULES, Spent, Stacked,
    Started, at_constellation,
};
use super::scene::{Scene, Strike};
use crate::file::{Blow, Event, Member as Name, What};
use crate::tables::{Attack, Character, Raised, Tables, Token};

/// How long a hit can come after the stats it was made with.
const KEPT: i64 = 1500;
/// The same for an attack of the character itself.
const ON_ITS_WAY: i64 = 200;
/// How long a skill or a burst takes to launch something, at least.
const STARTING: i64 = 300;
/// How long before a hit the one that it follows can be.
const APART: i64 = 250;
const FAR: i64 = 1200;
/// The burst takes the special energy a while before its first hit.
const SPENT: i64 = 4000;
/// The most particles that the file may leave out between two bursts.
const MISSED: u32 = 5;
/// The same action can be told twice in a row.
const AGAIN: i64 = 1000;
/// Between the hits of one burst.
const BURST_GAP: i64 = 1500;
const DIRECT: [&str; 5] = [
    "lunar_bloom",
    "lunar_charged",
    "lunar_crystallize",
    "stellar_conduct",
    "stellar_swirl",
];

pub(super) struct Member<'a> {
    scene: &'a Scene<'a>,
    tables: &'a Tables,
    pub key: &'a str,
    name: &'a str,
    kind: &'a Character,
    constellation: u32,
    talents: HashMap<String, &'a [f64]>,
    /// The same with the passive that a quest gives, if there is one.
    complete: Option<HashMap<String, &'a [f64]>>,
    bonuses: Vec<&'a Bonus>,
    others: OnceCell<Talents<'a>>,
    /// By burst, how many particles the file may have left out. Any number, if it is not there.
    missed: RefCell<HashMap<i64, Vec<u32>>>,
}

/// What the character's own effects raise in a hit.
#[derive(Clone)]
struct Own {
    damage: f64,
    crit_damage: f64,
    ignored_def: f64,
    sure: bool,
}

impl Default for Own {
    fn default() -> Self {
        Self {
            damage: 0.0,
            crit_damage: 0.0,
            ignored_def: 0.0,
            sure: true,
        }
    }
}

fn product<'v, A, B>(first: &'v [A], second: &'v [B]) -> impl Iterator<Item = (&'v A, &'v B)> {
    first
        .iter()
        .flat_map(|a| second.iter().map(move |b| (a, b)))
}

/// One way to work out a hit.
pub(super) struct Recipe<'a> {
    pub attack: &'a Attack,
    /// Before any bonus.
    pub base: f64,
    /// What effects add to the attack, after the bonuses of a Lunar or Stellar hit.
    pub added: f64,
    /// Added to the other damage bonuses, or to the reaction bonus of a Lunar or Stellar hit.
    pub bonus: f64,
    pub crit_damage: f64,
    pub ignored_def: f64,
    /// When the stats were read.
    pub at: i64,
    /// The usual moment for that hit.
    pub usual: bool,
    /// Only tried when nothing else explains the hit.
    pub unlikely: bool,
    /// The buffs on the hit too.
    pub kept: bool,
    /// Nothing in it is a guess.
    pub sure: bool,
}

impl<'a> Member<'a> {
    pub fn new(scene: &'a Scene<'a>, tables: &'a Tables, member: &'a Name) -> Option<Self> {
        let key = member.key.as_deref()?;
        let sheet = scene.sheet(&member.name)?;
        let kind = tables.characters.get(key)?;
        let character = sheet.character;
        let constellation = character.constellation;
        let element = |m: &Name| {
            let kind = tables.characters.get(m.key.as_deref()?)?;
            kind.element.as_deref()
        };
        let team: Vec<_> = scene.file.team.iter().map(element).collect();
        let keys: Vec<_> = scene.file.team.iter().map(|m| m.key.as_ref()).collect();
        let level = |talent: &str| {
            let own = match talent {
                "auto" => character.talent.auto,
                "skill" => character.talent.skill,
                "burst" => character.talent.burst,
                _ => return 1,
            };
            let raised = |(needed, raised): &(&u32, &String)| {
                **needed <= constellation && raised.as_str() == talent
            };
            let together = RULES.raised.iter().filter(|rule| {
                keys.contains(&Some(&rule.of))
                    && rule.talent == talent
                    && rule.team.iter().all(|e| team.contains(&Some(e)))
                    && (rule.team.is_empty()
                        || team
                            .iter()
                            .all(|e| e.is_some_and(|e| rule.team.iter().any(|known| known == e))))
            });
            own + 3 * kind.raised.iter().filter(raised).count() as u32
                + together.map(|rule| rule.by).sum::<u32>()
        };
        let open = |quest: bool| {
            let open = kind.talents.iter();
            let open = open.filter(move |(_, t)| t.is_open(character) && (quest || !t.quest));
            let numbers = open.map(|(name, talent)| {
                let index = (level(name) as usize).checked_sub(1)?;
                Some((name.clone(), talent.levels.get(index)?.as_slice()))
            });
            numbers.collect::<Option<HashMap<_, _>>>()
        };
        let later = kind.talents.values().any(|talent| talent.quest);
        let worn = |bonus: &&Bonus| {
            let set = bonus.set.as_ref();
            bonus.of == key
                && constellation >= bonus.constellation
                && set.is_none_or(|set| sheet.wears(set, 4))
        };
        Some(Self {
            scene,
            tables,
            key,
            name: &member.name,
            kind,
            constellation,
            talents: open(false)?,
            complete: later.then(|| open(true)).flatten(),
            bonuses: RULES.bonus.iter().filter(worn).collect(),
            missed: RefCell::default(),
            others: OnceCell::new(),
        })
    }

    fn others(&self) -> &Talents<'a> {
        self.others.get_or_init(|| {
            let team = self.scene.file.team.iter();
            let others = team.filter(|member| member.name != self.name);
            let known = others.filter_map(|member| Member::new(self.scene, self.tables, member));
            known.map(|member| (member.key, member.talents)).collect()
        })
    }

    /// The same particles are missing for all the hits of a burst: keeps the numbers of them that
    /// explain the most hits. `fits` tells if one is explained.
    pub fn settle(&self, fits: impl Fn(usize) -> bool) {
        if RULES.gathered.iter().all(|rule| rule.of != self.key) {
            return;
        }
        let mut bursts: HashMap<i64, Vec<usize>> = HashMap::new();
        let strikes = self.scene.strikes.iter().enumerate();
        for (place, strike) in strikes.filter(|(_, s)| !s.absorbed && self.owns(s.blow)) {
            if let Some(burst) = self.scene.pressed(self.name, "burst", strike.t) {
                bursts.entry(burst).or_default().push(place);
            }
        }
        for (burst, places) in bursts {
            let counts = (0..=MISSED).map(|missed| {
                self.missed.borrow_mut().insert(burst, vec![missed]);
                places.iter().filter(|place| fits(**place)).count()
            });
            let counts: Vec<_> = counts.collect();
            let most = counts.iter().copied().max().unwrap_or_default();
            // Damage that is all too high fits here and there with a few more.
            let best = if most * 2 > places.len() {
                let best = (0..).zip(&counts).filter(|(_, count)| **count == most);
                best.map(|(missed, _)| missed).collect()
            } else {
                vec![0]
            };
            self.missed.borrow_mut().insert(burst, best);
        }
    }

    pub fn owns(&self, blow: &Blow) -> bool {
        blow.from.as_deref() == Some(self.name)
    }

    /// What Aggravate and Spread take a share of.
    pub fn reaction_level(&self) -> Option<f64> {
        let level = self.scene.sheet(self.name)?.character.level as usize;
        let levels = &self.tables.reaction_levels;
        levels.get(level.checked_sub(1)?).copied()
    }

    pub fn is_tried(&self) -> bool {
        RULES.tried.iter().any(|key| key == self.key)
    }

    /// The attacks that a hit can be, with the ability of their parameters. `false` if the
    /// tables lack some.
    fn attacks(&self, strike: &Strike) -> (Vec<(u64, &'a Attack)>, bool) {
        let blow = strike.blow;
        let told = blow.ability.hash();
        if told.is_some_and(|hash| self.tables.places.contains_key(&hash)) {
            return (Vec::new(), true);
        }
        if let Some(struck) = told.and_then(|hash| self.struck(hash)) {
            return (vec![struck], true);
        }
        let made = blow.gadget.and_then(|made| self.tables.gadgets.get(&made));
        let mut whole = true;
        let mut found = Vec::new();
        for hash in told.into_iter().chain(made.into_iter().flatten().copied()) {
            if let Some(effect) = self.tables.abilities.get(&hash) {
                whole &= !effect.left;
                let attacks = effect.attacks.iter();
                found.extend(attacks.map(|attack| (attack.ability.unwrap_or(hash), attack)));
            }
        }
        let talents = [Some(&self.talents), self.complete.as_ref()];
        found.retain(|(_, attack)| {
            let mut talents = talents.iter().flatten();
            !self.is_reserved(&attack.formula)
                && talents.any(|talents| has(&attack.needs, |t| talents.contains_key(t)))
        });
        if found.is_empty() {
            let animated = self.kind.animated.iter();
            found.extend(animated.filter_map(|attack| Some((attack.ability?, attack))));
            let origin = |attack: &Attack| blow.origin == attack.kind;
            if strike.action.is_none() && found.iter().any(|(_, attack)| origin(attack)) {
                found.retain(|(_, attack)| origin(attack));
            }
        }
        self.keep_state(&mut found, strike.t);
        found.retain(|(_, attack)| !self.is_misplaced(attack, strike));
        let fits = |attack: &Attack| {
            strike.action.is_none_or(|action| {
                // The Stellar and Lunar hits of a normal attack have no kind.
                let kind = attack.kind.as_deref();
                (kind == Some(action)
                    || attack.stands_for.as_deref() == Some(action)
                    || kind.is_none() && attack.direct.is_some())
                    && (attack.step.is_none()
                        || strike.step.is_none()
                        || attack.step == strike.step)
            })
        };
        // A summon can attack with its owner, as another talent: Fischl's raven. Nilou's normal
        // attacks in her stance are her skill.
        let stance = |attack: &Attack| matches!(attack.kind.as_deref(), Some("skill" | "burst"));
        let other = blow.gadget.is_some() || found.iter().all(|(_, attack)| stance(attack));
        if !other || found.iter().any(|(_, attack)| fits(attack)) {
            found.retain(|(_, attack)| fits(attack));
        }
        // The normal attacks that a skill changes.
        let count = found.len();
        if let Some(near) = strike.near.filter(|_| strike.action.is_none()) {
            let here = |attack: &Attack| attack.step == Some(near);
            if found.iter().any(|(_, attack)| here(attack)) {
                found.retain(|(_, attack)| attack.step.is_none() || here(attack));
            }
        }
        // Only one of these reactions can have its field at a time.
        let fielded = |attack: &Attack| {
            let direct = attack.direct.as_deref()?;
            let name = strike.blow.from.as_deref()?;
            self.scene
                .latest(&format!("{direct}_multiplier"), name, strike.t)
        };
        if found.iter().any(|(_, attack)| fielded(attack).is_some()) {
            found.retain(|(_, attack)| attack.direct.is_none() || fielded(attack).is_some());
        }
        whole &= found.len() == count;
        let same = |attack: &Attack| attack.element == blow.element;
        if found.iter().any(|(_, attack)| same(attack)) {
            found.retain(|(_, attack)| same(attack));
        } else {
            // Infused.
            found.retain(|(_, attack)| {
                attack.element.as_deref().is_none_or(|e| e == "physical")
                    && (attack.direct.is_some()
                        || attack.stands_for.is_some()
                        || matches!(
                            attack.kind.as_deref(),
                            Some("normal" | "charged" | "plunge")
                        ))
            });
        }
        (found, whole)
    }

    /// What the weapon strikes by itself.
    fn struck(&self, ability: u64) -> Option<(u64, &'a Attack)> {
        let weapon = self.scene.sheet(self.name)?.weapon;
        let refinement = (weapon.refinement as usize).checked_sub(1)?;
        let attacks = &self.tables.weapons.get(&weapon.key)?.attacks;
        let mut attacks = attacks.iter().filter_map(|levels| levels.get(refinement));
        let attack = attacks.find(|attack| attack.ability == Some(ability))?;
        Some((ability, attack))
    }

    /// Keeps the attacks of the state that the Bond of Life gives. Without it in the file, the
    /// effect tells the state.
    fn keep_state(&self, found: &mut Vec<(u64, &'a Attack)>, t: i64) {
        for rule in RULES.bond.iter().filter(|rule| rule.of == self.key) {
            let Some((from, ending)) = &rule.state else {
                continue;
            };
            let states: Vec<_> = match self.bond(rule, t) {
                Some(ratios) => ratios.iter().map(|ratio| ratio >= from).collect(),
                None if rule
                    .instead_of
                    .as_ref()
                    .is_some_and(|effect| self.scene.tells(effect, self.name, t)) =>
                {
                    vec![true]
                }
                None => continue,
            };
            found.retain(|(_, attack)| {
                attack
                    .event
                    .as_ref()
                    .is_none_or(|event| states.contains(&event.ends_with(ending.as_str())))
            });
        }
    }

    /// Whether the tables have an attack that the hit can be.
    pub fn knows(&self, place: usize) -> bool {
        let strike = self.scene.strikes.get(place);
        strike.is_some_and(|strike| !self.attacks(strike).0.is_empty())
    }

    /// When a hit can have taken its stats, the usual moment first, and how many of them are likely.
    fn moments(&self, strike: &Strike) -> (Vec<i64>, usize) {
        let t = strike.t;
        let changes = |from, to| self.scene.changes(self.name, from, to);
        let mut moments = vec![t];
        if !strike.is_launched() {
            moments.extend(changes(t - ON_ITS_WAY, t));
            return (moments, usize::MAX);
        }
        moments.extend(changes(t - KEPT, t));
        moments.extend(self.pressed(t));
        let likely = moments.len();
        moments.extend(self.scene.turns(self.name, t).then_some(t + 1));
        let replaced = self.replaced(t);
        moments.extend(replaced.iter().copied());
        // What is launched can be so a while after the press.
        for press in self.pressed(t).into_iter().chain(replaced) {
            let slow = RULES.slow.iter().find(|rule| {
                rule.of == self.key
                    && self.scene.pressed(self.name, &rule.press, t) == Some(press - 1)
            });
            let end = t.min(press + slow.map_or(KEPT, |rule| rule.within));
            // Each moment has the stats of just before its change: the end has those of the last.
            let last = slow.map(|_| end);
            let late = changes(press, end).into_iter().chain(last);
            let late: Vec<_> = late.filter(|t| !moments.contains(t)).collect();
            moments.extend(late);
        }
        (moments, likely)
    }

    /// Every way to work out a hit, the surest first. `false` if there can be others.
    pub fn recipes(&self, place: usize) -> (Vec<Recipe<'a>>, bool) {
        let Some(strike) = self.scene.strikes.get(place) else {
            return (Vec::new(), false);
        };
        let (attacks, mut whole) = self.attacks(strike);
        let steps = attacks.iter().map(|(_, attack)| attack.step);
        // Any attack of the character would do.
        let untold = strike.action.is_none() && steps.collect::<HashSet<_>>().len() > 1;
        let rule = RULES.launched.iter().find(|rule| {
            rule.of == self.key && rule.abilities.iter().any(|a| a.is(&strike.blow.ability))
        });
        let launched = rule.map(|rule| (self.launch(rule, strike.t), rule.all));
        let (launched, kept) = match launched {
            Some((None, true)) => return (Vec::new(), false),
            Some((at, kept)) => (Some(at.unwrap_or(strike.t)), kept),
            None => (None, false),
        };
        let (moments, sooner) = match launched {
            Some(at) => (vec![at], 1),
            None => self.moments(strike),
        };
        let pinned = self.pinned(place, strike);
        let mut found = Vec::new();
        for (index, at) in moments.into_iter().enumerate() {
            let more = self.strengthened(strike, at);
            for (ability, attack) in &attacks {
                let poured = self.poured(attack, place, strike, at);
                let known = self.known(&pinned, at);
                let bases = known(*ability, &attack.formula);
                let crit = self.critical(attack, strike.t, known(*ability, &attack.crit_damage));
                let kind = attack.kind.as_deref().or(strike.action);
                let bonus = match attack.direct.as_deref() {
                    Some(reaction) => {
                        let more = self.scene.lent(reaction, self.name, strike.t);
                        raised(attack, more, &known)
                    }
                    None => self.bonus(place, strike, kind),
                };
                let bonus = match attack.bonus.as_slice() {
                    [] => bonus,
                    _ => bonus.plus(&known(*ability, &attack.bonus)),
                };
                let sure = bases.sure && crit.sure && bonus.sure;
                let own = self.own(attack, strike, &known);
                // For an attack that the character does not have: nothing, for sure.
                whole &= bases.sure || !bases.all.is_empty();
                let (added, all) = self.added(attack, &pinned, strike.t, &known);
                whole &= all;
                let added = self.consumed(attack, at, added);
                let volley = match attack.volley.as_slice() {
                    [] => &[0.0][..],
                    volley => volley,
                };
                let bases = bases
                    .all
                    .iter()
                    .flat_map(|base| volley.iter().map(move |more| base * (1.0 + more)));
                let sure = sure && volley.len() == 1;
                let bases = bases.flat_map(|base| {
                    let base = base + poured;
                    added.iter().map(move |(add, likely)| (base, *add, *likely))
                });
                let bases = bases.flat_map(|(base, add, sure)| match more {
                    Some((more, likely)) => {
                        vec![
                            (base, add, sure && !likely),
                            (base + more, add, sure && likely),
                        ]
                    }
                    None => vec![(base, add, sure)],
                });
                for (base, added, likely) in bases {
                    for &crit_damage in &crit.all {
                        for (&bonus, own) in product(&bonus.all, &own) {
                            found.push(Recipe {
                                attack,
                                base,
                                added,
                                bonus: bonus + own.damage,
                                crit_damage: crit_damage + own.crit_damage,
                                ignored_def: own.ignored_def,
                                at: if attack.cached { at.max(strike.t) } else { at },
                                usual: index == 0,
                                unlikely: index >= sooner,
                                kept,
                                sure: index == 0 && sure && likely && own.sure && !untold,
                            });
                        }
                    }
                }
            }
        }
        found.sort_by_key(|recipe| !recipe.sure);
        (found, whole)
    }

    /// What the character's effects raise in this attack: each way it can be.
    fn own(
        &self,
        attack: &Attack,
        strike: &Strike,
        known: &impl Fn(u64, &'a Vec<Token>) -> Values,
    ) -> Vec<Own> {
        let mut ways = vec![Own::default()];
        // Those of one effect for the same attacks replace each other.
        let same = |a: &Raised, b: &Raised| {
            (a.ability, &a.stat, &a.tags, &a.events, &a.reach)
                == (b.ability, &b.stat, &b.tags, &b.events, &b.reach)
        };
        for group in self.kind.own.chunk_by(same) {
            let late = group.iter().all(|raised| !raised.told);
            let tells = |raised: &Raised| {
                let scene = self.scene;
                scene.ever_tells(raised.ability, &raised.stat, self.name)
            };
            if late && group.first().is_some_and(tells) {
                continue;
            }
            let (mut values, mut certain) = (Vec::new(), false);
            for raised in group
                .iter()
                .filter(|raised| self.is_for(raised, attack, strike))
            {
                let healthy = raised.health.as_ref().map(|(above, limit)| {
                    let limit = known(raised.ability, limit).all.first().copied()?;
                    let left = self.scene.health(&strike.blow.to, strike.index)?;
                    Some((left >= limit) == *above)
                });
                let tests = raised
                    .tests
                    .iter()
                    .map(|test| self.passes(raised, test, strike.t));
                let tests: Vec<_> = tests.chain(healthy).collect();
                if tests.contains(&Some(false)) {
                    continue;
                }
                let found = known(raised.ability, &raised.formula);
                let silent = || {
                    self.scene
                        .lacks(raised.ability, &raised.stat, self.name, strike.t)
                };
                if raised.told && (!found.sure || found.zero) && !silent() {
                    continue;
                }
                certain |= raised.certain
                    && found.sure
                    && !found.zero
                    && tests.iter().all(Option::is_some);
                values.extend(found.all);
            }
            certain &= values.len() == 1;
            if values.is_empty() {
                continue;
            }
            if !certain {
                values.insert(0, 0.0);
            }
            let stat = group.first().map(|raised| raised.stat.as_str());
            let each = product(&ways, &values).map(|(way, value)| {
                let mut way = way.clone();
                way.sure &= certain;
                match stat {
                    Some("damage") => way.damage += value,
                    Some("crit_damage") => way.crit_damage += value,
                    _ => way.ignored_def += value,
                }
                way
            });
            ways = each.collect();
        }
        ways
    }

    fn is_for(&self, raised: &Raised, attack: &Attack, strike: &Strike) -> bool {
        let named = attack.tags.iter().any(|tag| raised.tags.contains(tag));
        let event = attack.event.as_ref();
        let made = event.is_some_and(|event| raised.events.contains(event));
        let any = raised.tags.is_empty() && raised.events.is_empty();
        let dealt = strike.blow.ability.hash();
        let its_own = !raised.alone || dealt.is_none_or(|dealt| dealt == raised.ability);
        (any || named || made)
            && its_own
            && (raised.reach.is_none() || raised.reach == attack.reach)
            && (raised.stat != "crit_damage" || strike.blow.crit == Some(true))
            && has(&raised.needs, |talent| self.talents.contains_key(talent))
            && !self.has_rule(raised)
            && !self
                .scene
                .ever_tells(raised.ability, &raised.stat, self.name)
    }

    /// Whether `bonus` already works it out.
    fn has_rule(&self, raised: &Raised) -> bool {
        let critical = |rule: &Critical| {
            let needed = format!("c{}", rule.constellation);
            rule.of == self.key && raised.needs == [needed]
        };
        if raised.stat == "crit_damage" && RULES.critical.iter().any(critical) {
            return true;
        }
        raised.stat == "damage"
            && RULES.bonus.iter().any(|rule| {
                let started = rule.started.as_ref().map(|started| &started.buff);
                let mut buffs = started.into_iter().chain(&rule.told_by);
                rule.of == self.key && buffs.any(|buff| buff.hash() == raised.ability)
            })
    }

    /// Whether a parameter of an effect compares as it must. `None` if its value is not known.
    fn passes(
        &self,
        raised: &Raised,
        test: &'a (String, String, Vec<Token>),
        t: i64,
    ) -> Option<bool> {
        let (param, how, formula) = test;
        let stat = |stat: &str| self.scene.stat(stat, self.name, t);
        let known = Known {
            tables: self.tables,
            talents: &self.talents,
            key: self.key,
            others: self.others(),
            constellation: self.constellation,
            params: HashMap::new(),
            stat: &stat,
        };
        let (first, second) = (
            known.single_param(raised.ability, param)?,
            known.single(raised.ability, formula, &[])?,
        );
        Some(match how.as_str() {
            ">" => first > second,
            "<=" => first <= second,
            "<" => first < second,
            _ => first >= second,
        })
    }

    /// What the special energy that the burst took adds to the base of an attack.
    fn poured(&self, attack: &Attack, place: usize, strike: &Strike, at: i64) -> f64 {
        let more = || {
            let mut rules = RULES.poured.iter().filter(|rule| rule.of == self.key);
            let rule = rules.find(|rule| strike.kind() == Some(&rule.kind))?;
            let ability = rule.ability.hash();
            if rule.listed && !attack.added.iter().any(|(of, _)| *of == ability) {
                return None;
            }
            let is_told = self.scene.ever_tells(ability, "flat_damage", self.name);
            if is_told && !self.scene.adds_flat(ability, self.name, strike.t) {
                return None;
            }
            let (talent, index) = rule.ratio.split_once('%')?;
            let ratio = number(index, self.talents.get(talent)?)?;
            let spent = RULES.spent.iter().find(|spent| spent.param == rule.param)?;
            let points = self.points(spent, place, strike, is_told)?;
            Some(points * ratio * self.scene.stat("@atk", self.name, at)?)
        };
        more().unwrap_or_default()
    }

    /// The special energy that counts for a hit. `lasts`: the file tells that it still does.
    fn points(&self, rule: &Spent, place: usize, strike: &Strike, lasts: bool) -> Option<f64> {
        let most = at_constellation(&rule.most, self.constellation).unwrap_or_default();
        let spent = match rule.lasts.filter(|_| strike.kind() != Some("burst")) {
            None => self.spent(place, strike.t)?,
            Some(limit) => {
                let earlier = self.scene.strikes.iter().enumerate().take(place).rev();
                let burst = earlier
                    .take_while(|(_, earlier)| lasts || strike.t - earlier.t <= limit)
                    .find(|(_, s)| self.owns(s.blow) && s.kind() == Some("burst"));
                let Some((burst, last)) = burst else {
                    return Some(0.0);
                };
                let left = self.scene.file.events.iter().any(|event| {
                    let out = matches!(&event.what, What::Swap { to } if to != self.name);
                    out && (last.t..=strike.t).contains(&event.t)
                });
                if left && !lasts {
                    return Some(0.0);
                }
                self.spent(burst, last.t)?
            }
        };
        Some((spent - rule.over).clamp(0.0, most))
    }

    /// What the effects on an attack add to its base: each amount, and whether it is the
    /// one for sure. The file does not tell if an effect is there.
    fn added(
        &self,
        attack: &'a Attack,
        pinned: &HashMap<&str, Pinned>,
        t: i64,
        known: impl Fn(u64, &'a Vec<Token>) -> Values,
    ) -> (Vec<(f64, bool)>, bool) {
        let mut sums = vec![(0.0, true)];
        let mut whole = true;
        for (ability, ways) in &attack.added {
            let mut poured = RULES.poured.iter().filter(|rule| rule.of == self.key);
            if poured.any(|rule| rule.ability.hash() == *ability)
                || self.scene.adds_flat(*ability, self.name, t)
            {
                continue;
            }
            let mut more = Vec::new();
            for formula in ways.iter().filter(|formula| !self.is_reserved(formula)) {
                let values = known(*ability, formula);
                whole &= values.sure;
                let told = formula
                    .iter()
                    .any(|token| matches!(token, Token::Name(name) if pinned.contains_key(name.as_str())));
                if !told || values.all.is_empty() {
                    more.push((0.0, true));
                }
                more.extend(values.all.into_iter().map(|value| (value, told)));
            }
            more.dedup();
            let each = |(sum, sure): (f64, bool)| {
                let more = more.iter();
                more.map(move |(value, likely)| (sum + value, sure && *likely))
            };
            sums = sums.into_iter().flat_map(each).collect();
        }
        (sums, whole)
    }

    /// The same amounts, with each number of charges that the attack can take.
    fn consumed(&self, attack: &Attack, at: i64, added: Vec<(f64, bool)>) -> Vec<(f64, bool)> {
        let mut rules = RULES.consumed.iter().filter(|rule| {
            rule.of == self.key && self.constellation >= rule.constellation && rule.is_for(attack)
        });
        let more = rules.next().and_then(|rule| {
            let number = |name: &String| self.number(&Token::Name(name.clone()));
            let each = number(&rule.each)? * self.scene.stat(&rule.stat, self.name, at)?;
            let times = at_constellation(&rule.times, self.constellation)?;
            Some((each * times, number(&rule.most)? as usize))
        });
        let Some((each, most)) = more else {
            return added;
        };
        let counts = (0..=most).map(|count| count as f64 * each);
        let all = counts.flat_map(|more| added.iter().map(move |(add, _)| (add + more, false)));
        all.collect()
    }

    /// What a passive adds to the base of some hits, and whether this one shows its sign.
    fn strengthened(&self, strike: &Strike, at: i64) -> Option<(f64, bool)> {
        let complete = self.complete.as_ref()?;
        let blow = strike.blow;
        let rule = RULES.strengthened.iter().find(|rule| {
            rule.of == self.key && rule.abilities.iter().any(|a| a.is(&blow.ability))
        })?;
        if self
            .scene
            .adds_flat(rule.followed_by.hash(), self.name, strike.t)
        {
            return None;
        }
        let (talent, index) = rule.ratio.split_once('%')?;
        let ratio = number(index, complete.get(talent)?)?;
        let more = ratio * self.scene.stat(&rule.stat, self.name, at)?;
        let mut signs = self.scene.strikes.iter().filter_map(|next| {
            let sign = self.owns(next.blow) && rule.followed_by.is(&next.blow.ability);
            sign.then_some(next.t - strike.t)
        });
        let follows = signs
            .clone()
            .any(|after| (0..=rule.within).contains(&after));
        // Another hit had it too recently, or has it too soon.
        let taken = signs.any(|after| (rule.within - rule.every..rule.every).contains(&after));
        (follows || !taken).then_some((more, follows))
    }

    /// The most of what the game counts, if an effect tells that it is all there.
    fn full(&self, rule: &Count, t: i64) -> Option<f64> {
        let (effect, spent_by) = rule.full.as_ref()?;
        let mut effects = self.scene.on(self.name, t);
        let (at, _) = effects.find(|(_, buff)| effect.is(&buff.ability))?;
        let spent = self.scene.pressed(self.name, spent_by, t);
        let most = at_constellation(&rule.most, self.constellation)?;
        spent.is_none_or(|spent| spent < at).then_some(most as f64)
    }

    /// Whether an attack can't come at this moment.
    fn is_misplaced(&self, attack: &Attack, strike: &Strike) -> bool {
        let has = |param: &String| {
            let mut tokens = attack.formula.iter();
            tokens.any(|token| matches!(token, Token::Name(name) if name == param))
        };
        let mut rules = RULES.beside.iter().filter(|rule| rule.of == self.key);
        rules.any(|rule| {
            let fits = |gap: i64| (rule.span[0]..=rule.span[1]).contains(&gap);
            let others = || {
                let strikes = self.scene.strikes.iter();
                strikes.filter(|other| self.owns(other.blow))
            };
            let can = || match &rule.beside {
                Mark::Before(ability) => {
                    let gaps: Vec<i64> = others()
                        .filter(|other| ability.is(&other.blow.ability))
                        .map(|other| other.t - strike.t)
                        .collect();
                    let within =
                        |[from, to]: [i64; 2]| gaps.iter().any(|gap| (from..=to).contains(gap));
                    within(rule.span) && !rule.without.is_some_and(within)
                }
                Mark::Press(action) => self
                    .scene
                    .pressed(self.name, action, strike.t)
                    .is_none_or(|at| fits(strike.t - at)),
                // Too long ago, it is not the one that it comes with.
                Mark::Nameless(kind) => others()
                    .filter(|other| other.blow.ability.hash().is_none())
                    .filter(|other| other.action == Some(kind.as_str()))
                    .map(|other| strike.t - other.t)
                    .filter(|gap| (APART..=FAR).contains(gap))
                    .min()
                    .is_none_or(fits),
            };
            rule.params.iter().any(has) && can() == rule.never
        })
    }

    /// Whether a formula is for a constellation that the character does not have.
    fn is_reserved(&self, formula: &[Token]) -> bool {
        RULES.reserved.iter().any(|rule| {
            rule.of == self.key
                && self.constellation < rule.constellation
                && rule.with.iter().all(|token| formula.contains(token))
        })
    }

    /// Works out formulas with the stats of a moment.
    fn known(
        &self,
        pinned: &HashMap<&'a str, Pinned>,
        at: i64,
    ) -> impl Fn(u64, &'a Vec<Token>) -> Values {
        let params = pinned.clone();
        move |ability, formula| {
            let with = |talents| {
                let known = Known {
                    tables: self.tables,
                    talents,
                    key: self.key,
                    others: self.others(),
                    constellation: self.constellation,
                    params: params.clone(),
                    stat: &|stat| self.scene.stat(stat, self.name, at),
                };
                known.values(ability, formula)
            };
            let values = with(&self.talents);
            match &self.complete {
                Some(complete) => values.or(with(complete)),
                None => values,
            }
        }
    }

    fn pinned(&self, place: usize, strike: &Strike) -> HashMap<&'a str, Pinned> {
        let mut pinned = HashMap::new();
        for rule in &RULES.allies {
            let others = self.since(place, strike.t - rule.within).filter(|strike| {
                let element = strike.blow.element.as_ref();
                // Not what an Electro member does by Superconduct.
                let team = self.scene.file.team.iter();
                let mut from = team.filter(|m| Some(&m.name) == strike.blow.from.as_ref());
                !self.owns(strike.blow)
                    && element.is_some_and(|element| rule.elements.contains(element))
                    && from.any(|m| element_of(m, self.tables) == element)
            });
            let names: HashSet<_> = others.map(|s| &s.blow.from).collect();
            for param in &rule.params {
                pinned.insert(param.as_str(), Pinned::Nth(names.len().min(3)));
            }
        }
        let made = strike.blow.gadget;
        let guests = RULES.healthy.iter();
        for rule in guests.filter(|rule| made == Some(rule.gadget)) {
            if let Some(counts) = self.scene.healthy(rule, strike.t) {
                let ratios = counts.into_iter().map(|n| 1.0 + rule.each * n as f64);
                pinned.insert(rule.param.as_str(), Pinned::one_of(ratios.collect()));
            }
        }
        for rule in &RULES.spent {
            if let Some(points) = self.points(rule, place, strike, false) {
                pinned.insert(rule.param.as_str(), Pinned::Value(points));
            }
        }
        let stacked = RULES.stacked.iter().filter(|rule| rule.of == self.key);
        for rule in stacked.filter(|rule| self.constellation >= rule.constellation) {
            if let Some(counts) = self.stacked(rule, place, strike.t) {
                pinned.insert(rule.param.as_str(), Pinned::one_of(counts));
            }
        }
        for rule in &RULES.count {
            if let Some(most) = self.full(rule, strike.t) {
                pinned.insert(rule.param.as_str(), Pinned::one_of(vec![most]));
            }
        }
        for rule in RULES.bond.iter().filter(|rule| rule.of == self.key) {
            if self.constellation < rule.constellation {
                continue;
            }
            if let Some(ratios) = self.bond(rule, strike.t) {
                pinned.insert(rule.param.as_str(), Pinned::one_of(ratios));
            }
            if let Some(param) = &rule.atk {
                let changes = self.scene.bonds(self.name);
                let last = changes.filter(|(at, _)| *at < strike.t - 16).last();
                let moments = last.map(|(at, _)| (at + 60).min(strike.t));
                let moments = moments.into_iter().chain([strike.t]);
                let mut atk: Vec<_> = moments
                    .filter_map(|at| self.scene.stat("@atk", self.name, at))
                    .collect();
                atk.dedup();
                pinned.insert(param.as_str(), Pinned::one_of(atk));
            }
        }
        for rule in RULES.gathered.iter().filter(|rule| rule.of == self.key) {
            let (levels, sure) = self.gathered(rule, strike.t).unwrap_or_default();
            for (param, number) in &rule.params {
                let number = self.number(&Token::Name(number.clone()));
                if let Some(number) = number.filter(|_| !levels.is_empty()) {
                    let values: Vec<_> = levels.iter().map(|level| level * number).collect();
                    let value = match values.as_slice() {
                        [value] if sure => Pinned::Value(*value),
                        _ => Pinned::Among(values),
                    };
                    pinned.insert(param.as_str(), value);
                }
            }
        }
        pinned
    }

    /// A hit that takes a part of the Bond of Life counts with what was there before, and the file
    /// can have the loss up to 16 ms too soon.
    fn bond(&self, rule: &Bond, t: i64) -> Option<Vec<f64>> {
        let hp = self.scene.stat("@hp", self.name, t)?;
        let number = |name: &Option<String>| {
            let token = name.clone().map(Token::Name);
            token.map(|token| self.number(&token))
        };
        let each = number(&rule.each).map_or(Some(1.0), |each| each.map(|each| each * 100.0))?;
        let most = number(&rule.most).unwrap_or(Some(f64::INFINITY))?;
        let levels = self.scene.bonds(self.name);
        let before = levels.clone().filter(|(at, _)| *at < t - 16).last();
        let near = levels.filter(|(at, _)| (t - 16..=t).contains(at));
        let all = before.into_iter().chain(near);
        let mut all: Vec<_> = all.map(|(_, bond)| (bond / hp * each).min(most)).collect();
        all.dedup();
        (!all.is_empty()).then_some(all)
    }

    /// How many stacks a hit can have, give or take one: the game does not tell when it counts.
    fn stacked(&self, rule: &Stacked, place: usize, t: i64) -> Option<Vec<f64>> {
        let pressed = self.scene.pressed(self.name, &rule.since, t)?;
        let (from, to) = if rule.taken {
            let before = self.scene.pressed(self.name, &rule.since, pressed - AGAIN);
            (before.unwrap_or(i64::MIN), pressed)
        } else {
            (pressed, t)
        };
        let strikes = || {
            let strikes = self.scene.strikes.iter().enumerate().take(place);
            strikes.filter(move |(_, strike)| (from..=to).contains(&strike.t))
        };
        let is_first = |strike: &Strike| {
            let after = rule.after.as_ref();
            after.is_some_and(|after| after.is(&strike.blow.ability)) && self.owns(strike.blow)
        };
        let first = strikes().find(|(_, strike)| is_first(strike));
        let (mut sure, mut count, mut last) = (0, 0, None);
        for (index, strike) in strikes().filter(|(i, _)| first.is_none_or(|(first, _)| *i > first))
        {
            // What her skill left can land during another action.
            let kinds = [strike.action, strike.blow.origin.as_deref()];
            let mut kinds = kinds.into_iter().flatten();
            let own = self.owns(strike.blow)
                && kinds.any(|kind| rule.kinds.iter().any(|known| known == kind));
            let counts = own || rule.with.iter().any(|with| self.scene.raises(with, index));
            let [never, maybe] = rule.lands.unwrap_or_default();
            if counts
                && t - strike.t >= never
                && last.is_none_or(|last| strike.t - last >= rule.every)
            {
                (count, last) = (count + 1, Some(strike.t));
                sure += usize::from(t - strike.t >= maybe);
            }
        }
        let by = |values| at_constellation(values, self.constellation).unwrap_or_default();
        let (first, more) = (by(&rule.first), by(&rule.more));
        let most = self.number(&Token::Name(rule.most.clone()))?;
        let counts = if rule.lands.is_some() {
            first + sure..=first + count * (1 + more)
        } else {
            first + count.max(1) - 1..=first + (count + 1) * (1 + more)
        };
        let mut counts: Vec<_> = counts.map(|count| (count as f64).min(most)).collect();
        counts.dedup();
        Some(counts)
    }

    /// What the last burst may have taken, and whether it is sure: the file does not tell what was
    /// gathered before the fight, and older ones leave out the particles caught with a full bar.
    fn gathered(&self, rule: &Gathered, t: i64) -> Option<(Vec<f64>, bool)> {
        let number = |number: &String| self.number(&Token::Name(number.clone()));
        let burst = self.scene.pressed(self.name, "burst", t)?;
        let before = self.scene.pressed(self.name, "burst", burst - 1);
        let (mut spent, mut caught, mut last) = (0.0, 0, None);
        for event in &self.scene.file.events {
            let What::Energy(level) = &event.what else {
                continue;
            };
            if event.t > burst || before.is_some_and(|before| event.t <= before) {
                continue;
            }
            let change = level.change.unwrap_or_default();
            if level.of == self.name {
                let apart = last.is_none_or(|last| event.t - last >= rule.every);
                // Those caught with a full bar count too.
                if apart && matches!(level.cause.as_deref(), Some("particle" | "orb")) {
                    (caught, last) = (caught + 1, Some(event.t));
                }
            } else if change < 0.0 && level.cause.as_deref() == Some("burst") {
                let mut team = self.scene.file.team.iter();
                let member = team.find(|member| member.name == level.of)?;
                let same = element_of(member, self.tables) == Some(&rule.element);
                let [of_element, of_others] = &rule.more;
                let more = number(if same { of_element } else { of_others });
                spent -= change * (1.0 + more.unwrap_or_default());
            }
        }
        if spent == 0.0 {
            return None;
        }
        let (spent, particle) = (spent * number(&rule.each)?, number(&rule.particle));
        let Some(particle) = particle else {
            return Some((vec![spent.min(rule.most)], true));
        };
        let level = |missed: u32| (spent + f64::from(caught + missed) * particle).min(rule.most);
        let settled = self.missed.borrow();
        let missed = (0..=MISSED).filter(|n| settled.get(&burst).is_none_or(|all| all.contains(n)));
        let mut levels: Vec<_> = missed.map(level).collect();
        levels.dedup();
        // Already the most that it can be.
        Some((levels, level(0) >= rule.most))
    }

    /// The special energy that the burst of a hit took.
    fn spent(&self, place: usize, t: i64) -> Option<f64> {
        let mut first = t;
        let earlier = self.scene.strikes.iter().take(place).rev();
        for earlier in earlier.filter(|s| self.owns(s.blow) && s.kind() == Some("burst")) {
            if first - earlier.t > BURST_GAP {
                break;
            }
            first = earlier.t;
        }
        let change = |event: &Event| match &event.what {
            What::SpecialEnergy(level) if level.of == self.name => level.change,
            _ => None,
        };
        let events = &self.scene.file.events;
        let mut around = events.iter().rev();
        let around = around.find(|event| {
            (first - SPENT..=first + 300).contains(&event.t)
                && change(event).is_some_and(|change| change < 0.0)
        })?;
        // What came after the press is taken too, but does not count.
        let press = self.scene.pressed(self.name, "burst", around.t);
        let press = press.filter(|press| around.t - press <= SPENT);
        let after = events
            .iter()
            .take_while(|event| !std::ptr::eq(*event, around));
        let after = after.filter(|event| press.is_some_and(|press| event.t > press));
        let late: f64 = after
            .filter_map(change)
            .filter(|change| *change > 0.0)
            .sum();
        change(around).map(|change| -change - late)
    }

    /// Its last skill and burst.
    fn pressed(&self, t: i64) -> Vec<i64> {
        let last = |wanted| Some(self.scene.pressed(self.name, wanted, t)? + 1);
        ["skill", "burst"].into_iter().filter_map(last).collect()
    }

    /// The skill and the burst before those pressed just now, which have launched nothing yet.
    fn replaced(&self, t: i64) -> Vec<i64> {
        let before = |wanted| {
            let last = self.scene.pressed(self.name, wanted, t)?;
            let before = self.scene.pressed(self.name, wanted, last - AGAIN)?;
            (t - last < STARTING).then_some(before + 1)
        };
        ["skill", "burst"].into_iter().filter_map(before).collect()
    }

    /// When the stats of a hit were read, for those that keep them.
    fn launch(&self, rule: &Launched, t: i64) -> Option<i64> {
        let events = self.scene.file.events.iter().rev();
        let mut recent = events
            .skip_while(|event| event.t > t)
            .take_while(|event| t - event.t <= rule.within);
        recent.find_map(|event| {
            let (pressed, action) = match &event.what {
                What::Move { by, action, .. } if by == self.name => (false, action),
                What::Press { by, action, .. } if by == self.name => (true, action),
                _ => return None,
            };
            if !rule.after.contains(action) {
                return None;
            }
            let lands = |strike: &&Strike| {
                strike.t >= event.t && self.owns(strike.blow) && strike.action == Some(action)
            };
            let landed = self.scene.strikes.iter().find(lands);
            Some(match landed.filter(|_| rule.landed && !pressed) {
                Some(strike) => strike.t,
                None => event.t + rule.wait + i64::from(pressed || rule.landed),
            })
        })
    }

    /// What the rules add to the damage bonuses.
    fn bonus(&self, place: usize, strike: &Strike, kind: Option<&str>) -> Values {
        let mut values = Values::one(0.0);
        for rule in &self.bonuses {
            let element = rule.element.as_deref();
            if kind != Some(&rule.kind)
                || rule.without_bond && self.scene.bonds(self.name).next().is_some()
                || !rule.abilities.is_empty()
                    && !rule.abilities.iter().any(|a| a.is(&strike.blow.ability))
                || element.is_some_and(|element| strike.blow.element.as_deref() != Some(element))
                || rule.stopped_by.as_deref().is_some_and(|kind| {
                    self.since(place, strike.t - rule.stopped_for)
                        .any(|s| self.owns(s.blow) && s.kind() == Some(kind))
                })
            {
                continue;
            }
            let told = rule.told_by.as_ref();
            if told.is_some_and(|told| self.scene.tells(told, self.name, strike.t)) {
                continue;
            }
            let more: Option<Vec<f64>> = match &rule.each {
                Some(each) => self.number(each).map(|each| {
                    let most = at_constellation(&rule.most, self.constellation);
                    let counts = 0..=most.unwrap_or_default();
                    counts.map(|count| count as f64 * each).collect()
                }),
                None => rule.values.iter().map(|v| self.number(v)).collect(),
            };
            let Some(mut more) = more else {
                continue;
            };
            if let Some(started) = &rule.started {
                match self.started(rule, started, place, strike) {
                    Start::No => continue,
                    Start::Maybe => more.insert(0, 0.0),
                    Start::At(at) => {
                        let counted = rule.counted.as_ref();
                        let index = counted.map_or(0, |counted| self.count(counted, at));
                        more = vec![more[index.min(more.len() - 1)]];
                    }
                }
            }
            if let Some(by) = &rule.by_member {
                let team = self.scene.file.team.iter();
                let same = team.filter(|m| element_of(m, self.tables) == Some(&by.element));
                let count = same.count() + usize::from(self.constellation >= by.more);
                let Some(value) = count.min(more.len()).checked_sub(1).map(|i| more[i]) else {
                    continue;
                };
                more = vec![value];
            }
            if rule.maybe {
                more.insert(0, 0.0);
            }
            values.sure &= more.len() == 1;
            let sums = values
                .all
                .iter()
                .flat_map(|sum| more.iter().map(move |v| sum + v));
            values.all = sums.collect();
        }
        values
    }

    /// The CRIT DMG of this attack only: its own, with what the rules give.
    fn critical(&self, attack: &Attack, t: i64, mut crit: Values) -> Values {
        let mine = RULES.critical.iter().filter(|rule| {
            let has = |token: &Token| matches!(token, Token::Name(name) if *name == rule.param);
            rule.of == self.key
                && rule.constellation <= self.constellation
                && attack.formula.iter().any(has)
        });
        let mut supposed = false;
        let values = mine.filter_map(|rule| {
            let with = rule.with.as_ref();
            supposed |= with.is_some_and(|with| !self.scene.tells(with, self.name, t));
            self.number(&rule.value)
        });
        let more: f64 = values.sum();
        if crit.all.is_empty() {
            crit.all.push(0.0);
        }
        let mut all: Vec<_> = crit.all.iter().map(|crit| crit + more).collect();
        if supposed {
            all.append(&mut crit.all);
            crit.sure = false;
        }
        crit.all = all;
        crit
    }

    pub fn number(&self, token: &Token) -> Option<f64> {
        match token {
            Token::Number(number) => Some(*number),
            Token::Name(name) => {
                let (talent, index) = name.split_once('%')?;
                number(index, self.talents.get(talent)?)
            }
        }
    }

    /// A number of a talent that gave something: it is unlocked.
    pub fn given_number(&self, name: &str) -> Option<f64> {
        let (talent, index) = name.split_once('%')?;
        let known = self.talents.get(talent).copied();
        number(
            index,
            known.or_else(|| {
                self.kind
                    .talents
                    .get(talent)?
                    .levels
                    .first()
                    .map(Vec::as_slice)
            })?,
        )
    }

    fn count(&self, counted: &Counted, at: i64) -> usize {
        let hits = self.scene.strikes.iter().filter(|strike| {
            self.owns(strike.blow)
                && (strike.t - at).abs() <= counted.around
                && counted.abilities.iter().any(|a| a.is(&strike.blow.ability))
        });
        hits.count()
    }

    fn started(&self, rule: &Bonus, started: &Started, place: usize, strike: &Strike) -> Start {
        let mut pressed = false;
        let mut given = None;
        for event in &self.scene.file.events {
            match &event.what {
                What::Buff(buff)
                    if buff.to == self.name
                        && started.buff.is(&buff.ability)
                        && event.t < strike.t
                        && buff.until.is_none_or(|until| strike.t <= until) =>
                {
                    given = Some(event.t);
                }
                What::Press { by, skill, .. } if by == self.name => {
                    pressed |= *skill == Some(started.skill)
                        && (0..started.lasts).contains(&(strike.t - event.t));
                }
                _ => {}
            }
        }
        let Some(at) = given else {
            let told = self.constellation >= started.constellation;
            return if told || !pressed {
                Start::No
            } else {
                Start::Maybe
            };
        };
        let raised = self.since(place, at).filter(|earlier| {
            self.owns(earlier.blow)
                && earlier.kind() == Some(rule.kind.as_str())
                && (rule.element.is_none() || earlier.blow.element == rule.element)
        });
        if raised.count() >= started.hits {
            Start::No
        } else {
            Start::At(at)
        }
    }

    /// The hits before this one, back to a time.
    fn since(&self, place: usize, from: i64) -> impl Iterator<Item = &Strike<'a>> {
        let before = self.scene.strikes.iter().take(place).rev();
        before.take_while(move |strike| strike.t >= from)
    }

    /// What the team multiplies the damage of a reaction dealt by itself by: its base, then all
    /// of it. Nothing if it is not known.
    pub fn team_factors(&self, reaction: &str, t: i64) -> Option<(f64, f64)> {
        if !DIRECT.contains(&reaction) {
            return None;
        }
        let mut base = 1.0;
        for member in &self.scene.file.team {
            let sheet = self.scene.sheet(&member.name)?;
            let kind = self.tables.characters.get(&sheet.character.key)?;
            let open = kind.talents.values().filter(|t| t.is_open(sheet.character));
            for more in open.filter_map(|talent| talent.base.get(reaction)) {
                let least = self.scene.stat_at_least(&more.stat, &member.name, t)?;
                base += if least * more.share >= more.most {
                    more.most
                } else {
                    self.scene.stat(&more.stat, &member.name, t)? * more.share
                };
            }
        }
        let elevation = format!("{reaction}_elevation");
        Some((base, 1.0 + self.scene.plain(&elevation, self.name, t)?))
    }
}

/// What effects can add to the reaction bonus of a Lunar or Stellar hit. The file does not tell if
/// they are there.
fn raised<'a>(
    attack: &'a Attack,
    lent: f64,
    known: impl Fn(u64, &'a Vec<Token>) -> Values,
) -> Values {
    let mut values = Values::one(0.0);
    for (ability, formula) in &attack.raised {
        for more in known(*ability, formula).all {
            values.all.push(more);
            values.sure = false;
        }
    }
    if lent > 0.0 {
        let with: Vec<_> = values.all.iter().map(|value| value + lent).collect();
        values.all.extend(with);
        values.sure = false;
    }
    values
}

enum Start {
    No,
    /// The file does not tell when.
    Maybe,
    At(i64),
}
