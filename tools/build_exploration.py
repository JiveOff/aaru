#!/usr/bin/env python3
"""Génère data/exploration.json : points d'exploration à atteindre par zone.

    python3 tools/build_exploration.py [commit]

Même source que build_zones.py. Les noms viennent de zones.toml.
"""

import json
import sys

from source import source, write

TOTALS = "ExcelBinOutput/ExploreAreaTotalExpExcelConfigData.json"
CITIES = "ExcelBinOutput/CityConfigData.json"


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [TOTALS, CITIES]) as game:
        totals = {t["areaID"]: t["totalExp"] for t in game.read(TOTALS)}
        cities = sorted(game.read(CITIES), key=lambda c: c["cityId"])
    # Dans l'ordre du jeu : par région, puis par zone.
    order = [a for c in cities for a in c.get("areaIdVec", [])]
    order += [a for a in totals if a not in order]
    areas = [{"id": a, "total": totals[a]} for a in order if totals.get(a)]
    write("exploration.json", [json.dumps(areas, separators=(",", ":"))])
    print(f"{len(areas)} zones")


if __name__ == "__main__":
    main()
