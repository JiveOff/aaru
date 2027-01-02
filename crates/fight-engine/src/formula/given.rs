//! The buffs of a file, with what it does not tell: the effects of gear and talents that never
//! end, and what `rules.toml` adds.

use std::collections::{HashMap, HashSet};

use super::cast;
use super::rules::{AROUND, Exposed, Given, Grows, Named, RULES, Shared, Unsaid, counted_down};
use super::stats::Sheet;
use crate::file::{Ability, Buff, Change, File, Member, What};
use crate::tables::{Always, Formula, Tables, Token, Worn};

/// Steps that replace each other at once.
const AT_ONCE: i64 = 100;
pub(super) const ALWAYS: i64 = i64::MIN;

pub(super) fn buffs(
    file: &File,
    tables: &Tables,
    sheets: &HashMap<&str, Sheet>,
) -> Vec<(i64, Buff)> {
    let mut all: Vec<_> = file
        .events
        .iter()
        .filter_map(|event| match &event.what {
            What::Buff(buff) => {
                let prompt = RULES.prompt.iter().any(|of| of.is(&buff.ability));
                Some((event.t - i64::from(prompt), buff.clone()))
            }
            _ => None,
        })
        .collect();
    extend_last(&mut all);
    all.retain(|(_, buff)| !is_from_bond(file, buff));
    let moon = cast::moonsign(file);
    let mut more = Vec::new();
    let elements = file.team.iter().map(|member| element_of(member, tables));
    let elements: HashSet<_> = elements.collect();
    // The count is not known with a member whose element is not.
    let elements = Some(elements)
        .filter(|all| !all.contains(&None))
        .unwrap_or_default();
    for member in &file.team {
        let Some(sheet) = sheets.get(member.name.as_str()) else {
            continue;
        };
        let passives = passives(sheet, tables).map(|always| (always, 1));
        for (always, refinement) in worn(sheet, tables).into_iter().chain(passives) {
            for maybe in [false, true] {
                more.extend(endless(always, refinement, maybe, sheet, tables, member));
            }
        }
        more.extend(near(sheet, member));
        for rule in RULES.given.iter().filter(|rule| applies(rule, sheet, moon)) {
            let prevented = is_prevented(rule, member, file, tables);
            if prevented == Some(true) {
                continue;
            }
            let to = file
                .team
                .iter()
                .filter(|to| rule.team || rule.others != (to.name == member.name));
            let mut stats: Vec<_> = rule.stats.iter().map(Worn::change).collect();
            let seen = |with: &Named| all.iter().any(|(_, buff)| with.is(&buff.ability));
            let known = (!rule.one_enemy || file.enemies.len() == 1) && prevented.is_some();
            if !known || !rule.seen_with.as_ref().is_none_or(seen) {
                stats.iter_mut().for_each(|change| change.value = None);
            }
            if !rule.by_elements.is_empty() {
                let count = elements.len().checked_sub(1);
                let value = count.and_then(|index| rule.by_elements.get(index));
                for change in &mut stats {
                    change.value = value.copied();
                }
            }
            if !rule.by_refinement.is_empty() && known {
                by_refinement(&mut stats, rule, sheet);
            }
            more.extend(to.map(|to| Buff {
                from: Some(member.name.clone()),
                to: to.name.clone(),
                ability: Ability::numbered(rule.ability.hash()),
                stats: stats.clone(),
                ..Buff::default()
            }));
        }
    }
    more.extend(resonances(file, tables));
    let exposed: Vec<_> = exposed(file, sheets, &all).collect();
    let maybe = |buff: &Buff| {
        let mut rules = RULES.given.iter().filter(|rule| rule.maybe);
        rules.any(|rule| rule.ability.is(&buff.ability))
    };
    more.retain_mut(|buff| {
        let mut first = None;
        for (t, known) in &mut all {
            let same = known.ability.hash() == buff.ability.hash();
            if known.to == buff.to && same && is_about(known, buff) {
                first = Some(first.map_or(*t, |first: i64| first.min(*t)));
                complete(known, buff);
            }
        }
        // The file tells when it changes: before that, it was there from the start.
        buff.until = first;
        first.is_none() || !maybe(buff)
    });
    for member in &file.team {
        if let Some(sheet) = sheets.get(member.name.as_str()) {
            more.extend(away(sheet, member, &all));
        }
    }
    let cast = cast::buffs(file, sheets, &all);
    all.extend(more.into_iter().map(|buff| (ALWAYS, buff)));
    all.extend(exposed);
    all.extend(cast);
    add_silent(&mut all, file, sheets);
    add_all_unsaid(&mut all, sheets);
    add_blessed(&mut all, file, sheets);
    for rule in &RULES.shared {
        share(&mut all, file, tables, sheets, rule);
    }
    all.sort_by_key(|(t, _)| *t);
    all
}

