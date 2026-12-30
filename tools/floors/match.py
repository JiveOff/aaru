#!/usr/bin/env python3
"""Pairs the game's floors with the plans of the official map, for config/floors.toml.

    python3 tools/floors/match.py

Run after a game update that adds floors. Prints the pairs that are missing from
config/floors.toml, to check before adding them: a pair by name is nearly always right, one by
place alone is to be looked at on the map.
"""

import json
import re
import sys
import tomllib
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from source import DATA, source, text_files  # noqa: E402

SITE = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v2/map/point_group"
FLOORS = "ExcelBinOutput/MapLayerFloorExcelConfigData.json"
# Scene of the game: map of the site, then `scale` and `shift` of `MAPS` in crates/aaru-core/src/map.rs.
MAPS = {
    3: (2, (0.9994, 0.9997), (-752.4, 2325.2)),
    11: (34, (0.9984, 1.0122), (3993.6, 1477.9)),
    101: (36, (1.0015, 1.0043), (-152.6, 235.4)),
    102: (40, (0.574, 0.5753), (3973.5, -353.3)),
    103: (37, (0.949, 0.951), (394.9, 158.1)),
}
SAME = 0.4


def plans():
    for scene, (number, *_) in MAPS.items():
        url = f"{SITE}?map_id={number}&app_sn=ys_obc&lang=en-us"
        request = urllib.request.Request(url, headers={"User-Agent": "Aaru"})
        for group in json.load(urllib.request.urlopen(request))["data"]["list"]:
            for floor in group["floors"]:
                if (area := floor["overlay"]) and area["url"]:
                    box = [area[k] for k in ("l_x", "l_y", "r_x", "r_y")]
                    yield scene, floor["id"], floor["floor_name"], box


def corners(volume):
    if "ball" in volume:
        x, _, z, r = volume["ball"]
    elif "disc" in volume:
        x, z, r = volume["disc"]
    elif "at" in volume:
        (x, _, z), r = volume["at"], max(volume["half"])
    else:
        return volume["around"]
    return [(x - r, z - r), (x + r, z + r)]


def box(points, scene):
    _, scale, shift = MAPS[scene]
    xs = [shift[0] - scale[0] * z for _, z in points]
    ys = [shift[1] - scale[1] * x for x, _ in points]
    return [min(xs), min(ys), max(xs), max(ys)]


def size(b):
    return max(0, b[2] - b[0]) * max(0, b[3] - b[1])


def shared(a, b):
    both = [max(a[0], b[0]), max(a[1], b[1]), min(a[2], b[2]), min(a[3], b[3])]
    return size(both) if both[2] > both[0] and both[3] > both[1] else 0


def plain(name):
    name = re.sub(r"^L\d - |_[BL]\d$", "", name).lower()
    return re.sub(r"[^a-z0-9]", "", name)


def main():
    with source(None, [FLOORS, *text_files(["en"])]) as game:
        text = game.text("en")
        names = {}
        for floor in game.read(FLOORS):
            words = [text[str(v)] for v in floor.values() if str(v) in text]
            names[floor["id"]] = words
    points = {}
    for layer in json.loads((DATA / "floors.json").read_text("utf-8")):
        found = points.setdefault(layer["floor"], [])
        found += [p for v in layer["volumes"] for p in corners(v)]
    table = tomllib.loads((ROOT / "config/floors.toml").read_text("utf-8"))
    done = {f for scene in table["plans"].values() for floors in scene.values() for f in floors}
    done |= set(table["without"])
    site = list(plans())
    for floor in sorted(points.keys() - done):
        best = []
        for scene, plan, title, area in site:
            here = box(points[floor], scene)
            both = shared(here, area)
            if not both:
                continue
            same = plain(title) in map(plain, names[floor])
            share = both / (size(here) + size(area) - both)
            best.append((same, share, scene, plan, title))
        for same, share, scene, plan, title in sorted(best, reverse=True)[:1]:
            sure = "name " if same else "place" if share > SAME else "?????"
            print(f"{sure} {share:.2f}  [{scene}] {plan} = {floor}  # {names[floor]} -> {title}")
        if not best:
            print(f"none  {floor}  # {names[floor]}")


if __name__ == "__main__":
    main()
