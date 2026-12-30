//! The file that gcsim reads.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use serde::Deserialize;

use super::notation::notation;
use super::rotation::{ends_spin, landed, rotation, rotation_start, spins};
use crate::account::gear;
use crate::account::gear::Stat;
use crate::account::roster::{Character, Roster};
use crate::combat::{Element, Entity, Fight, Kind, Move};
use crate::names::Names;

/// Start of the bow ID range.
const BOW: u64 = 15;

const TRAVELERS: [(u64, &str); 2] = [(10000005, "aether"), (10000007, "lumine")];

pub(super) static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../../data/gcsim.json")).expect("data/gcsim.json")
});

/// Names gcsim accepts.
#[derive(Deserialize)]
pub(super) struct Known {
    pub(super) characters: HashSet<String>,
    weapons: HashSet<String>,
    sets: HashSet<String>,
}

/// What prevents a fight from being simulated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Fight recorded without its actions or characters.
    Incomplete,
    /// Characters and weapons gcsim does not know yet.
    Unknown(Vec<String>),
}

/// `names` must be in English: gcsim depends on it.
pub fn config(fight: &Fight, roster: &Roster, names: &Names) -> Result<String, Problem> {
    let fight = &*fight.played();
    let actions = rotation(fight);
    let first = actions.first().ok_or(Problem::Incomplete)?;
    let mut team = fight.team.clone();
    for action in &actions {
        if !team.contains(&action.avatar) {
            team.push(action.avatar);
        }
    }
    let characters: Option<Vec<&Character>> = team
        .iter()
        .map(|avatar| roster.character(*avatar))
        .collect();
    let characters = characters.ok_or(Problem::Incomplete)?;

    let mut unknown = Vec::new();
    for character in &characters {
        if !KNOWN.characters.contains(&character_key(character, names)) {
            unknown.push(names.avatar(character.avatar));
        }
        let weapon = roster.weapon(character).ok_or(Problem::Incomplete)?;
        if !KNOWN.weapons.contains(&key(&names.weapon(weapon.id))) {
            unknown.push(names.weapon(weapon.id));
        }
    }
    if !unknown.is_empty() {
        return Err(Problem::Unknown(unknown));
    }

    let seconds = fight.seconds() + opening(fight) as f64 / 1000.0;
    let mut out = format!(
        "# Aaru\n# In game: {:.0} DPS over {seconds:.1}s\n# {}\n\n\
         options swap_delay=12 iteration=1000 duration={seconds:.1} ignore_burst_energy=true;\n",
        fight.total() / seconds,
        notation(fight, names, true),
    );
    out.push_str(&target(fight, names));
    for character in &characters {
        out.push('\n');
        setup(&mut out, character, roster, names).ok_or(Problem::Incomplete)?;
    }
    let who = |avatar: u64| {
        let character = characters.iter().find(|c| c.avatar == avatar);
        character.map_or(String::new(), |c| character_key(c, names))
    };
    let _ = write!(
        out,
        "\nactive {};\n\n\
         # Waits until the moment each action was really used.\n\
         fn wait_until(t) {{\n  if f() < t {{\n    sleep(t - f());\n  }}\n  return 0;\n}}\n\n",
        who(first.avatar)
    );
    let start = rotation_start(fight, i64::MAX).unwrap_or_default();
    let mut spun = false;
    for (i, action) in actions.iter().enumerate() {
        let name = who(action.avatar);
        let at = frames(action.at);
        let bow = characters
            .iter()
            .find(|c| c.avatar == action.avatar)
            .and_then(|c| roster.weapon(c))
            .is_some_and(|w| w.id / 1000 == BOW);
        let button = match action.kind {
            Move::Normal(steps) => format!("attack:{steps}"),
            Move::Charged if bow => "aim".into(),
            Move::Charged if std::mem::take(&mut spun) => continue,
            Move::Charged => {
                let turns = spins(fight, start, &actions[i..]);
                spun = turns > 1 && ends_spin(&actions[i..]);
                let last = if spun { ", charge[final=1]" } else { "" };
                format!("charge{}{last}", ", charge".repeat(turns.max(1) - 1))
            }
            Move::Dash => "dash".into(),
            Move::Jump => "jump".into(),
            // It worked, whatever gcsim thinks of the cooldown: let it wait. Ready with
            // the cooldown running: another skill, in the stance that the first one opens.
            Move::Skill if action.held => "skill[hold=1]".into(),
            Move::Skill | Move::Burst => {
                let button = if action.kind == Move::Burst {
                    "burst"
                } else {
                    "skill"
                };
                let _ = writeln!(
                    out,
                    "wait_until({at}); if .{name}.{button}.ready || .{name}.{button}.cd < 60 {{ {name} {button}; }}"
                );
                continue;
            }
            Move::Plunge | Move::Press => {
                let _ = writeln!(out, "# {name} plunge, not simulated");
                continue;
            }
        };
        let _ = writeln!(out, "wait_until({at}); {name} {button};");
        if let Some(walk) = action.walk {
            // Also starts the string again: gcsim would go on with the next step.
            let _ = writeln!(out, "wait_until({}); {name} walk;", frames(walk));
        }
    }
    Ok(out)
}

