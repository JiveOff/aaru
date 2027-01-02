//! The buffs of a fight, as they are shown: in lines, or behind a hit.

use super::stat::Stat;
use super::{BLINK_MS, Buff, Only, Stacks, Stats};
use crate::account::gear;
use crate::combat::origins::hash;
use crate::combat::reactions::Reaction;
use crate::combat::{EntityId, Fight, Hit};

/// The hit that uses up a bonus is told up to 93 ms after the end of that bonus.
const LAST_HIT_MS: i64 = 150;

/// What one talent, weapon or set of a character gives to a target: all its steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Line<'a> {
    pub buff: &'a Buff,
    pub stats: Stats,
    /// It was lower at times, as with Furina's burst.
    pub varies: bool,
    /// Only counts while its holder is on the field, or off it.
    pub on_field: Option<bool>,
    /// How many hits it is for, if that is limited.
    pub hits: Option<u32>,
    /// The most stacks of its field.
    pub level: Option<u32>,
    /// Only counts on enemies with Cryo or Frozen on them.
    pub on_cryo: bool,
    /// Not told behind a hit.
    pub only: Option<Only>,
    /// Start and end, in order and apart from each other. With `on_cryo`, the hits that got
    /// it: start and end are often the same.
    pub spans: Vec<(i64, i64)>,
}

impl Line<'_> {
    /// It only lowers stats: a debuff when it is on a character.
    pub fn lowers(&self) -> bool {
        let lower = |(_, value): &(Stat, Option<f32>)| value.is_some_and(|value| value < 0.0);
        self.stats.iter().all(lower)
    }
}