fn add_all_unsaid(all: &mut [(i64, Buff)], sheets: &HashMap<&str, Sheet>) {
    // One effect can come as several buffs: what one of them tells is not added to the others.
    let said: Vec<_> = RULES.unsaid.iter().map(|rule| said(all, rule)).collect();
    for (_, buff) in all {
        let from = buff.from.as_deref().and_then(|from| sheets.get(from));
        for (rule, _) in RULES.unsaid.iter().zip(&said).filter(|(_, said)| !**said) {
            add_unsaid(buff, from, rule);
        }
    }
}

fn by_refinement(stats: &mut [Change], rule: &Given, sheet: &Sheet) {
    let level = (sheet.weapon.refinement as usize).checked_sub(1);
    let value = level
        .and_then(|level| rule.by_refinement.get(level))
        .copied();
    for change in stats {
        match &mut change.formula {
            Some(formula) => refine(formula, value),
            None => change.value = value,
        }
    }
}

/// What is worked out from the Bond of Life instead.
fn is_from_bond(file: &File, buff: &Buff) -> bool {
    let mut rules = RULES
        .bond
        .iter()
        .filter_map(|rule| rule.instead_of.as_ref());
    rules.any(|ability| ability.is(&buff.ability))
        && buff.stats.iter().all(|change| change.stat == "flat_damage")
        && file
            .events
            .iter()
            .any(|event| matches!(&event.what, What::Bond(_)))
}

/// Some files end the last hit of a buff too soon.
fn extend_last(all: &mut [(i64, Buff)]) {
    // The effect lasts from its first piece.
    let mut started: HashMap<(String, Option<u64>), (i64, Option<i64>)> = HashMap::new();
    for (at, buff) in all {
        let Some(rule) = counted_down(buff) else {
            continue;
        };
        let key = (buff.to.clone(), buff.ability.hash());
        let first = match started.get(&key) {
            Some((first, until)) if *until == Some(*at) => *first,
            _ => *at,
        };
        started.insert(key, (first, buff.until));
        let short = buff.until.is_some_and(|until| until - *at <= AT_ONCE);
        if buff.hits == Some(1) && short {
            buff.until = Some(first + rule.lasts);
            buff.only = Some("enemy".to_owned());
        }
    }
}

fn add_silent(all: &mut Vec<(i64, Buff)>, file: &File, sheets: &HashMap<&str, Sheet>) {
    for rule in &RULES.grows {
        let silent = silent(all, file, sheets, rule);
        all.extend(silent);
    }
}

