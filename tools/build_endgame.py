#!/usr/bin/env python3
"""Builds data/endgame.json and data/<language>/endgame.json.

    python3 tools/build_endgame.py [commit]

Spiral Abyss, Imaginarium Theater and Stygian Onslaught: scenes, difficulties and bosses.
Run again on every version: the data includes the upcoming seasons.
"""

import json
import sys

from source import DATA, LANGUAGES, source, text_files

NAMES = (
    "Dungeon TowerFloor TowerLevel LeyLineChallenge LeyLineDifficulty LeyLineLevel "
    "LeyLineLevelConfig Monster MonsterDescribe"
).split()
FILES = {
    n: f"ExcelBinOutput/{n}ExcelConfigData.json" for n in NAMES
}
# English name of the text to pick up in each language.
LABELS = {
    "abyss": "Spiral Abyss",
    "theater": "Imaginarium Theater",
    "stygian": "Stygian Onslaught",
    "wonderland": "Miliastra Wonderland",
    "lobby": "Lobby",
    "chamber": "Floor {0} Chamber {1}",
}
BATTLE = {"en": "Battle {0}", "fr": "Combat {0}"}


def field(rows, test, what):
    """Some field names are obfuscated and change between versions:
    find them by their content."""
    keys = [k for k in rows[0] if all(k in r and test(r[k]) for r in rows)]
    if len(keys) != 1:
        sys.exit(f"field not found: {what} {keys}")
    return keys[0]


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [*FILES.values(), *text_files()]) as game:
        t = {name: game.read(path) for name, path in FILES.items()}
        texts = {language: game.text(language) for language in LANGUAGES}
        commit = game.commit

    dungeons = {d["id"]: d for d in t["Dungeon"]}
    floors = {f["levelGroupId"]: f["floorIndex"] for f in t["TowerFloor"]}
    abyss = {
        dungeons[l["dungeonId"]]["sceneId"]: [floors[l["levelGroupId"]], l["levelIndex"]]
        for l in t["TowerLevel"]
    }
    scenes = lambda kind: sorted(
        {d["sceneId"] for d in t["Dungeon"] if d["type"].startswith(kind)}
    )

    # Boss of a battle: every monster that has its icon.
    icons = {d["id"]: d["icon"] for d in t["MonsterDescribe"] if d.get("icon")}
    names = {d["id"]: d["nameTextMapHash"] for d in t["MonsterDescribe"]}
    monsters = {}
    for m in t["Monster"]:
        if m.get("describeId") in icons:
            monsters.setdefault(icons[m["describeId"]], []).append((m["id"], m["describeId"]))
    configs = {c["id"]: c for c in t["LeyLineLevelConfig"]}
    is_icon = lambda v: isinstance(v, str) and v.startswith("UI_MonsterIcon_")
    icon_key = field(t["LeyLineLevelConfig"], is_icon, "boss icon")
    is_battles = lambda v: isinstance(v, list) and len(v) == 3 and all(x in configs for x in v)
    battles_key = field(t["LeyLineLevel"], is_battles, "battles of the level")
    levels = {l["id"]: l for l in t["LeyLineLevel"]}
    is_date = lambda v: isinstance(v, str) and v[4:5] == "-" and v[10:11] == " "

    difficulty, seasons, titles, bosses = None, [], {}, {}
    for season in t["LeyLineChallenge"]:
        rows = [levels[i] for i in season["levelIdList"]]
        # The game shows enemies one level higher than the table.
        shown = [r["reviseLevel"] + 1 for r in rows]
        if difficulty not in (None, shown):
            sys.exit(f"levels differ between seasons: {difficulty} {shown}")
        difficulty = shown
        ids = []
        for config in rows[-1][battles_key]:
            icon = configs[config][icon_key]
            found = sorted(monsters.get(icon, []))
            ids.append(found[0][0] if found else 0)
            if found:
                bosses[found[0][0]] = {
                    "icon": icon,
                    "monsters": [m for m, _ in found],
                    "name": names[found[0][1]],
                }
            else:
                print("boss not found:", season["scheduleId"], icon)
        start = min(v for v in season.values() if is_date(v))
        seasons.append({"start": start[:10], "bosses": ids})
        titles[start[:10]] = season["challengeNameTextMapHash"]
    seasons.sort(key=lambda s: s["start"])

    out = {
        "commit": commit,
        "abyss": abyss,
        "theater": scenes("DUNGEON_ROLE_COMBAT"),
        "stygian": scenes("DUNGEON_LEY_LINE_CHALLENGE"),
        "levels": difficulty,
        "seasons": seasons,
        "bosses": {k: {"icon": b["icon"], "monsters": b["monsters"]} for k, b in bosses.items()},
    }
    (DATA / "endgame.json").write_text(json.dumps(out, separators=(",", ":")) + "\n")
    english = {v: k for k, v in reversed(list(texts["en"].items()))}
    for language, text in texts.items():
        labels = {k: text[english[v]] for k, v in LABELS.items()}
        labels["battle"] = BATTLE[language]
        labels["difficulties"] = [
            text[str(d["nameTextMapHash"])]
            for d in sorted(t["LeyLineDifficulty"], key=lambda d: d["id"])
        ]
        labels["seasons"] = {k: text[str(v)] for k, v in titles.items()}
        labels["bosses"] = {k: text[str(b["name"])] for k, b in bosses.items()}
        path = DATA / language / "endgame.json"
        path.write_text(json.dumps(labels, ensure_ascii=False, separators=(",", ":")) + "\n", "utf-8")
        print(language, {k: v for k, v in labels.items() if k not in ("bosses", "seasons")}, len(bosses), "bosses")
    print(len(abyss), "chambers,", out["theater"], out["stygian"], difficulty, seasons[-1])


if __name__ == "__main__":
    main()