fn setup(out: &mut String, c: &Character, roster: &Roster, names: &Names) -> Option<()> {
    let name = character_key(c, names);
    let [auto, skill, burst] = c.base_talents;
    let weapon = roster.weapon(c)?;
    let _ = writeln!(
        out,
        "{name} char lvl={}/{} cons={} talent={auto},{skill},{burst};",
        c.level,
        max_level(c.level, c.ascension),
        c.constellations,
    );
    let _ = writeln!(
        out,
        "{name} add weapon=\"{}\" refine={} lvl={}/{};",
        key(&names.weapon(weapon.id)),
        weapon.refinement,
        weapon.level,
        max_level(weapon.level, weapon.ascension),
    );
    for (set, count) in roster.sets(c) {
        let set = key(&names.set(set));
        let known = if KNOWN.sets.contains(&set) { "" } else { "# " };
        let _ = writeln!(out, "{known}{name} add set=\"{set}\" count={count};");
    }
    let mut stats: BTreeMap<&str, f32> = BTreeMap::new();
    let mut add = |stat, value| {
        if let Some(stat) = stat_key(stat) {
            *stats.entry(stat).or_default() += value;
        }
    };
    for artifact in roster.artifacts(c).into_iter().flatten() {
        let kind = gear::artifact(artifact.id)?;
        if let Some((stat, value)) = gear::main_stat(artifact.main, kind.stars, artifact.level) {
            add(stat, value);
        }
        for sub in gear::sub_stats(&artifact.subs) {
            add(sub.stat, sub.value);
        }
    }
    if !stats.is_empty() {
        let stats: Vec<String> = stats.iter().map(|(k, v)| format!("{k}={v:.4}")).collect();
        let _ = writeln!(out, "{name} add stats {};", stats.join(" "));
    }
    Some(())
}

/// The enemy that took the most damage: the others are not simulated.
pub(super) fn target(fight: &Fight, names: &Names) -> String {
    let mut damage: BTreeMap<u64, f64> = BTreeMap::new();
    for hit in landed(fight) {
        *damage.entry(hit.target).or_default() += f64::from(hit.damage);
    }
    let main = damage.iter().max_by(|a, b| a.1.total_cmp(b.1));
    let enemy: Option<&Entity> = main.and_then(|(id, _)| fight.enemies.get(id));
    let monster = match enemy.map(|e| e.kind) {
        Some(Kind::Monster(id)) => id,
        _ => 0,
    };
    let values = enemy.and_then(|e| e.resists);
    let resists: Vec<String> = gear::RESISTS
        .iter()
        .zip(values.unwrap_or_else(|| gear::resists(monster)))
        .map(|(element, value)| format!("{}={value}", element_key(*element)))
        .collect();
    let mut out = format!(
        "target lvl={} {} freeze_resist={} pos=0,0 radius=2; # {}\n",
        enemy.and_then(|e| e.level).unwrap_or(90),
        resists.join(" "),
        u8::from(gear::is_boss(monster)),
        names.monster(monster),
    );
    if damage.len() > 1 {
        out.push_str("# Several enemies in game, only the main one here.\n");
    }
    out
}

/// Time played before the first hit, in milliseconds.
fn opening(fight: &Fight) -> i64 {
    let first = fight
        .casts
        .iter()
        .find(|c| !matches!(c.kind, Move::Dash | Move::Jump));
    let start = first.map(|c| c.at).zip(fight.started());
    start.map_or(0, |(cast, hit)| (hit - cast).max(0))
}

fn frames(ms: i64) -> i64 {
    ms * 60 / 1000
}

pub(super) fn max_level(level: u32, ascension: u32) -> u32 {
    let cap = [20, 40, 50, 60, 70, 80, 90];
    // Above 90, each level is unlocked separately.
    cap[(ascension as usize).min(cap.len() - 1)].max(level)
}

fn character_key(character: &Character, names: &Names) -> String {
    let traveler = TRAVELERS.iter().find(|(id, _)| *id == character.avatar);
    match traveler {
        Some((_, name)) => {
            let element = gear::depot(character.depot).and_then(gear::Depot::element);
            format!("{name}{}", element.map_or("", element_key))
        }
        None => key(&names.avatar(character.avatar)),
    }
}

/// "Yae Miko" -> "yaemiko"
pub(super) fn key(name: &str) -> String {
    let letters = name.chars().filter(char::is_ascii_alphanumeric);
    letters.map(|c| c.to_ascii_lowercase()).collect()
}

fn element_key(element: Element) -> &'static str {
    element.key().unwrap_or("physical")
}

fn stat_key(stat: Stat) -> Option<&'static str> {
    Some(match stat {
        Stat::Hp => "hp",
        Stat::HpPercent => "hp%",
        Stat::Attack => "atk",
        Stat::AttackPercent => "atk%",
        Stat::Defense => "def",
        Stat::DefensePercent => "def%",
        Stat::ElementMastery => "em",
        Stat::ChargeEfficiency => "er",
        Stat::Critical => "cr",
        Stat::CriticalHurt => "cd",
        Stat::HealAdd => "heal",
        Stat::PhysicalAddHurt => "phys%",
        Stat::FireAddHurt => "pyro%",
        Stat::ElecAddHurt => "electro%",
        Stat::WaterAddHurt => "hydro%",
        Stat::GrassAddHurt => "dendro%",
        Stat::WindAddHurt => "anemo%",
        Stat::RockAddHurt => "geo%",
        Stat::IceAddHurt => "cryo%",
        Stat::BaseAttack | Stat::Other => return None,
    })
}
