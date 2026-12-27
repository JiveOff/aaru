#!/usr/bin/env python3
"""Builds data/raising.json: what raising characters, talents and weapons takes.

    python3 tools/build_raising.py [commit]

Same source as build_zones.py. Overwrites data/raising.json. Only for the characters
and weapons of data/gear.json: run build_gear.py first.
"""

import json
import sys

from source import DATA, source, write

TABLES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in [
        "Avatar",
        "AvatarLevel",
        "AvatarPromote",
        "Combine",
        "Material",
        "ProudSkill",
        "Weapon",
        "WeaponLevel",
        "WeaponPromote",
    ]
}
# Item uses that give experience.
EXPERIENCE = {"ITEM_USE_ADD_EXP": "character", "ITEM_USE_ADD_WEAPON_EXP": "weapon"}
TALENT_LEVELS = 10


def price(row, mora):
    items = [[i["id"], i["count"]] for i in row.get("costItems", []) if i.get("id")]
    return {"mora": row.get(mora, 0), "items": items}


def steps(rows, id_, level, mora):
    """By ID, the price of each step in order. The first level is free."""
    found = {}
    for row in rows:
        if row.get(level, 0) > 0:
            found.setdefault(row[id_], {})[row[level]] = row
    prices = {
        key: [price(row, mora) for _, row in sorted(by_level.items())] for key, by_level in found.items()
    }
    # Some have no price: the Manekins, or what is raised in another way.
    return {key: found for key, found in prices.items() if all(step["items"] for step in found)}


def talents(rows, groups):
    found = {}
    for row in sorted(rows, key=lambda r: (r["proudSkillGroupId"], r["level"])):
        if row["proudSkillGroupId"] in groups and 1 < row["level"] <= TALENT_LEVELS:
            step = {"ascension": row.get("breakLevel", 0), **price(row, "coinCost")}
            found.setdefault(row["proudSkillGroupId"], []).append(step)
    return found


def books(materials):
    """Items that give experience, the largest first."""
    found = {kind: [] for kind in EXPERIENCE.values()}
    for material in materials:
        for use in material.get("itemUse", []):
            if kind := EXPERIENCE.get(use.get("useOp")):
                found[kind].append([material["id"], int(use["useParam"][0])])
    return {kind: sorted(items, key=lambda i: -i[1]) for kind, items in found.items()}


def crafting(rows, used):
    """Items made from several of a single other one, down to the lowest rank."""
    recipes = {}
    for row in rows:
        items = [i for i in row["materialItems"] if i.get("id")]
        one = row.get("resultItemCount") == 1 and len(items) == 1
        if one and row["recipeType"] == "RECIPE_TYPE_COMBINE":
            item = items[0]
            recipes[row.get("resultItemId")] = [item["id"], item["count"], row.get("scoinCost", 0)]
    kept, waiting = {}, sorted(used)
    while waiting:
        item = waiting.pop()
        if item in recipes and item not in kept:
            kept[item] = recipes[item]
            waiting.append(recipes[item][0])
    return dict(sorted(kept.items()))


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    gear = json.loads((DATA / "gear.json").read_text("utf-8"))
    with source(commit, list(TABLES.values())) as game:
        tables = {name: game.read(path) for name, path in TABLES.items()}
    promotes = steps(tables["AvatarPromote"], "avatarPromoteId", "promoteLevel", "scoinCost")
    avatars = {
        a["id"]: promotes[a["avatarPromoteId"]]
        for a in tables["Avatar"]
        if str(a["id"]) in gear["avatars"] and a["avatarPromoteId"] in promotes
    }
    promotes = steps(tables["WeaponPromote"], "weaponPromoteId", "promoteLevel", "coinCost")
    weapons = {
        w["id"]: promotes[w["weaponPromoteId"]]
        for w in tables["Weapon"]
        if str(w["id"]) in gear["weapons"] and w["weaponPromoteId"] in promotes
    }
    groups = {g for depot in gear["depots"].values() for g in depot["groups"]}
    skills = talents(tables["ProudSkill"], groups)
    used = {
        item
        for table in (avatars, weapons, skills)
        for prices in table.values()
        for one in prices
        for item, _ in one["items"]
    }
    levels = sorted(tables["WeaponLevel"], key=lambda r: r["level"])
    character = [r["exp"] for r in sorted(tables["AvatarLevel"], key=lambda r: r["level"])]
    out = {
        "commit": game.commit,
        # Experience from each level to the next.
        "character_exp": character[:-1],
        "weapon_exp": {i + 1: [r["requiredExps"][i] for r in levels[:-1]] for i in range(5)},
        "books": books(tables["Material"]),
        "avatars": avatars,
        "weapons": weapons,
        "talents": skills,
        "crafting": crafting(tables["Combine"], used),
    }
    rows = []
    for name, value in out.items():
        if isinstance(value, dict):
            lines = (f'"{k}":{json.dumps(v, separators=(",", ":"))}' for k, v in value.items())
            rows.append(f'"{name}":{{\n' + ",\n".join(lines) + "\n}")
        else:
            rows.append(f'"{name}":{json.dumps(value, separators=(",", ":"))}')
    write("raising.json", ["{" + ",\n".join(rows) + "}"])
    print({name: len(value) for name, value in out.items()})


if __name__ == "__main__":
    main()
