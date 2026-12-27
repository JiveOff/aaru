#!/usr/bin/env python3
"""Génère data/zones.toml depuis les données publiques du jeu.

    python3 tools/build_zones.py [commit]

Source : https://gitlab.com/Dimbreath/animegamedata2 (dernier commit par défaut).
Écrase data/zones.toml : relire le diff après coup si le fichier a été modifié
à la main. Télécharge environ 90 Mo.
"""

import json
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.request import Request, urlopen

API = "https://gitlab.com/api/v4/projects/83871005/repository/commits"
RAW = "https://gitlab.com/Dimbreath/animegamedata2/-/raw"
OUT = Path(__file__).resolve().parent.parent / "data" / "zones.toml"
FILES = [
    "ExcelBinOutput/WorldAreaConfigData.json",
    "ExcelBinOutput/CityConfigData.json",
    "ExcelBinOutput/SceneExcelConfigData.json",
    "TextMap/TextMap_MediumFR.json",
    "TextMap/TextMapFR.json",
]
TEST_CITIES = {9, 99}


def fetch(url):
    request = Request(url, headers={"User-Agent": "zone-table-builder"})
    with urlopen(request, timeout=120) as response:
        return json.load(response)


def city_name_key(cities, text):
    """Le nom du champ est brouillé et change selon les versions : on le
    retrouve grâce à la ville 1, qui s'appelle Mondstadt."""
    first = next(c for c in cities if c["cityId"] == 1)
    keys = [k for k, v in first.items() if isinstance(v, int) and text.get(str(v)) == "Mondstadt"]
    if len(keys) != 1:
        sys.exit(f"champ du nom de ville introuvable : {keys}")
    return keys[0]


def main():
    if len(sys.argv) > 1:
        commit = fetch(f"{API}/{sys.argv[1]}")
    else:
        commit = fetch(f"{API}?per_page=1")[0]
    with ThreadPoolExecutor() as pool:
        areas, cities, scenes, medium, text = pool.map(
            fetch, [f"{RAW}/{commit['id']}/{f}" for f in FILES]
        )
    text = {**medium, **text}

    def name(hash_):
        value = text.get(str(hash_), "").replace("{NON_BREAK_SPACE}", "\u00a0")
        return value.removeprefix("#").strip()

    key = city_name_key(cities, text)
    regions = {
        area: name(c.get(key))
        for c in cities
        if c["cityId"] not in TEST_CITIES
        for area in c["areaIdVec"]
    }

    zones, subzones, skipped = {}, {}, []
    for a in areas:
        label = name(a["areaNameTextMapHash"])
        if a["areaType"] == "LEVEL_1":
            table, id_ = zones, a["areaID1"]
        else:
            table, id_ = subzones, a["areaID2"]
        if a["areaID1"] not in regions or not label:
            skipped.append((a["areaType"], id_))
        elif table.setdefault(id_, (a["areaID1"], label)) != (a["areaID1"], label):
            sys.exit(f"ID en double avec un autre nom : {a['areaType']} {id_}")

    q = lambda s: json.dumps(s, ensure_ascii=False)
    lines = [
        "# Noms des zones. Modifiable à la main ; régénéré par tools/build_zones.py.",
        f"# Source : gitlab.com/Dimbreath/animegamedata2, commit {commit['id']}",
        f"# ({commit['title']})",
        "",
        "# Scènes à nom fixe, prioritaires sur la zone.",
        "[scenes]",
    ]
    for s in sorted(scenes, key=lambda s: s["id"]):
        if s["type"] in ("SCENE_HOME_WORLD", "SCENE_HOME_ROOM"):
            lines.append(f"{s['id']} = {q('Sérénithéière')}")
    lines += ["", "# area_type = 1", "[zones]"]
    for id_, (_, label) in sorted(zones.items()):
        lines.append(f"{id_} = {{ region = {q(regions[id_])}, nom = {q(label)} }}")
    lines += ["", "# area_type = 2", "[sous_zones]"]
    for id_, (_, label) in sorted(subzones.items()):
        lines.append(f"{id_} = {q(label)}")
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{commit['title']} : {len(zones)} zones, {len(subzones)} sous-zones")
    print(f"ignorées (sans nom ou sans région) : {skipped}")


if __name__ == "__main__":
    main()
