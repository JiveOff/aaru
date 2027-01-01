//! Each hit with what was known of it, to look for what the formulas miss.

use serde_json::{Value, json};

use super::member::Member;
use super::scene::{Scene, Strike};
use super::{Verdict, settle, verdict};
use crate::file::{Ability, Buff, Change, File};
use crate::tables::Tables;

pub(crate) fn explain(file: &File, tables: &Tables) -> Vec<Value> {
    let scene = Scene::new(file, tables);
    let members = file.team.iter();
    let members = members.filter_map(|member| Some((member, Member::new(&scene, tables, member)?)));
    let members: Vec<_> = members.collect();
    members
        .iter()
        .for_each(|(_, member)| settle(&scene, member));
    let hits = scene.strikes.iter().enumerate();
    let hits = hits.filter(|(_, strike)| !strike.absorbed);
    let hits = hits.filter_map(|(place, strike)| {
        let (name, member) = members.iter().find(|(_, m)| m.owns(strike.blow))?;
        let (verdict, tried) = verdict(&scene, member, place);
        let (verdict, reason) = match verdict {
            Verdict::Right => ("confirmed", None),
            Verdict::Among | Verdict::Inferred => ("inferred", None),
            Verdict::Wrong(_) => ("not_checked", Some(crate::Reason::Mismatch)),
            Verdict::Unknown(reason) => ("not_checked", Some(reason)),
        };
        let mut hit = told(&scene, strike, tables);
        hit["enemy"]["shift"] = json!(scene.shift(place));
        hit["character"] = json!(member.key);
        hit["verdict"] = json!(verdict);
        hit["reason"] = json!(reason);
        hit["closest"] = json!(tried.closest);
        hit["ratio"] = json!(tried.closest.map(|closest| strike.blow.damage / closest));
        hit["amounts"] = json!({ "sure": tried.sure, "guessed": tried.guessed });
        let stats = ["@atk", "@hp", "@def", "@em", "@recharge"];
        let stats = stats.map(|stat| (&stat[1..], json!(scene.stat(stat, &name.name, strike.t))));
        hit["stats"] = stats.into_iter().collect();
        hit["buffs"] = buffs(&scene, &name.name, strike.t, tables);
        Some(hit)
    });
    hits.collect()
}

fn told(scene: &Scene, strike: &Strike, tables: &Tables) -> Value {
    let blow = strike.blow;
    let enemy = scene.enemy(&blow.to);
    let element = blow.element.as_deref();
    json!({
        "t": strike.t,
        "damage": blow.damage,
        "crit": blow.crit,
        "element": element,
        "origin": blow.origin,
        "ability": named(&blow.ability, tables),
        "gadget": blow.gadget,
        "action": strike.action,
        "step": strike.step,
        "reaction": blow.reaction,
        "enemy": {
            "level": enemy.and_then(|enemy| enemy.level),
            "resistance": element.and_then(|e| scene.resistance(strike, e)),
            "def_left": scene.defense(&blow.to, strike.t),
            "buffs": buffs(scene, &blow.to, strike.t, tables),
        },
    })
}

fn buffs(scene: &Scene, name: &str, t: i64, tables: &Tables) -> Value {
    let keys = &scene.file.team;
    let from = |buff: &Buff| {
        let from = keys.iter().find(|m| Some(&m.name) == buff.from.as_ref());
        from.and_then(|member| member.key.clone())
    };
    let stats = |change: &Change| {
        let mut stat = json!({ "stat": change.stat, "value": change.value });
        let limits = [
            ("attacks", &change.attacks),
            ("elements", &change.elements),
            ("reactions", &change.reactions),
        ];
        for (name, limit) in limits.into_iter().filter(|(_, limit)| !limit.is_empty()) {
            stat[name] = json!(limit);
        }
        if let Some(formula) = &change.formula {
            stat["formula"] = json!(format!("{formula:?}"));
        }
        stat
    };
    let all = scene.on(name, t).map(|(_, buff)| {
        json!({
            "ability": named(&buff.ability, tables),
            "from": from(buff),
            "stats": buff.stats.iter().map(stats).collect::<Vec<_>>(),
        })
    });
    all.collect()
}

fn named(ability: &Ability, tables: &Tables) -> Value {
    let known = ability.name();
    let known = known.or_else(|| tables.abilities.get(&ability.hash()?)?.name.as_deref());
    known.map_or_else(|| json!(ability.hash()), |name| json!(name))
}
