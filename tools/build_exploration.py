#!/usr/bin/env python3
"""Builds data/exploration.json: exploration points to reach per area.

    python3 tools/build_exploration.py [commit]

Same source as build_zones.py. Names come from zones.toml.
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
    # In game order: by region, then by area.
    order = [a for c in cities for a in c.get("areaIdVec", [])]
    order += [a for a in totals if a not in order]
    areas = [{"id": a, "total": totals[a]} for a in order if totals.get(a)]
    write("exploration.json", [json.dumps(areas, separators=(",", ":"))])
    print(f"{len(areas)} areas")


if __name__ == "__main__":
    main()
