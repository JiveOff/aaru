#!/usr/bin/env python3
"""Builds data/floors.json, the volumes of the floors under the ground (B1, B2...).

    python3 tools/build_floors.py [commit]

A list of layers: {"floor", "level", "priority", "volumes"}. The level is -1 for B1, 2 for L2. The floor numbers are the game's:
config/floors.toml says which plan of the official map each one is. Fields are told by their
shape, as their names change with every version of the game.
"""

import json
import math
import sys

from source import source, write

REGIONS = "BinOutput/MultilayerMapRegion/"
LAYERS = "ExcelBinOutput/MapLayerExcelConfigData.json"
FLOORS = "ExcelBinOutput/MapLayerFloorExcelConfigData.json"
# In degrees. Below, a volume stands straight.
TILT = 0.05


def numbers(point):
    return [point.get(axis, 0) for axis in "xyz"]


def is_point(value):
    return isinstance(value, dict) and value.keys() <= set("xyz")


def rounded(values, digits=1):
    return [round(v, digits) for v in values]


def turned(rot):
    """Unity's order: around y, then x, then z."""
    x, y, z = (math.radians(v) for v in numbers(rot))
    (sx, cx), (sy, cy), (sz, cz) = ((math.sin(v), math.cos(v)) for v in (x, y, z))
    return [
        [cy * cz + sy * sx * sz, -cy * sz + sy * sx * cz, sy * cx],
        [cx * sz, cx * cz, -sx],
        [-sy * cz + cy * sx * sz, sy * sz + cy * sx * cz, cy * cx],
    ]


def volume(item):
    shape, at, rot = item["shape"], numbers(item["pos"]), item.get("rot", {})
    radius, height = shape.get("radius", 0), shape.get("height", 0) / 2
    if "radius" in shape and "height" not in shape:
        return {"ball": rounded([*at, radius])}
    round_ = "radius" in shape
    x, z = (radius, radius) if round_ else (shape["width"] / 2, shape["length"] / 2)
    tilted = any(min(a := rot.get(axis, 0) % 360, 360 - a) > TILT for axis in "xz")
    way = turned(rot)
    if tilted:
        axes = [round(v, 4) for row in way for v in row]
        return {"at": rounded(at), "axes": axes, "half": rounded([x, height, z]), "round": round_}
    level = rounded([at[1] - height, at[1] + height])
    if round_:
        return {"y": level, "disc": rounded([at[0], at[2], radius])}
    corners = [(-x, -z), (x, -z), (x, z), (-x, z)]
    place = lambda a, b: [
        at[0] + way[0][0] * a + way[0][2] * b,
        at[2] + way[2][0] * a + way[2][2] * b,
    ]
    return {"y": level, "around": [rounded(place(*c)) for c in corners]}


def prism(item):
    """A polygon, and two corners of the box around it."""
    around = next((v for v in item.values() if isinstance(v, list) and len(v) > 2), None)
    ends = [numbers(v)[1] for v in item.values() if is_point(v)]
    if around is None or len(ends) != 2:
        return None
    around = [rounded([p.get("x", 0), p.get("z", 0)]) for p in around]
    return {"y": rounded(sorted(ends)), "around": around}


def volumes(layer):
    for items in layer.values():
        for item in items if isinstance(items, list) else []:
            if found := volume(item) if "shape" in item else prism(item):
                yield found


def level(floor):
    """The only small number that is not the floor's group."""
    numbers = (v for k, v in floor.items() if k != "id" and isinstance(v, int))
    return next((v for v in numbers if 0 < abs(v) < 20 and v != floor["id"] // 100), 0)


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [REGIONS, LAYERS, FLOORS]) as game:
        known = {f["id"]: level(f) for f in game.read(FLOORS)}
        floors = {}
        for layer in game.read(LAYERS):
            others = (v for k, v in layer.items() if k != "id")
            floors[layer["id"]] = next(v for v in others if v in known)
        found = []
        for file in sorted((game.root / REGIONS).glob("*.json")):
            layers = next(v for v in game.read(file).values() if isinstance(v, list))
            for layer in layers:
                number = next(v for v in layer.values() if isinstance(v, int) and v in floors)
                if shapes := list(volumes(layer)):
                    floor = floors[number]
                    row = {"floor": floor, "level": known[floor]}
                    row |= {"priority": layer.get("priority", 0), "volumes": shapes}
                    found.append(row)
    found.sort(key=lambda row: (row["floor"], -row["priority"]))
    assert len(found) > 400, "the game's files have changed"
    lines = ",\n".join(json.dumps(row, separators=(",", ":")) for row in found)
    write("floors.json", [f"[\n{lines}\n]"])
    print(len(found), "layers of", len({row["floor"] for row in found}), "floors")


if __name__ == "__main__":
    main()
