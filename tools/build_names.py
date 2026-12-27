#!/usr/bin/env python3
"""Génère data/<langue>/names.toml (personnages, ennemis et équipement) depuis les données du jeu.

    python3 tools/build_names.py [commit]

Même source que build_zones.py. Écrase ces fichiers.
"""

import json
import sys

from source import LANGUAGES, source, text_files, write

FILES = [
    "ExcelBinOutput/AvatarExcelConfigData.json",
    "ExcelBinOutput/MonsterExcelConfigData.json",
    "ExcelBinOutput/MonsterDescribeExcelConfigData.json",
    "ExcelBinOutput/AnimalDescribeExcelConfigData.json",
    "ExcelBinOutput/WeaponExcelConfigData.json",
    "ExcelBinOutput/ReliquarySetExcelConfigData.json",
    "ExcelBinOutput/EquipAffixExcelConfigData.json",
]


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, FILES + text_files()) as game:
        tables = [game.read(f) for f in FILES]
        for language in LANGUAGES:
            build(game, language, *tables)


def build(game, language, avatars, monsters, descriptions, animals, weapons, sets, affixes):
    text = game.text(language)
    # Les animaux ont leur propre table, avec d'autres ID.
    names_of = {d["id"]: d["nameTextMapHash"] for d in [*animals, *descriptions]}

    def table(rows, hash_of):
        for row in sorted(rows, key=lambda r: r["id"]):
            name = text.get(str(hash_of(row)), "").removeprefix("#").strip()
            # Les noms à variables ({...}) ne sont pas affichables tels quels.
            if name and "{" not in name:
                yield f"{row['id']} = {json.dumps(name, ensure_ascii=False)}"

    affix_names = {a["id"]: a["nameTextMapHash"] for a in affixes}
    names = list(table(avatars, lambda a: a["nameTextMapHash"]))
    enemies = list(table(monsters, lambda m: names_of.get(m.get("describeId"))))
    lines = [
        "# Noms affichés par l'application. Régénéré par tools/build_names.py.",
        f"# Source : gitlab.com/Dimbreath/animegamedata2, commit {game.commit}",
        "",
        "[personnages]",
        *names,
        "",
        "[ennemis]",
        *enemies,
        "",
        "[armes]",
        *table(weapons, lambda w: w["nameTextMapHash"]),
        "",
        "[ensembles]",
        *table(
            [{"id": s["setId"], **s} for s in sets],
            lambda s: affix_names.get(s.get("equipAffixId")),
        ),
    ]
    write("names.toml", lines, language)
    print(f"{language} : {len(names)} personnages, {len(enemies)} ennemis")


if __name__ == "__main__":
    main()