impl Fight {
    /// Everything put on `target`, from the opening up to `end`: first what others gave,
    /// then its own. Amounts are the highest reached.
    pub fn buff_lines(&self, target: EntityId, end: i64) -> Vec<Line<'_>> {
        let start = self.opening().unwrap_or_default();
        let on = self.buffs.iter().filter(|b| b.target == target);
        let on = on.filter(|b| b.at < end && b.end.is_none_or(|end| end > start));
        let mut lines = group(on, |b| {
            let over = b.end.map_or(end, |over| over.min(end));
            let over = self.used_up(b).map_or(over, |used| used.min(over));
            self.presence(b, b.at.max(start), over)
        });
        // It may never have been on the field, or off it, when it had to, or on Cryo.
        lines.retain(|line| !line.spans.is_empty());
        lines
    }

    /// The parts of this time when a buff counts, for one that needs its holder to be on
    /// the field or off it, or Cryo on the enemy.
    fn presence(&self, buff: &Buff, start: i64, end: i64) -> Vec<(i64, i64)> {
        if buff.bonus.is_some_and(|b| b.on_cryo) {
            let hits = self.hits.iter().chain(&self.absorbed);
            let hits = hits.filter(|h| (start..=end).contains(&h.at) && self.gives(buff, h));
            return hits.map(|h| (h.at, h.at)).collect();
        }
        let Some(wanted) = buff.bonus.and_then(|b| b.on_field) else {
            return vec![(start, end)];
        };
        let next = self.field.iter().skip(1).map(|(at, _)| *at);
        let turns = self.field.iter().zip(next.chain([i64::MAX]));
        let turns = turns.filter(|((_, active), _)| (*active == buff.target) == wanted);
        let turns = turns.map(|((from, _), to)| (start.max(*from), end.min(to)));
        turns.filter(|(from, to)| from < to).collect()
    }

    /// An enemy's resistances at that time, in `gear::RESISTS` order: what the server told
    /// when it appeared, then what every effect on it changes. Those with an amount we do
    /// not know are left out.
    pub fn resists(&self, enemy: EntityId, at: i64) -> Option<[f32; 8]> {
        let mut values = self.enemies.get(&enemy)?.resists?;
        let active = self.buffs.iter();
        let active = active.filter(|b| b.target == enemy && b.is_active(at));
        for (stat, value) in active.flat_map(|b| &b.stats) {
            let element = gear::RESISTS.iter().position(|e| match stat {
                Stat::ElementResist(element) => element == e,
                _ => false,
            });
            if let Some(element) = element {
                values[element] += value.unwrap_or_default();
            }
        }
        Some(values)
    }

    /// What was changing the attacker's stats, then the enemy's, when a hit landed. The
    /// game sometimes keeps the stats of the moment when the attack was made: the packets
    /// do not tell.
    pub fn hit_buffs(&self, hit: &Hit) -> [Vec<Line<'_>>; 2] {
        let on = |target, matters: fn(Stat) -> bool| {
            let active = self.buffs.iter();
            let active = active.filter(|b| match b.bonus {
                Some(_) => b.target == target && self.gives(b, hit),
                None => b.target == target && b.is_active(hit.at),
            });
            let mut lines = group(active, |b| vec![(b.at, b.end.unwrap_or(i64::MAX))]);
            for line in &mut lines {
                // For some attacks, the kind of the hit is already known.
                let sure = line.only == Some(Only::SomeAttacks);
                line.stats
                    .retain(|(stat, _)| matters(*stat) && (sure || stat.concerns(hit)));
                // This hit is one of them.
                line.only = None;
            }
            lines.retain(|line| !line.stats.is_empty());
            lines
        };
        [
            on(hit.owner, |stat| !stat.is_resist()),
            on(hit.target, Stat::protects),
        ]
    }

    /// Whether a bonus was for this hit: the right kind, and hits left.
    pub fn gives(&self, buff: &Buff, hit: &Hit) -> bool {
        if !self.reaches(buff, hit) {
            return false;
        }
        let Some(stacks) = buff.stacks() else {
            return true;
        };
        let takers = self.takers(buff, stacks);
        takers.map_or(only_for_reactions(buff), |t| t.contains(&hit))
    }

    fn reaches(&self, buff: &Buff, hit: &Hit) -> bool {
        let on_field = buff.bonus.and_then(|b| b.on_field);
        buff.target == hit.owner
            && (hit.on_cryo || !buff.bonus.is_some_and(|b| b.on_cryo))
            && (buff.is_active(hit.at) || self.took_the_last(buff, hit))
            && self.is_for(buff, hit)
            && on_field.is_none_or(|wanted| {
                let known = self.field.partition_point(|(at, _)| *at <= hit.at);
                let active = known.checked_sub(1).map(|last| self.field[last].1);
                active.is_some_and(|active| (active == hit.owner) == wanted)
            })
    }

    fn is_for(&self, buff: &Buff, hit: &Hit) -> bool {
        let Some(only) = buff.bonus.and_then(|b| b.only) else {
            return buff.stats.iter().any(|(stat, _)| stat.concerns(hit));
        };
        let Some(given) = buff.known().and_then(|step| step.given(only)) else {
            return false;
        };
        let concerns = || buff.stats.iter().any(|(stat, _)| stat.concerns(hit));
        match only {
            Only::Against => {
                let under = |(name, steps): &(String, Vec<u64>)| {
                    let effect = Some(hash(name));
                    let on = self.buffs.iter().filter(|b| b.target == hit.target);
                    let mut on = on.filter(|b| b.effect == effect && steps.contains(&b.step));
                    on.any(|b| b.is_active(hit.at))
                };
                concerns() && given.against.as_ref().is_some_and(under)
            }
            Only::Boosted => {
                let reaction = hit.boost.and_then(Reaction::key);
                concerns() && reaction.is_some() && reaction == given.boosted.as_deref()
            }
            Only::SomeAttacks => given.made(hit),
            // Its state at that time is not followed.
            Only::Enemy => false,
        }
    }

    /// The game can take a limited bonus off just before it tells the hit that used it up.
    /// If the bonus was given again in between, the hit is for the new one.
    fn took_the_last(&self, buff: &Buff, hit: &Hit) -> bool {
        let since = hit.at - LAST_HIT_MS;
        buff.stacks().is_some()
            && buff.end.is_some_and(|end| (since..=hit.at).contains(&end))
            && !self.buffs.iter().any(|b| {
                (b.target, b.effect, b.step) == (buff.target, buff.effect, buff.step)
                    && b.at > buff.at
                    && b.is_active(hit.at)
            })
    }

    /// For some bonuses, the packets tell what is left after each hit: how many it had at first.
    /// They end when the game says so.
    fn counts_down(&self, buff: &Buff, stacks: Stacks) -> Option<u32> {
        let mut most = stacks.count?;
        let mut since = stacks.since;
        for before in self.buffs.iter().rev() {
            let same = (before.source, before.effect, before.step)
                == (buff.source, buff.effect, buff.step);
            let goes_on = before
                .end
                .is_some_and(|end| (since - end).abs() <= BLINK_MS);
            if let Some(earlier) = before.stacks().filter(|_| same && goes_on)
                && let Some(count) = earlier.count.filter(|count| *count >= most)
                && before.at < since
            {
                (most, since) = (count, earlier.since.min(before.at));
            }
        }
        (Some(most) != stacks.count).then_some(most)
    }

    /// The hits a limited bonus was for, in order. `None` if their number is not known.
    fn takers<'a>(&'a self, buff: &Buff, stacks: Stacks) -> Option<Vec<&'a Hit>> {
        // Nor which hits are the damage of a reaction, or meet an enemy in the right state.
        if only_for_reactions(buff) || buff.bonus.is_some_and(|b| b.only == Some(Only::Enemy)) {
            return None;
        }
        // Illuga's has an amount for attacks and one for Lunar-Crystallize, from the same count:
        // only attacks take from it, Zibai's Lunar ones too, but not the reaction's own damage.
        let attacks = |h: &Hit| {
            let mut stats = buff.stats.iter().map(|(stat, _)| *stat);
            !stats.clone().any(for_reactions)
                || stats.any(|stat| !for_reactions(stat) && stat.concerns(h))
        };
        // Shared by the team, or put back on the same character before the end.
        let given = self.buffs.iter().filter(|b| {
            (b.source, b.effect, b.step) == (buff.source, buff.effect, buff.step)
                && b.stacks().is_some_and(|other| other.same(stacks))
                && (stacks.shared || b.target == buff.target)
        });
        let given: Vec<&Buff> = given.collect();
        let first = given.iter().filter_map(|b| b.stacks()).map(|s| s.since);
        let first = first.min().unwrap_or(stacks.since);
        let ends = given.iter().map(|b| b.end.unwrap_or(i64::MAX));
        let last = ends.max().unwrap_or(i64::MAX).saturating_add(LAST_HIT_MS);
        let during = |hits: &'a [Hit]| {
            let from = hits.partition_point(|h| h.at < first);
            let to = hits.partition_point(|h| h.at <= last);
            &hits[from..to.max(from)]
        };
        let hits = during(&self.hits);
        // A shield that takes only a part of a hit leaves the rest in the other list.
        let whole = during(&self.absorbed).iter().filter(|h| {
            let from = hits.partition_point(|other| other.at < h.at);
            let mut others = hits[from..].iter().take_while(|other| other.at == h.at);
            !others.any(|other| (other.attacker, other.target) == (h.attacker, h.target))
        });
        let hits = hits.iter().chain(whole);
        let mut takers: Vec<&Hit> = hits
            .filter(|h| attacks(h) && given.iter().any(|b| self.reaches(b, h)))
            .collect();
        takers.sort_by_key(|h| h.at);
        if self.counts_down(buff, stacks).is_none() {
            takers.truncate(stacks.count? as usize);
        }
        Some(takers)
    }

    /// Share of the hits of a limited bonus that are left.
    pub(crate) fn hits_left(&self, buff: &Buff) -> Option<f32> {
        let stacks = buff.stacks()?;
        if let Some(most) = self.counts_down(buff, stacks) {
            return Some(stacks.count? as f32 / most as f32);
        }
        let used = self.takers(buff, stacks)?.len() as f32;
        Some(1. - used / stacks.count? as f32)
    }

    pub fn used_up(&self, buff: &Buff) -> Option<i64> {
        let stacks = buff.stacks()?;
        if self.counts_down(buff, stacks).is_some() {
            return None;
        }
        let takers = self.takers(buff, stacks)?;
        let last = takers
            .last()
            .filter(|_| Some(takers.len() as u32) == stacks.count);
        last.map(|h| h.at)
    }
}

