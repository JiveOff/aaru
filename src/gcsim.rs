//! Un combat réécrit pour gcsim : équipe, équipement et rotation jouée.
//! Aussi en une ligne, comme on note les rotations sur KeqingMains.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::combat::{Element, Entity, Fight, Kind, Move};
use crate::gear::{self, Stat};
use crate::names::Names;
use crate::roster::{Character, Roster};

/// Appuis répétés sur le même bouton, ou coups d'une même attaque : une action.
const SAME_MS: i64 = 1000;
/// Temps laissé à chaque coup pour partir, faute d'appui connu.
const WINDUP_MS: i64 = 500;
/// Début des ID d'arcs.
const BOW: u64 = 15;
const TRAVELERS: [(u64, &str); 2] = [(10000005, "aether"), (10000007, "lumine")];

/// Noms acceptés par gcsim.
#[derive(Deserialize)]
struct Known {
    characters: HashSet<String>,
    weapons: HashSet<String>,
    sets: HashSet<String>,
}

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/gcsim.json")).expect("data/gcsim.json")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub avatar: u64,
    /// `Normal(3)` pour un enchaînement de trois coups.
    pub kind: Move,
    /// Depuis la première action, en millisecondes.
    pub at: i64,
    /// Dernier coup de l'action.
    until: i64,
}

/// Ce qui a été joué, appuis en double retirés, du début au dernier coup.
pub fn rotation(fight: &Fight) -> Vec<Action> {
    let end = fight.hits.last().map_or(i64::MAX, |h| h.at);
    let mut casts: Vec<_> = fight.casts.iter().filter(|c| c.at <= end).collect();
    casts.sort_by_key(|c| c.at);
    // Courir vers l'ennemi ne fait pas partie de la rotation.
    let start = casts
        .iter()
        .position(|c| !matches!(c.kind, Move::Dash | Move::Jump));
    let casts = &casts[start.unwrap_or(casts.len())..];
    let start = casts.first().map_or(0, |c| c.at);

    let mut actions: Vec<Action> = Vec::new();
    let mut pressed: BTreeMap<(u64, bool), i64> = BTreeMap::new();
    // Premier appui sur l'attaque depuis la dernière action.
    let mut press: Option<(u64, i64)> = None;
    for cast in casts {
        let mut at = cast.at - start;
        let last = actions.last_mut().filter(|a| a.avatar == cast.avatar);
        match cast.kind {
            Move::Press => {
                if press.is_none_or(|(avatar, _)| avatar != cast.avatar) {
                    press = Some((cast.avatar, at));
                }
                continue;
            }
            Move::Skill | Move::Burst => {
                let key = (cast.avatar, cast.kind == Move::Burst);
                let before = pressed.insert(key, at);
                if before.is_some_and(|before| at - before < SAME_MS) {
                    continue;
                }
            }
            Move::Normal(_) | Move::Charged | Move::Plunge => {
                if let Some(last) = last {
                    let same = last.kind == cast.kind && at - last.until < SAME_MS;
                    let follows = matches!((last.kind, cast.kind),
                        (Move::Normal(before), Move::Normal(now)) if now > before);
                    if same || follows {
                        last.kind = cast.kind;
                        last.until = at;
                        press = None;
                        continue;
                    }
                }
                let steps = match cast.kind {
                    Move::Normal(steps) => i64::from(steps),
                    _ => 1,
                };
                let earliest = at - steps * WINDUP_MS;
                let own = press.filter(|(avatar, _)| *avatar == cast.avatar);
                let from = own.map_or(earliest, |(_, press)| press.max(earliest));
                let after = actions.last().map_or(0, |a| a.until);
                let hit = at;
                at = from.max(after).min(hit);
                actions.push(Action {
                    avatar: cast.avatar,
                    kind: cast.kind,
                    at,
                    until: hit,
                });
                press = None;
                continue;
            }
            Move::Dash | Move::Jump => {}
        }
        press = None;
        actions.push(Action {
            avatar: cast.avatar,
            kind: cast.kind,
            at,
            until: at,
        });
    }
    actions
}

/// « Furina E > Skirk E 2N5 N3C N2D Q »
pub fn notation(fight: &Fight, names: &Names) -> String {
    let actions = rotation(fight);
    let turns = actions.chunk_by(|a, b| a.avatar == b.avatar).map(|turn| {
        // Une chargée, une esquive ou un saut se colle à l'enchaînement qu'il finit.
        let mut words: Vec<String> = Vec::new();
        let mut open = false;
        for action in turn {
            let word = match action.kind {
                Move::Normal(steps) => format!("N{steps}"),
                kind => letter(kind).to_string(),
            };
            let ends = !matches!(action.kind, Move::Normal(_) | Move::Skill | Move::Burst);
            match words.last_mut().filter(|_| open && ends) {
                Some(last) => last.push_str(&word),
                None => words.push(word),
            }
            open = !matches!(action.kind, Move::Skill | Move::Burst);
        }
        let words = words.chunk_by(|a, b| a == b).map(|same| match same.len() {
            1 => same[0].clone(),
            count => format!("{count}{}", same[0]),
        });
        let words: Vec<String> = words.collect();
        format!("{} {}", names.avatar(turn[0].avatar), words.join(" "))
    });
    turns.collect::<Vec<_>>().join(" > ")
}

fn letter(kind: Move) -> &'static str {
    match kind {
        Move::Press | Move::Normal(_) => "N",
        Move::Charged => "C",
        Move::Plunge => "P",
        Move::Skill => "E",
        Move::Burst => "Q",
        Move::Dash => "D",
        Move::Jump => "J",
    }
}

