#!/usr/bin/env python3
"""Builds data/materials.json, what the inventory can hold, by kind, and data/drops.json, the
enemies that drop the materials, from the Adventurer's Handbook.

    python3 tools/build_materials.py [commit]

Same source as build_zones.py. Overwrites both files.
"""

import json
import sys

from source import source, text_files, write

FILE = "ExcelBinOutput/MaterialExcelConfigData.json"
HANDBOOK = "ExcelBinOutput/InvestigationMonsterConfigData.json"
REWARDS = "ExcelBinOutput/RewardPreviewExcelConfigData.json"
MONSTERS = "ExcelBinOutput/MonsterExcelConfigData.json"
# Same names as `Kind` in crates/aaru-core/src/account/materials.rs, by the English description of the type.
DESCRIBED = {
    "Character EXP Material": "exp",
    "Weapon Enhancement Material": "exp",
    "Artifact Ascension Material": "exp",
    "Artifact Enhancement Material": "exp",
    "Character Ascension Material": "gems",
    "Character Talent Material": "talents",
    "Weapon Ascension Material": "weapon_ascension",
    "Character and Weapon Enhancement Material": "enemies",
    "Cooking Ingredient": "ingredients",
    "Quest Item": "quest",
    "Gadget": "gadgets",
}
# Otherwise, by the type itself.
TYPED = {
    "EXCHANGE": "materials",
    "WOOD": "materials",
    "HOME_SEED": "materials",
    "FISH_BAIT": "materials",
    "FOOD": "food",
    "NOTICE_ADD_HP": "food",
    "SPICE_FOOD": "food",
    "WIDGET": "gadgets",
    "FISH_ROD": "gadgets",
    "QUEST": "quest",
    "CONSUME": "precious",
    "CONSUME_BATCH_USE": "precious",
    "ELEM_CRYSTAL": "precious",
    "AVATAR_MATERIAL": "precious",
    "RARE_GROWTH_MATERIAL": "precious",
    "AVATAR_TALENT_MATERIAL": "precious",
    "TALENT": "precious",
    "CHEST": "precious",
    "CHEST_BATCH_USE": "precious",
    "CHEST_BATCH_USE_WITH_GROUP": "precious",
    "SELECTABLE_CHEST": "precious",
    "FIREWORKS": "precious",
    "RENAME_ITEM": "precious",
    "FIRE_MASTER_AVATAR_TALENT_ITEM": "precious",
    "GCG_EXCHANGE_ITEM": "precious",
}


def kind(material, english):
    """`None` for what the bag never shows: cards, namecards, outfits, blueprints..."""
    if not material.get("icon") or not english.get(str(material["nameTextMapHash"])):
        return None
    described = english.get(str(material.get("typeDescTextMapHash"))) or ""
    if described == "Test Package":
        return None
    if described == "Character Level-Up Material":
        # Only the weekly bosses' have five stars.
        return "weekly_bosses" if material.get("rankLevel") == 5 else "bosses"
    if described.startswith("Local Specialty"):
        return "specialties"
    typed = (material.get("materialType") or "").removeprefix("MATERIAL_")
    return DESCRIBED.get(described) or TYPED.get(typed)


def drops(game, items):
    """Groups of items of the same enemies, with the numbers of these enemies."""
    rewards = {
        reward["id"]: [item["id"] for item in reward["previewItems"] if item.get("id")]
        for reward in game.read(REWARDS)
        if "id" in reward
    }
    looks = {monster["id"]: monster.get("describeId") for monster in game.read(MONSTERS)}
    dropped = {}
    for entry in game.read(HANDBOOK):
        found = {looks.get(monster) for monster in entry["monsterIdList"]} - {None, 0}
        for item in rewards.get(entry.get("rewardPreviewId"), []):
            if items.get(item, {}).get("kind") == "enemies":
                dropped.setdefault(item, set()).update(found)
    groups = {}
    for item, found in sorted(dropped.items()):
        groups.setdefault(frozenset(found), []).append(item)
    return [
        {"items": group, "enemies": sorted(id_ for id_, look in looks.items() if look in found)}
        for found, group in groups.items()
    ]


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [FILE, HANDBOOK, REWARDS, MONSTERS, *text_files(["en"])]) as game:
        materials, english = game.read(FILE), game.text("en")
        items, counts = {}, {}
        for m in sorted(materials, key=lambda m: m["id"]):
            if found := kind(m, english):
                items[m["id"]] = {"kind": found, "stars": m.get("rankLevel", 1)}
                counts[found] = counts.get(found, 0) + 1
        groups = drops(game, items)
    rows = ",\n".join(f'"{id_}":{json.dumps(item, separators=(",", ":"))}' for id_, item in items.items())
    write("materials.json", [f'{{"commit":"{game.commit}","items":{{\n{rows}\n}}}}'])
    write("drops.json", [json.dumps(groups, separators=(",", ":"))])
    print(counts, f"{len(groups)} groups of drops")


if __name__ == "__main__":
    main()