fn for_reactions(stat: Stat) -> bool {
    stat.parts().1.reactions().next().is_some()
}

fn only_for_reactions(buff: &Buff) -> bool {
    !buff.stats.is_empty() && buff.stats.iter().all(|(stat, _)| for_reactions(*stat))
}

/// `spans` tells when each one counts.
fn group<'a>(
    buffs: impl Iterator<Item = &'a Buff>,
    spans: impl Fn(&Buff) -> Vec<(i64, i64)>,
) -> Vec<Line<'a>> {
    let mut lines: Vec<Vec<&Buff>> = Vec::new();
    for buff in buffs {
        let key = |b: &Buff| {
            (
                b.family(),
                b.on_field(),
                b.bonus.and_then(|bonus| bonus.only),
            )
        };
        match lines.iter_mut().find(|line| key(line[0]) == key(buff)) {
            Some(line) => line.push(buff),
            None => lines.push(vec![buff]),
        }
    }
    let own = |line: &Vec<&Buff>| line[0].source.entity() == Some(line[0].target);
    lines.sort_by_key(|line| (own(line), line[0].at));
    let lines = lines.into_iter().map(|buffs| {
        let mut parts: Vec<(i64, i64)> = buffs.iter().flat_map(|b| spans(b)).collect();
        parts.sort_unstable();
        let mut spans: Vec<(i64, i64)> = Vec::new();
        for (at, end) in parts {
            match spans.last_mut() {
                Some(last) if at - last.1 <= BLINK_MS => last.1 = last.1.max(end),
                _ => spans.push((at, end)),
            }
        }
        let mut stats = Stats::new();
        let mut moments: Vec<(i64, Stats)> = Vec::new();
        for buff in &buffs {
            let together = buffs.iter().filter(|b| b.is_active(buff.at));
            let now = sum(together.flat_map(|b| &b.stats));
            for (stat, value) in &now {
                match stats.iter_mut().find(|(known, _)| known == stat) {
                    Some((_, best)) => {
                        *best = [*best, *value]
                            .into_iter()
                            .flatten()
                            .max_by(|a, b| a.abs().total_cmp(&b.abs()));
                    }
                    None => stats.push((*stat, *value)),
                }
            }
            // The steps of one effect can come one after the other.
            if moments
                .last()
                .is_some_and(|(at, _)| buff.at - at <= BLINK_MS)
            {
                moments.pop();
            }
            moments.push((buff.at, now));
        }
        let varies = moments.iter().any(|(_, now)| {
            let lower = |(stat, best): &(Stat, Option<f32>)| {
                let now = now.iter().find(|(known, _)| known == stat);
                best.is_some_and(|best| {
                    let now = now.and_then(|(_, value)| *value).unwrap_or_default();
                    now.abs() < best.abs() * 0.999
                })
            };
            stats.iter().any(lower)
        });
        Line {
            buff: buffs[0],
            stats,
            varies,
            on_field: buffs[0].bonus.and_then(|b| b.on_field),
            hits: buffs.iter().filter_map(|b| b.stacks()?.count).max(),
            level: buffs.iter().filter_map(|b| b.bonus?.level).max(),
            on_cryo: buffs[0].bonus.is_some_and(|b| b.on_cryo),
            only: buffs[0].bonus.and_then(|b| b.only),
            spans,
        }
    });
    lines.collect()
}

/// Adds up the amounts of each stat. One that is not known makes the sum unknown.
pub fn sum<'a>(stats: impl Iterator<Item = &'a (Stat, Option<f32>)>) -> Stats {
    let mut total = Stats::new();
    for (stat, value) in stats {
        match total.iter_mut().find(|(known, _)| known == stat) {
            Some((_, sum)) => *sum = sum.zip(*value).map(|(a, b)| a + b),
            None => total.push((*stat, *value)),
        }
    }
    total
}
