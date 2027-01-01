//! What surrounds a hit: who was on the field, the buffs, the hits before it.

use std::collections::HashMap;

use super::Attack;
use super::stats::Sheet;
use crate::file::{Blow, Buff, Change, Enemy, File, What, hash};
use crate::tables::Tables;

/// A hit sent just before the end of a buff can come after it.
const LATE: i64 = 60;
const ESCOFFIER_C2: &str = "Avatar_Escoffier_Constellation_2";
/// Of Escoffier's ATK. The event has the amount of when it was given, but it follows her ATK.
const ESCOFFIER_C2_RATIO: f64 = 2.4;
/// The ATK they give changes by steps: a new amount comes while the one before still lasts.
const STEPS: [&str; 2] = ["Weapon_Catalyst_Bludnye", "Avatar_Vodyanitsa_ElementalArt"];
/// CRIT DMG of Vodyanitsa's second constellation. Older files do not tell its amount.
const VODYANITSA_C2: &str = "Bullet_Vodyanitsa_ElementalArt";
const VODYANITSA_C2_CRIT: f64 = 0.5;

pub(super) struct Scene<'a> {
    pub file: &'a File,
    sheets: HashMap<&'a str, Sheet<'a>>,
    /// The hits of the team.
    pub strikes: Vec<Strike<'a>>,
    buffs: Vec<(i64, &'a Buff)>,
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
}

/// What buffs add to one hit.
#[derive(Default)]
pub(super) struct Given {
    pub flat: f64,
    pub bonus: f64,
    pub crit_damage: f64,
}

impl<'a> Scene<'a> {
    pub fn new(file: &'a File, tables: &Tables) -> Self {
        let mut scene = Self {
            file,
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
                    let (action, step) = told.or(last.copied()).unzip();
                    scene.strikes.push(Strike {
                        index,
                        t,
                        blow,
                        absorbed,
                        action,
                        step: step.flatten(),
                    });
                }
                What::Buff(buff) => scene.buffs.push((t, buff)),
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

    fn is_on_field(&self, name: &str, t: i64) -> bool {
        let last = self.swaps.iter().take_while(|(at, _)| *at <= t).last();
        last.is_some_and(|(_, on)| *on == name)
    }

    /// The buffs on someone, and when they were given.
    fn on(&self, name: &str, t: i64) -> impl Iterator<Item = (i64, &'a Buff)> {
        let active = |(at, buff): &&(i64, &Buff)| {
            buff.to == name
                && *at < t
                && buff.until.is_none_or(|until| t <= until + late(buff))
                && buff
                    .on_field
                    .is_none_or(|on| on == self.is_on_field(name, t))
        };
        let active: Vec<_> = self.buffs.iter().filter(active).copied().collect();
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
        let plain = |change: &&Change| {
            change.stat == stat && change.attacks.is_empty() && change.elements.is_empty()
        };
        let mut sum = 0.0;
        for (_, buff) in self.on(name, t) {
            for change in buff.stats.iter().filter(plain) {
                if buff.only.is_some() {
                    return None;
                }
                sum += change.value?;
            }
        }
        Some(sum)
    }

    pub fn attack(&self, name: &str, t: i64) -> Option<f64> {
        let sheet = self.sheet(name)?;
        let share = 1.0 + sheet.get("atk_") + self.plain("atk%", name, t)?;
        Some(sheet.get("base_atk") * share + sheet.get("atk") + self.plain("atk", name, t)?)
    }

    pub fn resistance(&self, enemy: &str, element: &str, t: i64) -> Option<f64> {
        let usual = *self.enemy(enemy)?.resistances.get(element)?;
        // Less DEF is not part of the formula.
        if self.on(enemy, t).any(|(_, buff)| lowers_defense(buff)) {
            return None;
        }
        let own = format!("{element}_resist");
        Some(usual + self.plain("resist", enemy, t)? + self.plain(&own, enemy, t)?)
    }

    /// What is read when the hit lands.
    pub fn on_hit(&self, place: usize, attack: Attack) -> Option<Given> {
        let strike = self.strikes.get(place)?;
        let blow = strike.blow;
        let (from, element) = (blow.from.as_deref()?, blow.element.as_deref()?);
        let own = format!("{element}_damage");
        let mut given = Given::default();
        for (at, buff) in self.on(from, strike.t) {
            if buff.on_cryo && !blow.on_cryo || self.is_used_up(at, buff, place) {
                continue;
            }
            for change in buff.stats.iter().filter(|c| applies(c, attack, element)) {
                let scoped = !change.attacks.is_empty() || !change.elements.is_empty();
                let total = match change.stat.as_str() {
                    "flat_damage" => &mut given.flat,
                    "crit_damage" if scoped => &mut given.crit_damage,
                    "damage" => &mut given.bonus,
                    "ignored_def" => return None,
                    stat if stat == own => &mut given.bonus,
                    _ => continue,
                };
                if buff.only.is_some() {
                    return None;
                }
                *total += if buff.ability.hash() == Some(hash(ESCOFFIER_C2)) {
                    self.attack(buff.from.as_deref()?, strike.t)? * ESCOFFIER_C2_RATIO
                } else if buff.ability.hash() == Some(hash(VODYANITSA_C2)) {
                    change.value.unwrap_or(VODYANITSA_C2_CRIT)
                } else {
                    change.value?
                };
            }
        }
        Some(given)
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
    let ability = buff.ability.hash().filter(|_| gives_atk)?;
    STEPS
        .iter()
        .any(|name| hash(name) == ability)
        .then_some(ability)
}

fn late(buff: &Buff) -> i64 {
    if buff.hits.is_some() { LATE } else { 0 }
}

fn lowers_defense(buff: &Buff) -> bool {
    buff.stats
        .iter()
        .any(|change| change.stat.starts_with("def"))
}

fn applies(change: &Change, attack: Attack, element: &str) -> bool {
    (change.attacks.is_empty() || change.attacks.iter().any(|a| a == attack.key()))
        && (change.elements.is_empty() || change.elements.iter().any(|e| e == element))
}