/// The file does not tell this effect on its giver before they leave the field and come back.
fn silent(
    told: &[(i64, Buff)],
    file: &File,
    sheets: &HashMap<&str, Sheet>,
    rule: &Grows,
) -> Vec<(i64, Buff)> {
    let of = |sheet: &Sheet| sheet.character.key == rule.of;
    let mut team = file.team.iter().map(|member| member.name.as_str());
    let giver = team.find(|name| {
        let sheet = sheets.get(name);
        sheet.is_some_and(|s| of(s) && s.character.ascension >= rule.ascension)
    });
    let Some(giver) = giver else {
        return Vec::new();
    };
    let presses = file.events.iter().filter_map(|event| match &event.what {
        What::Press { by, action, .. } if by == giver && *action == rule.press => Some(event.t),
        _ => None,
    });
    presses
        .map(|t| {
            let after = file.events.iter().filter(|event| event.t > t);
            let left = after.filter_map(|event| match &event.what {
                What::Swap { to: who } | What::Press { by: who, .. } if who != giver => {
                    Some(event.t)
                }
                // Pressed several times for one burst.
                What::Press { action, .. } if *action == rule.press => Some(event.t),
                _ => None,
            });
            let again = told
                .iter()
                .filter(|(at, buff)| *at >= t && rule.ability.is(&buff.ability) && buff.to == giver)
                .map(|(at, _)| *at);
            let until = left.chain(again).chain([t + rule.wait + rule.lasts]).min();
            let buff = Buff {
                from: Some(giver.to_owned()),
                to: giver.to_owned(),
                ability: Ability::numbered(rule.ability.hash()),
                until,
                on_field: Some(true),
                stats: rule.stats.clone(),
                ..Buff::default()
            };
            // It comes with its first amount, not with the press.
            (t + rule.wait - AROUND, buff)
        })
        .collect()
}

/// One ability can give several effects.
fn is_about(told: &Buff, known: &Buff) -> bool {
    let mut stats = told.stats.iter();
    told.stats.is_empty() || stats.any(|told| known.stats.iter().any(|k| k.stat == told.stat))
}

/// Takes what the file leaves without an amount from what is known of the same effect.
fn complete(told: &mut Buff, known: &Buff) {
    let has = |stats: &[Change], stat: &str| {
        let mut same = stats.iter().filter(|change| change.stat == stat);
        same.any(|change| change.value.is_some() || change.formula.is_some())
    };
    for change in &known.stats {
        let untold = told.stats.iter().any(|c| c.stat == change.stat);
        if untold && !has(&told.stats, &change.stat) && has(&known.stats, &change.stat) {
            told.stats.retain(|c| c.stat != change.stat);
            let same = known.stats.iter().filter(|c| c.stat == change.stat);
            told.stats.extend(same.cloned());
        }
    }
}

fn refine(formula: &mut Formula, value: Option<f64>) {
    for token in formula {
        if let (Token::Name(name), Some(value)) = (&*token, value)
            && name == "refined"
        {
            *token = Token::Number(value);
        }
    }
}

fn resonances(file: &File, tables: &Tables) -> Vec<Buff> {
    let same = |element: &String| {
        let team = file.team.iter();
        team.filter(|member| element_of(member, tables) == Some(element))
            .count()
    };
    let full = file.team.len() == 4;
    let rules = RULES.resonance.iter();
    let active = rules.filter(|rule| full && same(&rule.element) >= 2);
    active
        .flat_map(|rule| {
            file.team.iter().map(|to| Buff {
                to: to.name.clone(),
                ability: Ability::numbered(rule.ability.hash()),
                stats: rule.stats.clone(),
                ..Buff::default()
            })
        })
        .collect()
}

pub(super) fn element_of<'a>(member: &Member, tables: &'a Tables) -> Option<&'a String> {
    let kind = tables.characters.get(member.key.as_ref()?)?;
    kind.element.as_ref()
}

/// By the elements of the three others. `None`: one that is not known would decide.
fn is_prevented(rule: &Given, member: &Member, file: &File, tables: &Tables) -> Option<bool> {
    let others = file.team.iter().filter(|other| other.name != member.name);
    let others = others.map(|other| element_of(other, tables));
    let others: Vec<_> = others
        .map(|element| element.map(|element| rule.unless_all.contains(element)))
        .collect();
    if rule.unless_all.is_empty() || others.len() < 3 || others.contains(&Some(false)) {
        return Some(false);
    }
    (!others.contains(&None)).then_some(true)
}

