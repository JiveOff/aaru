#!/usr/bin/env python3
"""Builds data/materials.json: what the inventory can hold, by kind.

    python3 tools/build_materials.py [commit]

Same source as build_zones.py. Overwrites data/materials.json.
"""

import json
import sys

from source import source, text_files, write

FILE = "ExcelBinOutput/MaterialExcelConfigData.json"
# Same names as `Kind` in src/materials.rs, by the English description of the type.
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


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [FILE, *text_files(["en"])]) as game:
        materials, english = game.read(FILE), game.text("en")
    items, counts = {}, {}
    for m in sorted(materials, key=lambda m: m["id"]):
        if found := kind(m, english):
            items[m["id"]] = {"kind": found, "stars": m.get("rankLevel", 1)}
            counts[found] = counts.get(found, 0) + 1
    rows = ",\n".join(f'"{id_}":{json.dumps(item, separators=(",", ":"))}' for id_, item in items.items())
    write("materials.json", [f'{{"commit":"{game.commit}","items":{{\n{rows}\n}}}}'])
    print(counts)


if __name__ == "__main__":
    main()
