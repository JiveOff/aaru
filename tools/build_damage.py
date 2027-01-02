#!/usr/bin/env python3
"""Builds data/damage.json: what crates/fight-engine needs to work out the damage of a hit.

    python3 tools/build_damage.py [commit]

Base stats of the characters and weapons, what gear always gives, the talents, and the
formula of each attack. Same source as build_zones.py. The keys are those of the GOOD format,
as in crates/aaru-core/src/export/good.rs.
"""

import json
import sys

import build_buffs as buffs
from cooldowns import cooldowns, shortens
from formulas import FOLDERS, WORN, Formulas, dicts, name_hash, names
from source import DATA, source, text_files, write

FILES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in (
        "Avatar",
        "AvatarCurve",
        "AvatarPromote",
        "AvatarSkillDepot",
        "AvatarSkill",
        "AvatarTalent",
        "ElementCoeff",
        "ProudSkill",
        "EquipAffix",
        "ReliquaryLevel",
        "ReliquarySet",
        "Weapon",
        "WeaponCurve",
        "WeaponPromote",
    )
}
ELEMENTS = {
    "Fire": "pyro",
    "Water": "hydro",
    "Grass": "dendro",
    "Electric": "electro",
    "Ice": "cryo",
    "Wind": "anemo",
    "Rock": "geo",
}
STATS = {
    "BASE_ATTACK": "base_atk",
    "BASE_HP": "base_hp",
    "BASE_DEFENSE": "base_def",
    "ATTACK": "atk",
    "ATTACK_PERCENT": "atk_",
    "HP": "hp",
    "HP_PERCENT": "hp_",
    "DEFENSE": "def",
    "DEFENSE_PERCENT": "def_",
    "ELEMENT_MASTERY": "eleMas",
    "CHARGE_EFFICIENCY": "enerRech_",
    "CRITICAL": "critRate_",
    "CRITICAL_HURT": "critDMG_",
    "HEAL_ADD": "heal_",
    "PHYSICAL_ADD_HURT": "physical_dmg_",
    "FIRE_ADD_HURT": "pyro_dmg_",
    "ELEC_ADD_HURT": "electro_dmg_",
    "WATER_ADD_HURT": "hydro_dmg_",
    "GRASS_ADD_HURT": "dendro_dmg_",
    "WIND_ADD_HURT": "anemo_dmg_",
    "ROCK_ADD_HURT": "geo_dmg_",
    "ICE_ADD_HURT": "cryo_dmg_",
    # Not a GOOD stat.
    "ADD_HURT": "dmg_",
}
FOLDERS_READ = [
    *(buffs.ABILITIES + folder for folder in (*FOLDERS, WORN)),
    buffs.TALENTS,
    buffs.GADGETS,
    buffs.AVATARS,
    buffs.GADGET_IDS,
]
# What a place gives, such as the blessings of the Abyss.
PLACES = [buffs.ABILITIES + f"ConfigAbility_LevelBuff{version}.json" for version in ("", "_V2")]
# The usual ones, without the Traveler, who shares a name and has many elements.
AVATARS = range(10000002, 10000900)
TRAVELERS = {10000005, 10000007}
# The Elemental Mastery that a few have from the start. Each version of the game renames it.
MASTERY = "CGFALOILBML"
# Files of Aaru 0.1.6 and before do not tell what these give.
TOLD_LATE = {
    "SkillObj_Albedo_FuriousMonolith_Hexenzirkel",
    "Avatar_Alyosha_PermanentSkill_2",
    "Avatar_Anastasya_Constellation_2",
    "Avatar_Candace_ElementalBurst",
    "Avatar_Charlotte_Constellation_ReviveElemEnergy",
    "Avatar_Chasca_MultiAimAttack",
    "Avatar_Gaming_PermanentSkill_2",
    "Avatar_Lauma_PermanentSkill_1",
    "Avatar_Qiqi_Frozen_AttackUp",
    "Avatar_Shougun_Elf",
    "Avatar_SkirkNew_ElementalBurst",
    "Avatar_Yae_Constellation_6",
    "Avatar_Mizuki_Talent_6",
}


def key(name):
    letters = ["".join(c for c in word if c.isascii() and c.isalnum()) for word in name.split(" ")]
    return "".join(word[:1].upper() + word[1:] for word in letters)


def given(props):
    """Stats by GOOD key, without those that the format does not have."""
    stats = {}
    for p in props:
        stat = STATS.get(p.get("propType", "").removeprefix("FIGHT_PROP_"))
        if stat and p.get("value"):
            stats[stat] = stats.get(stat, 0) + p["value"]
    return stats


