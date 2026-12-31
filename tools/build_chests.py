#!/usr/bin/env python3
"""Builds data/chests.json: the objects of the game that are chests, by kind.

    python3 tools/build_chests.py [commit]

The game also calls "chest" what is searched or picked up: only the names below count.
"""

import json
import re
import sys

from source import source, text_files, write

GADGETS = "ExcelBinOutput/GadgetExcelConfigData.json"
# The name shown in game. It wins over the level: some chests of level 4 are Luxurious or Remarkable.
NAMES = {
    "Common Chest": "common",
    "Exquisite Chest": "exquisite",
    "Precious Chest": "precious",
    "Luxurious Chest": "luxurious",
    "Remarkable Chest": "remarkable",
}
# For old chests, which have no name. A level 3 is only found on them.
LEVELS = {"1": "common", "2": "exquisite", "3": "precious", "4": "precious", "5": "luxurious"}
CHEST = re.compile(r"SceneObj_(?:Essence)?Chest_(?!Test|Drop).*Lv(\d)")
# One by region. The junk ones are the wood and the stone pile: five of the latter, seen in Sumeru,
# are 2 to 7 m from a "Stone Pile Mora Chest" of the official map.
# The search points on water are the floating crates, "Wooden Mora Chest" there.
MORA = re.compile(r"(?:Crude|Junk)Chest_\d+$|SearchPoint_OnWater$")
# What their kind is on the map is not known.
OTHER = re.compile(r"SceneObj_Chest_(Relic\d*|Hero\w*|Calibur\w*|Carlibur\w*|TreasureMap)$")


def kind(name, shown):
    if level := CHEST.match(name):
        return NAMES.get(shown) or LEVELS.get(level[1])
    if MORA.search(name):
        return "mora"
    return "other" if OTHER.match(name) else None


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [GADGETS, *text_files(["en"])]) as game:
        text = game.text("en")
        gadgets = [g for g in game.read(GADGETS) if g.get("type") == "Chest"]
    kinds = {k: [] for k in (*NAMES.values(), "mora", "other")}
    for gadget in sorted(gadgets, key=lambda g: g["id"]):
        shown = text.get(str(gadget.get("interactNameTextMapHash")))
        if found := kind(gadget.get("jsonName", ""), shown):
            kinds[found].append(gadget["id"])
    write("chests.json", [json.dumps(kinds, separators=(",", ":"))])
    print({k: len(v) for k, v in kinds.items()})


if __name__ == "__main__":
    main()
