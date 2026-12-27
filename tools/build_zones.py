#!/usr/bin/env python3
"""Génère data/<langue>/zones.toml depuis les données publiques du jeu.

    python3 tools/build_zones.py [commit]

Source : voir source.py (dernier commit par défaut).
Écrase ces fichiers : relire le diff après coup s'ils ont été modifiés à la main.
Télécharge environ 180 Mo.
"""

import json
import sys

from source import LANGUAGES, source, text_files, write

TEAPOT = {"en": "Serenitea Pot", "fr": "Sérénithéière"}
DUNGEON = {"en": "Domain", "fr": "Donjon"}
FILES = [
    "ExcelBinOutput/WorldAreaConfigData.json",
    "ExcelBinOutput/CityConfigData.json",
    "ExcelBinOutput/SceneExcelConfigData.json",
]
TEST_CITIES = {9, 99}
ICON = "https://gi.yatta.moe/assets/UI/chapter/UI_ChapterIcon_{}.png"
IMAGES = {
    "Mondstadt": "Mengde",
    "Liyue": "Liyue",
    "Inazuma": "Inazuma",
    "Sumeru": "Sumeru",
    "Fontaine": "Fontaine",
    "Natlan": "Natlan",
    "Nod-Krai": "NodKrai",
    "Snezhnaya": "Snezhnaya",
}


def city_name_key(cities, text):
    """Le nom du champ est brouillé et change selon les versions : on le
    retrouve grâce à la ville 1, qui s'appelle Mondstadt."""
    first = next(c for c in cities if c["cityId"] == 1)
    keys = [k for k, v in first.items() if isinstance(v, int) and text.get(str(v)) == "Mondstadt"]
    if len(keys) != 1:
        sys.exit(f"champ du nom de ville introuvable : {keys}")
    return keys[0]


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, FILES + text_files()) as game:
        tables = [game.read(f) for f in FILES]
        for language in LANGUAGES:
            build(game, language, *tables)


def build(game, language, areas, cities, scenes):
    text = game.text(language)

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
        f"# Source : gitlab.com/Dimbreath/animegamedata2, commit {game.commit}",
        f"# ({game.title})",
        "",
        "# Affiché en donjon.",
        f"donjon = {q(DUNGEON[language])}",
        "",
        "# Scènes à nom fixe, prioritaires sur la zone.",
        "[scenes]",
    ]
    for s in sorted(scenes, key=lambda s: s["id"]):
        if s["type"] in ("SCENE_HOME_WORLD", "SCENE_HOME_ROOM"):
            lines.append(f"{s['id']} = {q(TEAPOT[language])}")
    lines += [
        "",
        "# Région -> lien https de l'image, ou nom d'une image envoyée dans l'application",
        "# Discord (Art Assets).",
        "[images]",
    ]
    lines += [f"{region} = {q(ICON.format(icon))}" for region, icon in IMAGES.items()]
    lines += ["", "# area_type = 1", "[zones]"]
    for id_, (_, label) in sorted(zones.items()):
        lines.append(f"{id_} = {{ region = {q(regions[id_])}, nom = {q(label)} }}")
    lines += ["", "# area_type = 2", "[sous_zones]"]
    for id_, (_, label) in sorted(subzones.items()):
        lines.append(f"{id_} = {q(label)}")
    write("zones.toml", lines, language)
    print(f"{language}, {game.title} : {len(zones)} zones, {len(subzones)} sous-zones")
    print(f"ignorées (sans nom ou sans région) : {skipped}")


if __name__ == "__main__":
    main()
