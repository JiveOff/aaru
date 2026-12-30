//! Fights played again from a capture.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader};

use aaru_core::account::gear;
use aaru_core::combat::buffs::Buff;
use aaru_core::combat::{Combat, Count, Hit, Kind, Source};
use aaru_core::export::{fight_file, gcsim};
use aaru_core::lang::Lang;
use aaru_core::names::Names;
use aaru_core::protocol;
use anyhow::{Context, Result};
use base64::prelude::*;

use super::Line;

fn replay(path: &str) -> Result<Combat> {
    let mut combat = Combat::default();
    for line in BufReader::new(File::open(path)?).lines() {
        if let Ok(Line::Command {
            time,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        {
            combat.command(
                time.timestamp_millis(),
                command_id,
                &BASE64_STANDARD.decode(data)?,
            );
        }
    }
    Ok(combat)
}

pub(super) fn export(path: &str, number: &str) -> Result<()> {
    protocol::load_project()?;
    let combat = replay(path)?;
    let index = number.parse::<usize>()?.checked_sub(1);
    let fight = index.and_then(|i| combat.fights.get(i));
    let fight = fight.with_context(|| format!("{} fights", combat.fights.len()))?;
    let names = Names::load(Lang::English)?;
    let text = fight_file::export(fight, &names, false)?;
    print!("{}", text.context("no hit on an enemy")?);
    Ok(())
}

pub(super) fn fights(path: &str) -> Result<()> {
    protocol::load_project()?;
    let combat = replay(path)?;
    for id in &combat.team {
        println!("team: {id} {:?}", combat.kind(*id));
    }
    for fight in &combat.fights {
        println!(
            "\n== {} hits, {:.0} damage in {:.1} s = {:.0}/s, {:.0} taken",
            fight.hits.len(),
            fight.total(),
            fight.seconds(),
            fight.dps(),
            fight.total_taken()
        );
        if let Some(timer) = fight.timer {
            let tally = fight.tally(Count {
                timer: true,
                ..Count::default()
            });
            println!(
                "   on the stage's timer: {:.0} damage in {:.3} s = {:.0}/s, stopped: {}",
                tally.total(),
                tally.seconds(),
                tally.dps(),
                timer.stop.is_some()
            );
        }
        for share in fight.shares() {
            println!("   {share:?}");
        }
        println!("   reactions: {:?}", fight.reaction_counts());
        println!("   self-inflicted: {:.0}", fight.total_self_inflicted());
        println!(
            "   absorbed by shields: {:.0} in {} hits",
            fight.total_absorbed(),
            fight.absorbed.len()
        );
        let mut boosts: HashMap<_, usize> = HashMap::new();
        for reaction in fight
            .hits
            .iter()
            .chain(&fight.absorbed)
            .filter_map(|h| h.boost)
        {
            *boosts.entry(reaction).or_default() += 1;
        }
        println!("   hits raised by a reaction: {boosts:?}");
        println!("   HP and energy: {} changes", fight.vitals.len());
        for h in &fight.hits {
            println!(
                "   {:?} {}{} -> {}: {:.0}{} {:?} {:?}",
                h.source,
                h.attacker,
                if h.indirect { " (indirect)" } else { "" },
                h.target,
                h.damage,
                if h.crit { " crit" } else { "" },
                h.element,
                h.origin
            );
        }
        for id in fight.targets() {
            println!("   target {id}: {:?}", fight.enemies.get(&id));
        }
    }
    Ok(())
}

pub(super) fn walks(path: &str) -> Result<()> {
    protocol::load_project()?;
    let combat = replay(path)?;
    let names = Names::load(Lang::English)?;
    for fight in combat.fights.iter().filter(|f| !f.casts.is_empty()) {
        println!("\n== {}", gcsim::notation(fight, &names, true));
        let casts = fight.casts.iter();
        let casts = casts.map(|c| (c.at, c.avatar, format!("{:?}", c.kind)));
        let motions = fight.motions.iter();
        let motions = motions.map(|m| (m.at, m.avatar, format!("    {:?}", m.gait)));
        let mut lines: Vec<_> = casts.chain(motions).collect();
        lines.sort_by_key(|(at, ..)| *at);
        let start = lines.first().map_or(0, |(at, ..)| *at);
        for (at, avatar, what) in lines {
            println!("{:>7} {avatar} {what}", at - start);
        }
    }
    Ok(())
}

/// The enemies that change their own resistances, when they do so, and how much the same hits
/// deal at each value: compare with the formula of the game.
pub(super) fn resists(path: &str) -> Result<()> {
    protocol::load_project()?;
    let mut combat = Combat::default();
    for line in BufReader::new(File::open(path)?).lines() {
        if let Ok(Line::Command {
            time,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        {
            let at = time.timestamp_millis();
            combat.command(at, command_id, &BASE64_STANDARD.decode(data)?);
        }
    }
    let names = Names::load(Lang::English)?;
    // What the game multiplies damage by.
    let passes = |resist: f32| match resist {
        r if r < 0.0 => 1.0 - r / 2.0,
        r if r < 0.75 => 1.0 - r,
        r => 1.0 / (4.0 * r + 1.0),
    };
    for fight in &combat.fights {
        let Some(start) = fight.started() else {
            continue;
        };
        let seconds = |at: i64| (at - start) as f64 / 1000.0;
        for (id, enemy) in &fight.enemies {
            let Kind::Monster(monster) = enemy.kind else {
                continue;
            };
            let own = |b: &&Buff| b.target == *id && matches!(b.source, Source::Monster(_));
            let own: Vec<&Buff> = fight.buffs.iter().filter(own).collect();
            if own.is_empty() {
                continue;
            }
            println!(
                "\n{} ({monster}), {:?}",
                names.monster(monster),
                enemy.resists
            );
            for buff in own {
                let end = buff.end.map(seconds);
                let (at, name) = (seconds(buff.at), buff.ability());
                println!("  {at:.2} to {end:?}: {name:?} {:?}", buff.stats);
            }
            let mut same: BTreeMap<String, Vec<(f32, f32)>> = BTreeMap::new();
            for hit in fight.hits.iter().filter(|h| h.target == *id) {
                let place = gear::RESISTS.iter().position(|e| *e == hit.element);
                let resist = fight.resists(*id, hit.at).zip(place).map(|(all, i)| all[i]);
                if let Some(resist) = resist {
                    let what = (hit.source, hit.ability, hit.gadget, hit.element, hit.crit);
                    let what = format!("{what:?} {:?}", hit.boost);
                    same.entry(what).or_default().push((resist, hit.damage));
                }
            }
            for (what, mut hits) in same {
                hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                let groups: Vec<&[(f32, f32)]> = hits.chunk_by(|a, b| a.0 == b.0).collect();
                if groups.len() < 2 {
                    continue;
                }
                println!("  {what}");
                for group in groups {
                    let (resist, median) = group[group.len() / 2];
                    let raw = median / passes(resist);
                    let n = group.len();
                    println!(
                        "    RES {resist:.3}: {n} hits, median {median:.0}, without RES {raw:.0}"
                    );
                }
            }
        }
    }
    Ok(())
}

/// Amounts are compared for effects whose caster is not the target: only then do the
/// packets give them.
#[expect(clippy::too_many_lines, reason = "older than the limit")]
pub(super) fn buffs(path: &str) -> Result<()> {
    protocol::load_project()?;
    let mut combat = Combat::default();
    combat.compared = Some(Vec::new());
    for line in BufReader::new(File::open(path)?).lines() {
        if let Ok(Line::Command {
            time,
            command_id,
            data,
            ..
        }) = serde_json::from_str(&line?)
        {
            let at = time.timestamp_millis();
            combat.command(at, command_id, &BASE64_STANDARD.decode(data)?);
        }
    }
    let names = Names::load(Lang::English)?;
    let who = |source: Source| match source {
        Source::Avatar { avatar, .. } => names.avatar(avatar),
        Source::Monster(monster) => format!("enemy {monster}"),
        _ => "-".to_owned(),
    };
    for fight in &combat.fights {
        let Some(start) = fight.started() else {
            continue;
        };
        let team: Vec<String> = fight.team.iter().map(|a| names.avatar(*a)).collect();
        println!("\n== {} for {:.1} s", team.join(", "), fight.seconds());
        let seconds = |at: i64| (at - start) as f64 / 1000.0;
        for buff in &fight.buffs {
            // What the fight kept: the game gives the same numbers again later.
            let own = fight.own.get(&buff.target).copied().map(Kind::Avatar);
            let enemy = || fight.enemies.get(&buff.target).map(|e| e.kind);
            let target = match own.or_else(enemy) {
                Some(Kind::Avatar(avatar)) => names.avatar(avatar),
                Some(Kind::Monster(monster)) => format!("enemy {monster}"),
                _ => "?".to_owned(),
            };
            let stats = buff.stats.iter().map(|(stat, value)| match value {
                Some(value) => format!("{} {value}", stat.key()),
                None => format!("{} ?", stat.key()),
            });
            println!(
                "{:8.2} {:>8} {} -> {target}: {} ({:?}, {:?}/{}) {}",
                seconds(buff.at),
                buff.end
                    .map_or("-".to_owned(), |end| format!("{:.2}", seconds(end))),
                who(buff.source),
                buff.name(Lang::English).unwrap_or("?"),
                buff.origin(),
                buff.effect,
                buff.step,
                stats.collect::<Vec<_>>().join(", ")
            );
            if let Some(bonus) = buff.bonus {
                let used_up = fight.used_up(buff).map(seconds);
                println!("{:18}{bonus:?}, used up at {used_up:?}", "");
                // Which attacks used it, or not.
                let mut attacks: BTreeMap<String, [u32; 2]> = BTreeMap::new();
                let during = |h: &&Hit| h.owner == buff.target && buff.is_active(h.at);
                for hit in fight.hits.iter().filter(during) {
                    let what = (hit.ability, hit.gadget, hit.origin, hit.element);
                    let [given, _] = fight.hit_buffs(hit);
                    let mut given = given.iter().flat_map(|line| &line.stats);
                    let has = given.any(|(stat, _)| buff.stats.iter().any(|(s, _)| s == stat));
                    attacks.entry(format!("{what:?}")).or_default()[usize::from(!has)] += 1;
                }
                for (what, [with, without]) in attacks {
                    println!("{:20}{what}: {with} with, {without} without", "");
                }
            }
        }
        let buffed = fight
            .hits
            .iter()
            .filter(|h| fight.hit_buffs(h).iter().any(|lines| !lines.is_empty()));
        println!(
            "{} hits of {} with a buff",
            buffed.count(),
            fight.hits.len()
        );
    }
    let compared = combat.compared.unwrap_or_default();
    let [mut same, mut unknown] = [0, 0];
    let mut wrong: HashMap<String, u32> = HashMap::new();
    for (effect, step, told, computed) in &compared {
        let close = |stat, value: f32| {
            let mut told = told.iter().filter(|(s, _)| *s == stat);
            told.any(|(_, told)| told.is_some_and(|t| (t - value).abs() <= 0.001 * t.abs()))
        };
        if computed.iter().any(|(_, value)| value.is_none()) {
            unknown += 1;
        } else if told.len() == computed.len()
            && computed
                .iter()
                .all(|(s, v)| v.is_some_and(|v| close(*s, v)))
        {
            same += 1;
        } else {
            let what = format!("{effect}/{step}: {told:?}, not {computed:?}");
            *wrong.entry(what).or_default() += 1;
        }
    }
    let all = compared.len();
    println!("\nof {all} amounts, {same} are right and {unknown} could not be worked out");
    for (what, count) in wrong {
        println!("{count} x {what}");
    }
    Ok(())
}