def steps(rows, group, level):
    """`{group: [what each ascension gives]}`."""
    found = {}
    for row in sorted(rows, key=lambda r: r.get(level, 0)):
        found.setdefault(row[group], []).append(given(row["addProps"]))
    return found


def curves(rows):
    found = {}
    for row in sorted(rows, key=lambda r: r["level"]):
        for c in row["curveInfos"]:
            found.setdefault(c["type"], []).append(c["value"])
    return found


def numbers(rows):
    """Of each level, without the zeros that end them all."""
    rows = sorted(rows, key=lambda p: p["level"])
    count = max((i + 1 for p in rows for i, v in enumerate(p["paramList"]) if v), default=0)
    return [p["paramList"][:count] for p in rows]


def talents(character, avatar, t, formulas):
    """`{name: {levels, and what it needs}}`, and the talents that constellations raise."""
    depot = next(d for d in t["AvatarSkillDepot"] if d["id"] == avatar["skillDepotId"])
    groups = {s["id"]: s.get("proudSkillGroupId") for s in t["AvatarSkill"]}
    found, raised = {}, {}

    def add(name, rows, config, **needs):
        found[name] = {"levels": numbers(rows), **needs}
        if stats := given(rows[0].get("addProps", [])):
            found[name]["stats"] = stats
        passive = name == "extra" or name[0] in "ac" and name[1:].isdigit()
        if passive and (effect := formulas.always(config, [rows[0]["paramList"]])):
            found[name]["always"] = effect
        if passive and (base := formulas.base(config, rows[0]["paramList"])):
            found[name]["base"] = base
        return formulas.learn(character, name, config)

    def of_group(name, group, **needs):
        rows = [p for p in t["ProudSkill"] if group and p.get("proudSkillGroupId") == group]
        if rows:
            add(name, rows, rows[0].get("openConfig"), **needs)

    skills = zip(("auto", "skill", "other"), depot["skills"])
    for name, skill in [*skills, ("burst", depot.get("energySkill"))]:
        of_group(name, groups.get(skill))
    for i, passive in enumerate(depot.get("inherentProudSkillOpens", []), 1):
        ascension = passive.get("needAvatarPromoteLevel", 0)
        of_group(f"a{i}", passive.get("proudSkillGroupId"), ascension=ascension)
    # The list of those that a quest gives has a name that changes with each version.
    for field, listed in depot.items():
        if isinstance(listed, list) and field != "inherentProudSkillOpens":
            for passive in (p for p in listed if isinstance(p, dict)):
                of_group("extra", passive.get("proudSkillGroupId"), quest=True)
    constellations = {c["talentId"]: c for c in t["AvatarTalent"]}
    for i, talent in enumerate(depot.get("talents", []), 1):
        if row := constellations.get(talent):
            row = {"level": 1, **row}
            if up := add(f"c{i}", [row], row.get("openConfig"), constellation=i):
                raised[i] = up
    return found, raised


def attacks(formulas, animated, own):
    """The attacks by ability, with all the parameters that their formulas need, those of the
    `animated` ones and those of what characters raise in their `own` hits."""
    found, wanted = {}, []

    def entry(name):
        return found.setdefault(name_hash(name), {"name": name, "attacks": [], "params": {}})

    def want(ability, formula):
        wanted.extend((ability, param) for param in names(formula))

    names_by_hash = {name_hash(name): name for name in formulas.abilities}

    def want_all(hit, ability):
        want(names_by_hash.get(hit.get("ability"), ability), hit["formula"])
        for other, ways in hit.get("added", []):
            for formula in ways:
                want(names_by_hash[other], formula)
        for other, formula in hit.get("raised", []):
            want(names_by_hash[other], formula)

    for name in formulas.abilities:
        hits, left = formulas.hits(name)
        if hits:
            entry(name)["attacks"] = hits
            if left:
                entry(name)["left"] = True
        for hit in hits:
            want_all(hit, name)
            want(name, hit.get("crit_damage", []))
            want(name, hit.get("bonus", []))
    for hit in animated:
        want_all(hit, None)
        want(names_by_hash[hit["ability"]], hit.get("bonus", []))
    for raised in own:
        name = names_by_hash[raised["ability"]]
        want(name, raised["formula"])
        want(name, (raised.get("health") or [0, []])[1])
        for key, _, formula in raised.get("tests", []):
            want(name, [key, *formula])
    while wanted:
        name, param = wanted.pop()
        params = entry(name)["params"]
        if param in params:
            continue
        made = params[param] = {}
        start = (formulas.abilities[name].get("abilitySpecials") or {}).get(param)
        if start:
            made["start"] = start
        if changes := formulas.changes.get((name, param)):
            made["changes"] = changes
            for _, _, ratio, delta in changes:
                want(name, ratio)
                want(name, delta)
        if values := formulas.values(name, param):
            hashed = [value and [name_hash(value[0]), *value[1:]] for value in values]
            made["values"] = [value for value in hashed if not value or len(value) == 3]
            made["counted"] = [value for value in hashed if value and len(value) == 4]
            for value in filter(None, values):
                want(*value[:2])
                want(value[0], value[3] if len(value) == 4 else [])
        if not made:
            if changes := formulas.handed_down(name, param):
                made["changes"] = changes
            elif formulas.is_zero(name, param):
                made["start"] = 0
    for ability in found.values():
        for hit in ability["attacks"]:
            known = (ability["params"].get(p, {}).get("values", []) for p in names(hit["formula"]))
            stats = [v[1] for values in known for v in values if v and len(v[1]) == 1]
            # A reaction's damage with a stat that the attack reads as it starts.
            if hit.get("direct") and any(str(stat).startswith("@") for [stat] in stats):
                hit["cached"] = True
    return found