/// Ce qui empêche de simuler un combat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Combat relevé sans les actions ou sans les personnages.
    Incomplete,
    /// Personnages et armes que gcsim ne connaît pas encore.
    Unknown(Vec<String>),
}

/// `names` doit être en anglais : gcsim en dépend.
pub fn config(fight: &Fight, roster: &Roster, names: &Names) -> Result<String, Problem> {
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
        notation(fight, names),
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
    for action in &actions {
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
            Move::Charged => "charge".into(),
            Move::Dash => "dash".into(),
            Move::Jump => "jump".into(),
            Move::Skill | Move::Burst => {
                let button = if action.kind == Move::Burst {
                    "burst"
                } else {
                    "skill"
                };
                let _ = writeln!(
                    out,
                    "wait_until({at}); if .{name}.{button}.cd < 60 {{ {name} {button}; }}"
                );
                continue;
            }
            Move::Plunge | Move::Press => {
                let _ = writeln!(out, "# {name} plunge, not simulated");
                continue;
            }
        };
        let _ = writeln!(out, "wait_until({at}); {name} {button};");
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

/// L'ennemi qui a pris le plus de dégâts : les autres ne sont pas simulés.
fn target(fight: &Fight, names: &Names) -> String {
    let mut damage: BTreeMap<u64, f64> = BTreeMap::new();
    for hit in &fight.hits {
        *damage.entry(hit.target).or_default() += f64::from(hit.damage);
    }
    let main = damage.iter().max_by(|a, b| a.1.total_cmp(b.1));
    let enemy: Option<&Entity> = main.and_then(|(id, _)| fight.enemies.get(id));
    let monster = match enemy.map(|e| e.kind) {
        Some(Kind::Monster(id)) => id,
        _ => 0,
    };
    let resists: Vec<String> = gear::RESISTS
        .iter()
        .zip(gear::resists(monster))
        .map(|(element, value)| format!("{}={value}", element_key(*element)))
        .collect();
    let mut out = format!(
        "target lvl={} {} pos=0,0 radius=2; # {}\n",
        enemy.and_then(|e| e.level).unwrap_or(90),
        resists.join(" "),
        names.monster(monster),
    );
    if damage.len() > 1 {
        out.push_str("# Several enemies in game, only the main one here.\n");
    }
    out
}

/// Temps joué avant le premier coup, en millisecondes.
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

fn max_level(level: u32, ascension: u32) -> u32 {
    let cap = [20, 40, 50, 60, 70, 80, 90];
    // Au-delà de 90, chaque niveau se débloque à part.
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

/// « Yae Miko » -> « yaemiko »
fn key(name: &str) -> String {
    let letters = name.chars().filter(char::is_ascii_alphanumeric);
    letters.map(|c| c.to_ascii_lowercase()).collect()
}

fn element_key(element: Element) -> &'static str {
    match element {
        Element::Pyro => "pyro",
        Element::Hydro => "hydro",
        Element::Dendro => "dendro",
        Element::Electro => "electro",
        Element::Cryo => "cryo",
        Element::Anemo => "anemo",
        Element::Geo => "geo",
        Element::Physical | Element::Other(_) => "physical",
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Cast;
    use crate::lang::Lang;

    const SKIRK: u64 = 10000114;
    const FURINA: u64 = 10000089;

    fn fight(casts: &[(i64, u64, Move)]) -> Fight {
        let cast = |&(at, avatar, kind): &(i64, u64, Move)| Cast { at, avatar, kind };
        Fight {
            casts: casts.iter().map(cast).collect(),
            ..Fight::default()
        }
    }

    #[test]
    fn writes_what_was_played() {
        use Move::{Burst, Charged, Dash, Jump, Normal, Press, Skill};
        let fight = fight(&[
            (1000, FURINA, Dash),
            (5000, FURINA, Skill),
            // Attaque sans coup parti.
            (5700, FURINA, Press),
            // Compétence martelée.
            (7800, SKIRK, Skill),
            (7950, SKIRK, Skill),
            (8000, SKIRK, Press),
            (8100, SKIRK, Skill),
            (8400, SKIRK, Normal(1)),
            (8700, SKIRK, Normal(2)),
            // Le troisième coup touche deux fois.
            (9000, SKIRK, Normal(3)),
            (9200, SKIRK, Normal(3)),
            (9500, SKIRK, Normal(1)),
            (9800, SKIRK, Normal(3)),
            (10100, SKIRK, Normal(1)),
            (10500, SKIRK, Charged),
            (10700, SKIRK, Charged),
            (11000, SKIRK, Dash),
            (11200, SKIRK, Burst),
            (12000, SKIRK, Jump),
        ]);
        let names = Names::load(Lang::English).unwrap();
        assert_eq!(notation(&fight, &names), "Furina E > Skirk E 2N3 N1CD Q J");
        let first = rotation(&fight)[2];
        assert_eq!((first.kind, first.at), (Normal(3), 3000));
        assert_eq!(
            config(&fight, &Roster::default(), &names),
            Err(Problem::Incomplete)
        );
    }

    #[test]
    fn writes_names_the_way_gcsim_expects() {
        let names = Names::load(Lang::English).unwrap();
        assert!(KNOWN.characters.contains(&key(&names.avatar(SKIRK))));
        assert_eq!(key("Mistsplitter Reforged"), "mistsplitterreforged");
        assert_eq!((max_level(80, 5), max_level(90, 6)), (80, 90));
        assert_eq!(max_level(95, 6), 95);
    }
}