fn applies(rule: &Given, sheet: &Sheet, moon: usize) -> bool {
    let character = sheet.character;
    let held = rule.weapon.as_ref() == Some(&sheet.weapon.key);
    let better = RULES.given.iter().any(|other| {
        other.ability.hash() == rule.ability.hash()
            && other.constellation > rule.constellation
            && character.constellation >= other.constellation
    });
    (rule.of == character.key || held)
        && !better
        && moon >= rule.moonsign
        && character.constellation >= rule.constellation
        && character.ascension >= rule.ascension
}

fn worn<'a>(sheet: &Sheet, tables: &'a Tables) -> Vec<(&'a Always, u32)> {
    let weapon = tables.weapons.get(&sheet.weapon.key);
    let weapon = weapon.and_then(|weapon| weapon.always.as_ref());
    let mut found: Vec<_> = weapon
        .map(|always| (always, sheet.weapon.refinement))
        .into_iter()
        .collect();
    for (set, effects) in &tables.set_effects {
        let active = effects
            .iter()
            .filter(|(pieces, _)| sheet.wears(set, **pieces));
        found.extend(active.map(|(_, always)| (always, 1)));
    }
    found
}

fn passives<'a>(sheet: &Sheet, tables: &'a Tables) -> impl Iterator<Item = &'a Always> {
    let character = sheet.character;
    let kind = tables.characters.get(&sheet.character.key);
    let talents = kind.into_iter().flat_map(|kind| kind.talents.values());
    let open = talents.filter(move |talent| talent.is_open(character));
    open.filter_map(|talent| talent.always.as_ref())
}

fn endless(
    always: &Always,
    refinement: u32,
    maybe: bool,
    sheet: &Sheet,
    tables: &Tables,
    member: &Member,
) -> Option<Buff> {
    let level = (refinement as usize).checked_sub(1)?;
    let kind = &tables.weapons.get(&sheet.weapon.key)?.kind;
    let stats = always.levels.get(level)?.iter();
    let stats = stats.filter(|worn| worn.holders.is_empty() || worn.holders.contains(kind));
    let stats = stats.filter(|worn| worn.maybe == maybe);
    let stats: Vec<_> = stats.map(Worn::change).collect();
    (!stats.is_empty()).then(|| Buff {
        from: Some(member.name.clone()),
        to: member.name.clone(),
        ability: Ability::numbered(always.ability),
        only: maybe.then(|| "enemy".to_owned()),
        stats,
        ..Buff::default()
    })
}

fn near(sheet: &Sheet, member: &Member) -> Option<Buff> {
    let weapon = &sheet.weapon;
    let rule = RULES.near.iter().find(|rule| rule.weapon == weapon.key)?;
    let level = (weapon.refinement as usize).checked_sub(1)?;
    Some(Buff {
        from: Some(member.name.clone()),
        to: member.name.clone(),
        ability: Ability::numbered(rule.ability.hash()),
        stats: vec![Change {
            stat: "damage".to_owned(),
            value: Some(*rule.values.get(level)?),
            attacks: Vec::new(),
            elements: Vec::new(),
            reactions: Vec::new(),
            formula: None,
            reach: None,
        }],
        ..Buff::default()
    })
}