def dealt_by_places(game):
    """The true damage of the blessings of a place, by the level of the enemy: how many times what
    `enemy_levels` has for it."""
    found = {}
    for path in PLACES:
        for ability in (a for entry in game.read(path) for a in entry.values() if isinstance(a, dict)):
            parts = list(dicts(ability))
            kinds = {
                d.get("key"): d.get("type")
                for d in parts
                if d.get("$type") == "SetSystemValueToOverrideMap"
            }
            for p in (d["attackProperty"] for d in parts if isinstance(d.get("attackProperty"), dict)):
                extra = p.get("damageExtra")
                if not p.get("trueDamage") or not isinstance(extra, list) or extra[2:] != ["MUL"]:
                    continue
                times = (ability.get("abilitySpecials") or {}).get(extra[0], extra[0])
                ways = found.setdefault(name_hash(ability["abilityName"]), [])
                if kinds.get(extra[1]) == "ElementLevelCo" and not isinstance(times, str) and times:
                    ways += [] if times in ways else [times]
    return {ability: ways for ability, ways in found.items() if ways}


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    paths = [*FILES.values(), *FOLDERS_READ, *PLACES, *text_files(["en"])]
    with source(commit, paths) as game:
        t = {name: game.read(path) for name, path in FILES.items()}
        text = game.text("en")
        formulas = Formulas(game)
        table = build(game.commit, t, text, formulas) | {"places": dealt_by_places(game)}
        write("damage.json", [json.dumps(table, separators=(",", ":"))])


