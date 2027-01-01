#!/usr/bin/env python3
"""Builds data/damage.json: what crates/fight-engine needs to work out the damage of a hit.

    python3 tools/build_damage.py [commit]

Base stats of the characters and weapons, what gear always gives, and the talents of the
characters whose hits are worked out. Same source as build_zones.py. The keys are those of the
GOOD format, as in crates/aaru-core/src/export/good.rs.
"""

import json
import sys

from source import source, text_files, write

FILES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in (
        "Avatar",
        "AvatarCurve",
        "AvatarPromote",
        "AvatarSkillDepot",
        "AvatarSkill",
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
}
# Those whose rules are in crates/fight-engine/src/formula/.
TALENTS = [10000114]
# The usual ones, without the Traveler, who shares a name and has many elements.
AVATARS = range(10000002, 10000900)
TRAVELERS = {10000005, 10000007}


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


def talents(avatar, t):
    """For the normal attacks, the skill and the burst: the numbers of each level."""
    depot = next(d for d in t["AvatarSkillDepot"] if d["id"] == avatar["skillDepotId"])
    groups = {s["id"]: s.get("proudSkillGroupId") for s in t["AvatarSkill"]}
    found = {}
    for name, skill in zip(("auto", "skill", "burst"), [*depot["skills"][:2], depot["energySkill"]]):
        rows = [p for p in t["ProudSkill"] if p["proudSkillGroupId"] == groups[skill]]
        rows.sort(key=lambda p: p["level"])
        count = max(i + 1 for p in rows for i, v in enumerate(p["paramList"]) if v)
        found[name] = [p["paramList"][:count] for p in rows]
    return found


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [*FILES.values(), *text_files(["en"])]) as game:
        t = {name: game.read(path) for name, path in FILES.items()}
        text = game.text("en")

    def named(row):
        return key(text.get(str(row["nameTextMapHash"]), ""))

    elements = {s["id"]: ELEMENTS.get(s.get("costElemType")) for s in t["AvatarSkill"]}
    depots = {d["id"]: elements.get(d.get("energySkill")) for d in t["AvatarSkillDepot"]}
    ascensions = steps(t["AvatarPromote"], "avatarPromoteId", "promoteLevel")
    characters, moves = {}, {}
    for a in t["Avatar"]:
        if a["id"] not in AVATARS or a["id"] in TRAVELERS or not named(a):
            continue
        growth = {p["type"]: p["growCurve"] for p in a["propGrowCurves"]}
        characters[named(a)] = {
            "element": depots.get(a["skillDepotId"]),
            "attack": a["attackBase"],
            "curve": growth["FIGHT_PROP_BASE_ATTACK"],
            "ascensions": ascensions[a["avatarPromoteId"]],
        }
        if a["id"] in TALENTS:
            moves[named(a)] = talents(a, t)

    affixes = {}
    for a in sorted(t["EquipAffix"], key=lambda a: a.get("level", 0)):
        affixes.setdefault(a["id"], []).append(given(a["addProps"]))
    ascensions = steps(t["WeaponPromote"], "weaponPromoteId", "promoteLevel")
    weapons = {}
    for w in t["Weapon"]:
        passive = next((affixes[i] for i in w["skillAffix"] if i in affixes), [])
        props = [p for p in w["weaponProp"] if p.get("propType") and p.get("initValue")]
        if named(w) and w["weaponPromoteId"] in ascensions:
            weapons[named(w)] = {
                "stats": {
                    STATS[name]: [p["initValue"], p["type"]]
                    for p in props
                    if (name := p["propType"].removeprefix("FIGHT_PROP_")) in STATS
                },
                "ascensions": ascensions[w["weaponPromoteId"]],
                "refinements": passive if any(passive) else [],
            }
    sets = {}
    for s in t["ReliquarySet"]:
        rows = [a for a in t["EquipAffix"] if a["id"] == s.get("equipAffixId")]
        # The first level is for two pieces. The name is that of the effect.
        if rows and s["setNeedNum"][0] == 2:
            first = min(rows, key=lambda a: a.get("level", 0))
            sets[named(first)] = given(first["addProps"])
    artifacts = {}
    for row in sorted(t["ReliquaryLevel"], key=lambda r: (r.get("rank", 0), r["level"])):
        if row.get("rank"):
            for stat, value in given(row["addProps"]).items():
                artifacts.setdefault(row["rank"], {}).setdefault(stat, []).append(value)

    wanted = {c["curve"] for c in characters.values()}
    levels = {name: c for name, c in curves(t["AvatarCurve"]).items() if name in wanted}
    wanted = {curve for w in weapons.values() for _, curve in w["stats"].values()}
    levels |= {name: c for name, c in curves(t["WeaponCurve"]).items() if name in wanted}
    table = {
        "commit": game.commit,
        "curves": levels,
        "characters": characters,
        "talents": moves,
        "weapons": weapons,
        "sets": sets,
        "artifacts": artifacts,
    }
    write("damage.json", [json.dumps(table, separators=(",", ":"))])
    print({k: len(v) for k, v in table.items() if k != "commit"})


if __name__ == "__main__":
    main()