/// What Nightsoul's Blessing changes.
fn add_blessed(all: &mut Vec<(i64, Buff)>, file: &File, sheets: &HashMap<&str, Sheet>) {
    let brighter = all.iter().filter_map(|(t, buff)| {
        let rules = &mut RULES.brighter.iter();
        let rule = rules.find(|r| r.ability.is(&buff.ability))?;
        let mut added = brighter(buff, rule.more);
        // Newer files tell it from its start.
        let same = |(_, other): &&(i64, Buff)| {
            other.to == buff.to && other.ability.hash() == buff.ability.hash()
        };
        let others = || all.iter().filter(same);
        let is_told = others().any(|(_, other)| is_same(buff, &brighter(other, rule.more)));
        let told = others().filter(|(at, other)| at >= t && is_same(other, &added));
        added.until = told
            .map(|(at, _)| Some(*at))
            .chain([added.until])
            .flatten()
            .min();
        (is_blessed(&buff.to, sheets) && !is_told).then_some((*t, added))
    });
    let brighter: Vec<_> = brighter.collect();
    all.extend(brighter);
    for (_, buff) in all.iter_mut() {
        let rules = RULES.blessed.iter().filter(|rule| {
            let ability = rule.ability.as_ref();
            ability.is_some_and(|ability| ability.is(&buff.ability))
        });
        let bases: Vec<_> = rules.flat_map(|rule| &rule.stats).collect();
        for change in &mut buff.stats {
            let is_base = |base: &&&Change| {
                base.stat.strip_prefix("base_") == Some(&change.stat) && base.value == change.value
            };
            if let Some(base) = bases.iter().find(is_base) {
                change.stat.clone_from(&base.stat);
            }
        }
    }
    for member in &file.team {
        if is_blessed(&member.name, sheets) {
            let sheet = sheets.get(member.name.as_str());
            let found = sheet.into_iter().flat_map(|sheet| blessed(sheet, member));
            let found: Vec<_> = found.flat_map(|buff| untold(all, &buff)).collect();
            all.extend(found);
        }
    }
}

/// The times when the file does not tell a buff by itself.
fn untold(all: &[(i64, Buff)], buff: &Buff) -> Vec<(i64, Buff)> {
    let told = all.iter().filter(|(_, other)| {
        let same = other.to == buff.to && other.ability.hash() == buff.ability.hash();
        buff.ability.hash().is_some() && same && is_same(other, buff)
    });
    let mut told: Vec<_> = told.map(|(t, other)| (*t, other.until)).collect();
    told.sort_unstable();
    let mut free = vec![];
    let mut from = Some(ALWAYS);
    for (t, until) in told {
        let Some(start) = from else { break };
        if t > start {
            let until = Some(t);
            free.push((
                start,
                Buff {
                    until,
                    ..buff.clone()
                },
            ));
        }
        from = until.map(|until| until.max(start));
    }
    free.extend(from.map(|start| (start, buff.clone())));
    free
}

fn is_blessed(name: &str, sheets: &HashMap<&str, Sheet>) -> bool {
    let sheet = sheets.get(name);
    sheet.is_some_and(|sheet| RULES.nightsoul.contains(&sheet.character.key))
}

fn blessed(sheet: &Sheet, member: &Member) -> Vec<Buff> {
    let rules = RULES.blessed.iter().filter(|rule| {
        let wears = rule.set.as_ref().is_some_and(|set| sheet.wears(set, 2));
        let has = sheet.character.constellation >= rule.constellation;
        wears || (rule.of == sheet.character.key && has)
    });
    let found = rules.map(|rule| Buff {
        from: Some(member.name.clone()),
        to: member.name.clone(),
        ability: rule
            .ability
            .as_ref()
            .map_or_else(Ability::default, |a| Ability::numbered(a.hash())),
        on_field: rule.on_field.then_some(true),
        blessed: true,
        stats: rule.stats.clone(),
        ..Buff::default()
    });
    found.collect()
}

