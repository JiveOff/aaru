#!/usr/bin/env python3
"""Builds data/earned.json: the chests that are earned, by group, with their config numbers.

    python3 tools/build_earned.py [commit]

The game's client has no position for any chest, but it names those that get an icon when
they appear or unlock: `mapInstId` there is the config number that the game sends. Checked
on the scene scripts of the first four regions, of which 4,016 chests are placed: 5 of the
669 that are free from the start are named, 91 % of those that start locked and 90 % of those
created later, by a puzzle, a camp or a challenge. Chests under brambles, rocks or ice are not.
"""

import json
import sys

from source import source, write

FOLDER = "BinOutput/LevelDesign/Gadgets/"
# The icon of a chest that appears, and of one that unlocks.
ICONS = {"Normal_Chest_Icon", "ChestUnlock_Icon", "ChestUnlock_Icon_FollowMove"}


def texts(value):
    """Every text under a value: the names of the fields change with each version."""
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for inner in value.values():
            yield from texts(inner)
    elif isinstance(value, list):
        for inner in value:
            yield from texts(inner)


def earned(file):
    """The (group, config) of a file's chests."""
    rows = [row for rows in file.values() if isinstance(rows, list) for row in rows]
    for row in rows:
        if isinstance(row, dict) and "groupId" in row and "mapInstId" in row:
            if not ICONS.isdisjoint(texts(row)):
                yield row["groupId"], row["mapInstId"]


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    groups = {}
    with source(commit, [FOLDER]) as game:
        for path in sorted((game.root / FOLDER).glob("*.json")):
            for group, config in earned(json.loads(path.read_text("utf-8"))):
                groups.setdefault(group, set()).add(config)
    assert len(groups) > 5000, f"only {len(groups)} groups: have the names of the icons changed?"
    out = {str(group): sorted(groups[group]) for group in sorted(groups)}
    write("earned.json", [json.dumps(out, separators=(",", ":"))])
    print(f"{sum(len(c) for c in out.values())} chests in {len(out)} groups")


if __name__ == "__main__":
    main()