def build(commit, t, text, formulas):

    def named(row):
        return key(text.get(str(row["nameTextMapHash"]), ""))

    elements = {s["id"]: ELEMENTS.get(s.get("costElemType")) for s in t["AvatarSkill"]}
    depots = {d["id"]: elements.get(d.get("energySkill")) for d in t["AvatarSkillDepot"]}
    ascensions = steps(t["AvatarPromote"], "avatarPromoteId", "promoteLevel")
    # Made just before by tools/update.py.
    effects = json.loads((DATA / "buffs.json").read_text("utf-8"))["effects"]
    told = {
        (name_hash(name), bonus["stat"])
        for name, effect in effects.items()
        if name not in TOLD_LATE
        for step in effect["steps"].values()
        for bonus in step.get("bonuses", [])
    }
    characters = {}
    for a in t["Avatar"]:
        if a["id"] not in AVATARS or a["id"] in TRAVELERS or not named(a):
            continue
        growth = {p["type"]: p["growCurve"] for p in a["propGrowCurves"]}
        characters[named(a)] = {
            "element": depots.get(a["skillDepotId"]),
            "stats": {
                "base_atk": [a["attackBase"], growth["FIGHT_PROP_BASE_ATTACK"]],
                "base_hp": [a["hpBase"], growth["FIGHT_PROP_BASE_HP"]],
                "base_def": [a["defenseBase"], growth["FIGHT_PROP_BASE_DEFENSE"]],
            },
            "ascensions": [
                stats | {"eleMas": stats.get("eleMas", 0) + a[MASTERY]} if a.get(MASTERY) else stats
                for stats in ascensions[a["avatarPromoteId"]]
            ],
        }
        moves, raised = talents(named(a), a, t, formulas)
        characters[named(a)] |= {"talents": moves, "raised": raised}
        config = a["iconName"].removeprefix("UI_AvatarIcon_")
        if animated := formulas.animated(named(a), config):
            characters[named(a)]["animated"] = animated
        known = {
            (effect["ability"], change["stat"])
            for talent in moves.values()
            if (effect := talent.get("always"))
            for change in effect["levels"][0]
        }
        if own := formulas.own(named(a), config, known | told):
            characters[named(a)]["own"] = own

    affixes = {}
    for a in sorted(t["EquipAffix"], key=lambda a: a.get("level", 0)):
        affixes.setdefault(a["id"], []).append(a)

    def always(rows):
        return rows and formulas.always(rows[0].get("openConfig"), [a["paramList"] for a in rows])

    ascensions = steps(t["WeaponPromote"], "weaponPromoteId", "promoteLevel")
    weapons, quicker = {}, set()
    for w in t["Weapon"]:
        levels = next((affixes[i] for i in w["skillAffix"] if i in affixes), [])
        passive = [given(a["addProps"]) for a in levels]
        props = [p for p in w["weaponProp"] if p.get("propType") and p.get("initValue")]
        if named(w) and w["weaponPromoteId"] in ascensions:
            weapons[named(w)] = {
                "type": w["weaponType"],
                "stats": {
                    STATS[name]: [p["initValue"], p["type"]]
                    for p in props
                    if (name := p["propType"].removeprefix("FIGHT_PROP_")) in STATS
                },
                "ascensions": ascensions[w["weaponPromoteId"]],
                "refinements": passive if any(passive) else [],
            }
            if effect := always(levels):
                weapons[named(w)]["always"] = effect
            config = levels and levels[0].get("openConfig")
            if config and shortens(formulas, config):
                quicker.add(named(w))
            if struck := formulas.struck(config, [a["paramList"] for a in levels]):
                weapons[named(w)]["attacks"] = struck
    sets, effects = {}, {}
    for s in t["ReliquarySet"]:
        rows = affixes.get(s.get("equipAffixId"))
        # The first level is for two pieces. The name is that of the effect.
        if rows and s["setNeedNum"][0] == 2:
            sets[named(rows[0])] = given(rows[0]["addProps"])
            for pieces, row in zip(s["setNeedNum"], rows):
                if shortens(formulas, row.get("openConfig")):
                    quicker.add(named(rows[0]))
                if effect := always([row]):
                    effects.setdefault(named(rows[0]), {})[pieces] = effect
    artifacts = {}
    for row in sorted(t["ReliquaryLevel"], key=lambda r: (r.get("rank", 0), r["level"])):
        if row.get("rank"):
            for stat, value in given(row["addProps"]).items():
                artifacts.setdefault(row["rank"], {}).setdefault(stat, []).append(value)

    wanted = {curve for c in characters.values() for _, curve in c["stats"].values()}
    levels = {name: c for name, c in curves(t["AvatarCurve"]).items() if name in wanted}
    wanted = {curve for w in weapons.values() for _, curve in w["stats"].values()}
    levels |= {name: c for name, c in curves(t["WeaponCurve"]).items() if name in wanted}
    both = ([h for c in characters.values() for h in c.get(k, [])] for k in ("animated", "own"))
    abilities = attacks(formulas, *both)
    gadgets = {}
    for i, made in formulas.gadgets.items():
        if made := [h for h in map(name_hash, made) if abilities.get(h, {}).get("attacks")]:
            gadgets[i] = made
    table = {
        "commit": commit,
        "curves": levels,
        "characters": characters,
        "abilities": abilities,
        "gadgets": gadgets,
        "extra": formulas.extra(),
        "at_once": formulas.at_once(),
        "damage_stats": formulas.damage_stats(),
        "counted_alone": formulas.counted_alone(),
        "limits": formulas.limits(),
        "weapons": weapons,
        "sets": sets,
        "set_effects": effects,
        "reaction_levels": [r["playerElementLevelCo"] for r in t["ElementCoeff"] if r.get("level")],
        "enemy_levels": [r["elementLevelCo"] for r in t["ElementCoeff"] if r.get("level")],
        "artifacts": artifacts,
        "cooldowns": cooldowns(
            formulas,
            [a for a in t["Avatar"] if a["id"] in AVATARS and a["id"] not in TRAVELERS and named(a)],
            {d["id"]: d for d in t["AvatarSkillDepot"]},
            {s["id"]: s for s in t["AvatarSkill"]},
            t["AvatarTalent"],
            named,
        )
        | {"gear": sorted(quicker)},
    }
    print({k: len(v) for k, v in table.items() if k != "commit"})
    return table


if __name__ == "__main__":
    main()