/// From each press until the end of what it summons, or the next press.
fn exposed<'a>(
    file: &'a File,
    sheets: &'a HashMap<&str, Sheet>,
    told: &[(i64, Buff)],
) -> impl Iterator<Item = (i64, Buff)> + 'a {
    let moon = cast::moonsign(file);
    let known = |rule: &Exposed| told.iter().any(|(_, buff)| rule.ability.is(&buff.ability));
    let rules: Vec<_> = RULES.exposed.iter().filter(|rule| !known(rule)).collect();
    rules.into_iter().flat_map(move |rule| {
        let giver = file.team.iter().find(|m| m.key.as_ref() == Some(&rule.of));
        let giver = giver.filter(|giver| {
            let sheet = sheets.get(giver.name.as_str());
            sheet.is_some_and(|sheet| sheet.character.ascension >= rule.ascension)
        });
        let presses = file
            .events
            .iter()
            .filter_map(move |event| match &event.what {
                What::Press { by, action, .. }
                    if Some(by) == giver.map(|giver| &giver.name)
                        && rule.presses.contains(action) =>
                {
                    Some(event.t)
                }
                _ => None,
            });
        let presses: Vec<_> = presses.collect();
        let next = presses.clone().into_iter().skip(1).chain([i64::MAX]);
        let value = rule.values.get(usize::from(moon > 1)).copied();
        presses.into_iter().zip(next).flat_map(move |(t, next)| {
            file.enemies.iter().map(move |enemy| {
                let buff = Buff {
                    from: giver.map(|giver| giver.name.clone()),
                    to: enemy.name.clone(),
                    ability: Ability::numbered(rule.ability.hash()),
                    until: Some(next.min(t + rule.lasts)),
                    stats: vec![Change {
                        stat: rule.stat.clone(),
                        value,
                        ..Change::default()
                    }],
                    ..Buff::default()
                };
                (t, buff)
            })
        })
    })
}

fn is_same(told: &Buff, known: &Buff) -> bool {
    let same = |(a, b): (&Change, &Change)| {
        let values = a.value.zip(b.value);
        a.stat == b.stat && values.is_some_and(|(a, b)| (a - b).abs() < 1e-3)
    };
    told.stats.len() == known.stats.len() && told.stats.iter().zip(&known.stats).all(same)
}

fn brighter(buff: &Buff, more: f64) -> Buff {
    let mut added = buff.clone();
    added.ability = Ability::default();
    added.blessed = true;
    for change in &mut added.stats {
        change.value = change.value.map(|value| value * more);
    }
    added
}

fn away(sheet: &Sheet, member: &Member, told: &[(i64, Buff)]) -> Vec<Buff> {
    let Some(rule) = RULES.away.iter().find(|rule| sheet.wears(&rule.set, 4)) else {
        return Vec::new();
    };
    let same = |buff: &&(i64, Buff)| buff.1.to == member.name && rule.ability.is(&buff.1.ability);
    let first = told.iter().filter(same).map(|(t, _)| *t).min();
    let later = told
        .iter()
        .filter(same)
        .filter(|(t, _)| first.is_some_and(|first| t - first <= AT_ONCE));
    let whole = Buff {
        from: Some(member.name.clone()),
        to: member.name.clone(),
        ability: Ability::numbered(rule.ability.hash()),
        until: first,
        on_field: Some(false),
        kept: rule.kept,
        ..Buff::default()
    };
    let mut found: Vec<_> = later
        .map(|(_, buff)| Buff {
            stats: buff.stats.clone(),
            ..whole.clone()
        })
        .collect();
    if found.is_empty() {
        let mut stats = rule.stats.clone();
        if !told.iter().any(|(_, b)| rule.seen_with.is(&b.ability)) {
            stats.iter_mut().for_each(|change| change.value = None);
        }
        found.push(Buff { stats, ..whole });
    }
    found
}

fn said(all: &[(i64, Buff)], rule: &Unsaid) -> bool {
    let mut same = all
        .iter()
        .filter(|(_, buff)| rule.ability.is(&buff.ability));
    let about = |change: &Change| {
        change.stat == rule.stat && (!rule.values.is_empty() || change.reactions == rule.reactions)
    };
    same.any(|(_, buff)| buff.stats.iter().any(about))
}

