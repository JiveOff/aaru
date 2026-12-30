"""Points of World Quests on the official map that `config/quest_points.toml` does not have,
with the quests whose title is in what players wrote about them.

    python3 tools/quests/match.py

Only a guess, to read over before copying a line: a note often names the quests to finish
first, or the whole series. Nothing is written: the notes must not go in the repository.
"""

import json
import re
import sys
import time
import tomllib
import unicodedata
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from source import source, sources, text_files  # noqa: E402

TABLE = Path(__file__).resolve().parents[2] / "config" / "quest_points.toml"
SITE = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc"
# `id` in MAPS, crates/aaru-core/src/map.rs.
MAPS = [2, 7, 9, 34, 36, 37, 40]
# On the site: the group "Experience", and World Quests in it.
GROUP, LABEL = 51, 52
QUESTS = "ExcelBinOutput/MainQuestExcelConfigData.json"
# What comes before a quest to finish first.
BEFORE = re.compile(r"\b(after|requires?|requirements?|complet\w+|finish\w*|once|prerequisite\w*)\b[^.\n]*$")


def ask(path, **query):
    query = "&".join(f"{k}={v}" for k, v in {"app_sn": "ys_obc", "lang": "en-us", **query}.items())
    with urllib.request.urlopen(f"{SITE}/{path}?{query}", timeout=30) as answer:
        return json.load(answer)["data"]


def plain(text):
    text = unicodedata.normalize("NFKD", text)
    text = "".join(c for c in text if not unicodedata.combining(c)).lower().replace("&", "and")
    return " ".join(re.findall(r"[a-z0-9]+", re.sub(r"['’`´]", "", text)))


def titles():
    """Numbers of the quests by title, without those hidden from the journal."""
    with source(sources()["game"]["commit"], [QUESTS, *text_files(["en"])]) as game:
        text = game.text("en")
        found = {}
        for quest in game.read(QUESTS):
            title = plain(text.get(str(quest.get("titleTextMapHash")), ""))
            if quest.get("showType") != "QUEST_HIDDEN" and (" " in title or len(title) > 9):
                found.setdefault(title, []).append(quest["id"])
    return found


def guess(note, known):
    """The titles in the note, the longest first where they overlap."""
    note = f" {plain(note)} "
    taken, found = [], []
    for title in sorted(known, key=len, reverse=True):
        at = note.find(f" {title} ")
        end = at + len(title)
        if at < 0 or any(at < b and a < end for a, b in taken):
            continue
        taken.append((at, end))
        if not BEFORE.search(note[: at + 1]):
            found.append(title)
    return found


def main():
    scenes = tomllib.loads(TABLE.read_text("utf-8")).values()
    table = {int(point) for scene in scenes for point in scene}
    known = titles()
    for number in MAPS:
        points = ask("v3/map/point/list", map_id=number, label_ids=GROUP)["point_list"]
        for point in points:
            if point["label_id"] != LABEL or point["id"] in table:
                continue
            time.sleep(0.2)
            info = ask("v1/map/point/info", map_id=number, point_id=point["id"])["info"]
            found = guess(info["content"], known)
            quests = sorted({quest for title in found for quest in known[title]})
            print(f"{point['id']} = {quests}  # {', '.join(found) or '?'}")
            print(f"    {' '.join(info['content'].split())[:300]}")


if __name__ == "__main__":
    main()
