#!/usr/bin/env python3
"""Builds data/teleports.json, the places to teleport to, and data/gathers.json, the
objects of the game that give each material.

    python3 tools/build_teleports.py [commit]

teleports.json: by scene, [number, kind, x, height, z]. The game tells which numbers are
unlocked. Kinds: statue, waypoint, domain, special. Many domains are only for a quest, and
special points for an event: the official map tells which ones stay.
"""

import json
import sys

from source import source, write

# Those that the official map draws, see `MAPS` in crates/aaru-core/src/map.rs.
SCENES = [3, 5, 6, 11, 101, 102, 103]
POINTS = "BinOutput/Scene/Point/scene{}_point.json"
GATHERS = "ExcelBinOutput/GatherExcelConfigData.json"


def kind(point):
    match point.get("$type"), point.get("type"):
        case "SceneTransPoint", None:
            return "waypoint"
        case "SceneTransPoint", "TOWER":
            return "statue"
        case "DungeonEntry", _:
            return "domain"
        case "VirtualTransPoint", _ if point.get("mapVisibility") != "Never":
            return "special"
    return None


def places(points):
    for number, point in sorted(points.items(), key=lambda p: int(p[0])):
        if found := kind(point):
            at = [round(point.get("pos", {}).get(axis, 0)) for axis in "xyz"]
            yield [int(number), found, *at]


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [*(POINTS.format(s) for s in SCENES), GATHERS]) as game:
        scenes = {s: list(places(game.read(POINTS.format(s))["points"])) for s in SCENES}
        gathers = game.read(GATHERS)
    write("teleports.json", [json.dumps(scenes, separators=(",", ":"))])
    # Object of the game, then what it gives.
    items = {g["gadgetId"]: g["itemId"] for g in gathers if g.get("itemId")}
    write("gathers.json", [json.dumps(dict(sorted(items.items())), separators=(",", ":"))])
    print({s: len(p) for s, p in scenes.items()}, len(items), "objects to gather")


if __name__ == "__main__":
    main()