fn add_unsaid(buff: &mut Buff, from: Option<&Sheet>, rule: &Unsaid) {
    // Beside the amount for the other attacks.
    let has = || buff.stats.iter().any(|change| change.stat == rule.stat);
    if rule.ability.is(&buff.ability) && (!rule.values.is_empty() || has()) {
        let level = from.and_then(|from| (from.weapon.refinement as usize).checked_sub(1));
        buff.stats.push(Change {
            stat: rule.stat.clone(),
            value: level.and_then(|level| rule.values.get(level).copied()),
            attacks: Vec::new(),
            elements: Vec::new(),
            reactions: rule.reactions.clone(),
            formula: None,
            reach: None,
        });
    }
}

/// Fills what the giver keeps of an effect shared by the team, told for the others only.
fn share(
    all: &mut Vec<(i64, Buff)>,
    file: &File,
    tables: &Tables,
    sheets: &HashMap<&str, Sheet>,
    rule: &Shared,
) {
    let giver = file.team.iter().find(|m| m.key.as_ref() == Some(&rule.of));
    let Some(giver) = giver.filter(|giver| {
        let sheet = sheets.get(giver.name.as_str());
        file.team.len() == 4 && sheet.is_some_and(|s| s.character.constellation < rule.before)
    }) else {
        return;
    };
    let Some(sealed) = sealed(all, &giver.name, rule) else {
        return;
    };
    let brings = |member: &Member| {
        let element = element_of(member, tables);
        rule.elements.is_empty() || element.is_some_and(|e| rule.elements.contains(e))
    };
    let own = if brings(giver) { rule.each } else { 0.0 };
    let whole = file.team.iter().filter(|m| brings(m)).count() as f64 * rule.each;
    let (kept, others): (Vec<_>, Vec<_>) =
        std::mem::take(all).into_iter().partition(|(_, buff)| {
            let untold = |change: &Change| change.stat == rule.stat && change.value.is_none();
            !(buff.to == giver.name
                && rule.ability.is(&buff.ability)
                && buff.stats.iter().any(untold))
        });
    *all = kept;
    for (from, buff) in others {
        let until = buff.until.unwrap_or(i64::MAX);
        let inside = sealed.iter().flat_map(|(start, end)| [*start, *end]);
        let mut cuts: Vec<_> = inside.filter(|t| (from + 1..until).contains(t)).collect();
        cuts.insert(0, from);
        cuts.push(until);
        for pair in cuts.windows(2) {
            let mut part = buff.clone();
            let alone = sealed.iter().any(|s| (s.0..s.1).contains(&pair[0]));
            part.until = Some(pair[1]);
            for change in part.stats.iter_mut().filter(|c| c.stat == rule.stat) {
                change.value = Some(if alone { whole } else { own });
            }
            all.push((pair[0], part));
        }
    }
}

/// When the giver alone has it all. The amounts of the others rise one after the other just
/// before, and fall just after. `None` for what was not seen yet.
fn sealed(all: &[(i64, Buff)], giver: &str, rule: &Shared) -> Option<Vec<(i64, i64)>> {
    let mut groups: Vec<(i64, f64, f64)> = Vec::new();
    for (t, buff) in all {
        if buff.to == giver
            || buff.from.as_deref() != Some(giver)
            || !rule.told_by.is(&buff.ability)
        {
            continue;
        }
        let amount = buff.stats.first()?.value?;
        // Lasting, it is the giver who is away, with the usual amount.
        if amount <= rule.usual || buff.until.is_none_or(|until| until - t > AT_ONCE) {
            continue;
        }
        match groups.last_mut().filter(|(last, ..)| t - *last <= AT_ONCE) {
            Some(group) => (group.0, group.2) = (*t, amount),
            None => groups.push((*t, amount, amount)),
        }
    }
    let mut found = Vec::new();
    let mut start = None;
    for (t, first, last) in groups {
        if last > first && start.is_none() {
            start = Some(t);
        } else if last < first {
            found.push((start.take().unwrap_or(i64::MIN), t));
        } else {
            return None;
        }
    }
    found.extend(start.map(|start| (start, i64::MAX)));
    Some(found)
}
