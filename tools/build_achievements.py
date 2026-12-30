#!/usr/bin/env python3
"""Builds data/achievements.json and data/<language>/achievements.json.

    python3 tools/build_achievements.py [commit]
"""

import json
import re
import sys

from source import DATA, LANGUAGES, source, text_files

FILES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in ("Achievement", "AchievementGoal", "Reward")
}
PRIMOGEM = 201


def clean(text, progress):
    """Strips the game's markup, in the masculine form like the rest of the application."""
    text = text.removeprefix("#").replace("{param0}", str(progress)).replace("\\n", " ")
    text = re.sub(r"\{F#[^}]*\}|\{NON_BREAK_SPACE\}|<[^>]+>", "", text)
    text = re.sub(r"\{(?:M#)([^}]*)\}", r"\1", text)
    return " ".join(text.split())


def quests(achievement):
    """The numbers of the quests that give it. A step has the number of its quest, then two digits."""
    trigger = achievement.get("triggerConfig", {})
    kind = trigger.get("triggerType", "")
    if not kind.startswith(("TRIGGER_FINISH_QUEST_", "TRIGGER_FINISH_PARENT_QUEST_")):
        return []
    numbers = [int(n) for p in trigger["paramList"] for n in p.split(",") if n]
    return sorted({n if "PARENT" in kind else n // 100 for n in numbers})


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [*FILES.values(), *text_files()]) as game:
        t = {name: game.read(path) for name, path in FILES.items()}
        texts = {language: game.text(language) for language in LANGUAGES}
        commit = game.commit

    rewards = {r["rewardId"]: r["rewardItemList"] for r in t["Reward"]}
    achievements = sorted(
        (a for a in t["Achievement"] if not a.get("isDisuse")), key=lambda a: a.get("orderId", 0)
    )
    # The first group has ID 0, which the game omits.
    used = {a.get("goalId", 0) for a in achievements}
    goals = sorted(t["AchievementGoal"], key=lambda g: g["orderId"])
    goals = [g for g in goals if g.get("id", 0) in used]
    out = {
        "commit": commit,
        "goals": [{"id": g.get("id", 0), "icon": g["iconPath"]} for g in goals],
        "achievements": [
            {
                "id": a["id"],
                "goal": a.get("goalId", 0),
                "progress": a["progress"],
                "primogems": sum(
                    i.get("itemCount", 0)
                    for i in rewards.get(a["finishRewardId"], [])
                    if i.get("itemId") == PRIMOGEM
                ),
                "quests": quests(a),
                "previous": a.get("preStageAchievementId", 0),
            }
            for a in achievements
        ],
    }
    (DATA / "achievements.json").write_text(json.dumps(out, separators=(",", ":")) + "\n")
    for language, text in texts.items():
        names = {
            "goals": {g.get("id", 0): clean(text[str(g["nameTextMapHash"])], 0) for g in goals},
            "achievements": {
                a["id"]: [
                    clean(text.get(str(a[key]), ""), a["progress"])
                    for key in ("titleTextMapHash", "descTextMapHash")
                ]
                for a in achievements
            },
        }
        path = DATA / language / "achievements.json"
        path.write_text(json.dumps(names, ensure_ascii=False, separators=(",", ":")) + "\n", "utf-8")
        left = [v for v in names["achievements"].values() if re.search(r"[{}<>#]", "".join(v))]
        print(language, len(names["achievements"]), "achievements, markup left:", left[:8])
    print(len(out["goals"]), "groups,", sum(a["primogems"] for a in out["achievements"]), "primogems")


if __name__ == "__main__":
    main()
