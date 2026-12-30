#!/usr/bin/env python3
"""Builds data/quests.json and data/<language>/quests.json.

    python3 tools/build_quests.py [commit]

quests.json: [numbers, kind, region, chapter, start, before, rank, waits, primogems, over,
character]. Several numbers when quests of the same region have the same title: the game gives one
of them, or the same one again. The World Quests of a character have kinds of their own. Regions are
the game's cities, 0 elsewhere. The start is [scene, x, height, z], or null: where the game
sends the player for the first step, only for the worlds of the official map. `before`: the
quests to do first that the data tells; the game's own conditions are not in it. `rank`: the
Adventure Rank of the chapter, or 0. `waits`: the steps with nothing for the player to do.
`over`: of a past event, see `over`. `character`: the one to own, then its level or 0, or null.

Left out: hidden quests, commissions, those of events, that most players can no longer do, and
hangouts, that the game does not send with the other quests.
"""

import json
import math
import re
import sys
import tomllib
from pathlib import Path

from build_achievements import clean
from build_teleports import SCENES
from build_zones import city_name_key
from source import LANGUAGES, source, text_files, write

QUESTS = "ExcelBinOutput/MainQuestExcelConfigData.json"
REWARDS = "ExcelBinOutput/RewardExcelConfigData.json"
CHAPTERS = "ExcelBinOutput/ChapterExcelConfigData.json"
CITIES = "ExcelBinOutput/CityConfigData.json"
# The mark over a quest to accept, then the steps of each quest, then where people stand.
MARKS = "BinOutput/WQAcceptHintMark/WQAcceptHintMark.json"
STEPS = "BinOutput/QuestBrief/"
QUEST = "BinOutput/Quest/"
PEOPLE = {
    "BinOutput/Scene/SceneNpcBorn/": "scene{}_npcborn.json",
    "BinOutput/Scene/SceneNpcBornNoGroup/": "scene{}_npcborn_nogroup.json",
}
TABLES = "ExcelBinOutput/"
# The tables of events that name quests, then those of what stays in the game.
EVENTS = re.compile("Activity|^SeaLamp|^LunaRite")
LASTING = re.compile(
    "^(AnecdoteSLTActivity|DungeonPass|GCGQuestLevel|HandbookQuestGuide|MarionetteTeaTimeQuest"
    "|OfferingQuest|OpenState|Reputation|SnezBook|SubQuestCatalog|Tribal)"
)
TABLES_READ = [
    f"{TABLES}{name}*.json"
    for name in "*Activity SeaLamp LunaRite DungeonPass GCGQuestLevel HandbookQuestGuide OpenState "
    "MarionetteTeaTimeQuest OfferingQuest Reputation SnezBook SubQuestCatalog Tribal".split()
]
# Numbers of these tables that only look like those of a step.
OWN_NUMBERS = re.compile("(^|\\.)(id|condId|watcherId|rewardId)$")
POINTS = Path(__file__).resolve().parent.parent / "config" / "quest_points.toml"

WAITS = {"QUEST_CONTENT_TIME_VAR_PASS_DAY", "QUEST_CONTENT_QUEST_STATE_EQUAL"}
KINDS = {None: "archon", "LQ": "story", "WQ": "world"}
# Given again every week, or of an event.
PASSING = {"MAINQUEST_TAG_REPUTATION", "MAINQUEST_TAG_ACTIVITY"}
PRIMOGEM = 201
# The first two digits of a World Quest's number go with a region: checked on the places of
# the 531 quests of quest_points.toml, 7.3. The few that differ come after.
REGIONS = {"70": 1, "71": 2, "72": 3, "73": 4, "74": 5, "75": 6, "76": 7, "77": 8}
REGIONS |= {"20": 1, "21": 2, "22": 3, "41": 2}
ELSEWHERE = {
    **dict.fromkeys([418, 467, 469, 470, 71012], 1),
    **dict.fromkeys([70050, 70815, 70822, 70823, 72802], 2),
    40060: 3,
    **dict.fromkeys([70100, 74667], 8),
}
# Nothing in the tables says it: the end of the event Of Drink A-Dreaming, then "Gliding Training at
# Windrise", a test of Amber's story.
PAST = {70510, 482}
# What to do first, by quest.
FIRST = f"{TABLES}MainQuestFmtQuestRelateExcelConfigData.json"
AVATARS = f"{TABLES}AvatarExcelConfigData.json"
ITEMS = f"{TABLES}MaterialExcelConfigData.json"
# The quests that need a character. The game keeps the names of some fields to itself: the level is
# the one that its own text gives, "Lv. 70 or higher".
WITCHES = f"{TABLES}AvatarEnhanceTopicExcelConfigData.json"
WITCHES_LEVEL = "OJCKEJLDJPP"
# Which quest opens the others, by theme.
WITCHES_FIRST = f"{TABLES}AvatarEnhanceOverallExcelConfigData.json"
THEME = "GHAIHBIFMPG"
THEMES = {"Hexenzirkel": "homework", "Aquarium": "revelation"}
NATURALIST = f"{TABLES}NaturalistHandBookExcelConfigData.json"
TEA = f"{TABLES}MarionetteTeaTimeOverallExcelConfigData.json"
# In the English name of a chapter: hangouts, and quests of the developers.
NOT_SENT = re.compile("Hangout|Beta Testing")
# How far apart, in metres, the places of the same person may be to know where they are.
STILL = 30


def region(quest):
    number = str(quest)
    known = ELSEWHERE.get(quest)
    return known or (REGIONS.get(number[:2], 0) if len(number) == 5 else 0)


def linked():
    """The quests of the points of the official map: shown even when they look like the others."""
    found = set()
    for scene in tomllib.loads(POINTS.read_text("utf-8")).values():
        for some in (some for point in scene.values() for some in point):
            found |= set(some) if isinstance(some, list) else {some}
    return found


def position(value):
    """The only thing with coordinates: the names of the fields change with each version."""
    found = [v for v in value.values() if isinstance(v, dict) and {"x", "z"} <= v.keys()]
    return [found[0].get(axis, 0) for axis in "xyz"] if len(found) == 1 else None


def people(game):
    """By scene and number, where each person can stand."""
    places = {}
    for scene in SCENES:
        for folder, name in PEOPLE.items():
            path = folder + name.format(scene)
            if not (game.root / path).exists():
                continue
            lists = [v for v in game.read(path).values() if isinstance(v, list)]
            for person in (p for some in lists for p in some):
                if at := person.get("pos"):
                    at = [at.get(axis, 0) for axis in "xyz"]
                    places.setdefault((scene, person.get("configId")), []).append(at)
    return places


def place(guide, places):
    """Where the game sends the player: scene, then coordinates."""
    params = [str(p) for p in guide.get("param", [])]
    scene = guide.get("guideScene")
    match guide["type"]:
        case "QUEST_GUIDE_LOCATION" if params:
            if found := re.match(r"\[?(\d+)(?:_\d+)?:([^\]]+)", params[0]):
                numbers = found[2].split(",")
                if len(numbers) >= 3:
                    return int(found[1]), [float(n) for n in numbers[:3]]
        case "QUEST_GUIDE_GADGET":
            for param in params:
                if re.fullmatch(r"-?[\d.]+:-?[\d.]+:-?[\d.]+", param):
                    return scene, [float(n) for n in param.split(":")]
        case "QUEST_GUIDE_NPC" if params and params[0].isdigit():
            found = places.get((scene, int(params[0])), [])
            if found and all(math.dist(found[0], at) <= STILL for at in found):
                return scene, found[0]
    return None


def start(quest, game, marks, places):
    mark = marks.get(str(quest))
    if mark and mark.get("sceneID") in SCENES and (at := position(mark)):
        return [mark["sceneID"], *map(round, at)]
    path = f"{STEPS}{quest}.json"
    if not (game.root / path).exists():
        return None
    steps = game.read(path).get("subQuests", [])
    steps.sort(key=lambda s: (s.get("order", 0), s["subId"]))
    guides = (s["guide"] for s in steps if s.get("guide", {}).get("type"))
    # The steps after are too far from the start.
    guide = next(guides, None)
    found = guide and place(guide, places)
    if not found or found[0] not in SCENES:
        return None
    return [found[0], *map(round, found[1])]


def reaches(following, quest, wanted):
    """Whether the quests that follow this one lead there."""
    seen, left = set(), [quest]
    while left:
        for after in following.get(left.pop(), []):
            if after == wanted:
                return True
            if after not in seen:
                seen.add(after)
                left.append(after)
    return False


def steps(game, quest):
    path = f"{QUEST}{quest}.json"
    return game.read(path).get("subQuests", []) if (game.root / path).exists() else []


def waits(game, quest):
    """The steps that end by themselves, the next day or with another step."""
    for step in steps(game, quest):
        kinds = {wanted.get("type") for wanted in step.get("finishCond", [])}
        if kinds and kinds <= WAITS:
            yield step["subId"]


def primogems(quest, rewards):
    """Those of the quest alone. The game gives one of the rewards when there are several. Since
    7.0, the list is often left out, but the number of the reward still follows the one of the
    quest, as for 1216 of the 1233 quests that have a list."""
    given = (
        sum(item.get("itemCount", 0) for item in rewards.get(n, []) if item.get("itemId") == PRIMOGEM)
        for n in quest.get("rewardIdList") or [quest["id"] + 100000]
    )
    return max(given, default=0)


def day_before(game, quest, known):
    """The quests to have finished the day before."""
    for step in steps(game, quest):
        for wanted in step.get("finishCond", []):
            if wanted.get("type") == "QUEST_CONTENT_TIME_VAR_PASS_DAY":
                number = wanted["param"][0]
                yield number if number in known else number // 100


def before(game, quests, marks, shown):
    """By quest, those to do first. Checked on the order in which an account received them: 466
    of 472 links. Left out, too often wrong there: the previous chapter, the dialogues, the
    quests named by the steps, the order of the numbers."""
    known = {quest["id"] for quest in quests}
    following = {q["id"]: [i for i in q.get("suggestTrackMainQuestList", []) if i] for q in quests}
    leading = {}
    for quest in shown:
        for after in following[quest]:
            if after in shown and not reaches(following, after, quest):
                leading.setdefault(after, set()).add(quest)
    # With several, they are side quests that send the player back to the main one.
    found = {quest: some for quest, some in leading.items() if len(some) == 1}
    for quest in shown:
        some = found.setdefault(quest, set())
        some |= set(day_before(game, quest, known))
        groups = marks.get(str(quest), {}).get("condition", [])
        # Several groups are alternatives.
        for wanted in groups[0] if len(groups) == 1 else []:
            if wanted.get("type") == "QUEST_COND_STATE_EQUAL" and wanted["param"][1] == 3:
                some.add(wanted["param"][0] // 100)
    return {quest: some & shown - {quest} for quest, some in found.items()}


def numbers(value, path=""):
    """Those of a table, with the names of the fields that lead there."""
    if isinstance(value, dict):
        for name, some in value.items():
            yield from numbers(some, f"{path}.{name}")
    elif isinstance(value, list):
        for some in value:
            yield from numbers(some, path)
    elif "Hash" not in path and not OWN_NUMBERS.search(path):
        for number in re.findall(r"\d+", str(value)):
            yield path, int(number)


def named_by(game, pattern, known):
    """The quests that these tables name, or one of their steps."""
    found = set()
    for path in sorted((game.root / TABLES).glob("*.json")):
        if not pattern.search(path.name) or (pattern is EVENTS and LASTING.search(path.name)):
            continue
        for field, number in numbers(json.loads(path.read_text("utf-8"))):
            if number // 100 in known:
                found.add(number // 100)
            elif number in known and "quest" in field.lower():
                found.add(number)
    return found


def after_event(game, quests):
    """The quests that come after one that the game marks as of an event."""
    of_event = {
        q["id"]
        for q in quests
        if q.get("activityId") or q.get("mainQuestTag") == "MAINQUEST_TAG_ACTIVITY"
    }
    # The field without a readable name: several quests, to finish first.
    for row in game.read(FIRST):
        if of_event & set(row.get("MBMBIAELMGP", [])):
            yield row["mainQuestID"]


def characters(game, text):
    """By quest, its kind, then the character to own with its level or 0, or null."""
    found = {q["guideQuestId"] // 100: (THEMES[q[THEME]], None) for q in game.read(WITCHES_FIRST)}
    for row in game.read(WITCHES):
        character = [row["avatarId"], row[WITCHES_LEVEL]]
        found[row["questId"] // 100] = THEMES[row[THEME]], character
    for row in game.read(NATURALIST):
        steps = (n for path, n in numbers(row) if n > 1000000 and n != row["avatarId"])
        found |= {n // 100: ("naturalist", [row["avatarId"], 0]) for n in steps}
    # The tea parties have an item for which only the name says whose it is.
    names = {a["id"]: text.get(str(a["nameTextMapHash"])) for a in game.read(AVATARS)}
    items = {i["id"]: text.get(str(i["nameTextMapHash"]), "") for i in game.read(ITEMS)}
    for row in game.read(TEA):
        item = items[row["itemId"]]
        owner = min(a for a, name in names.items() if name and item.startswith(f"{name}'s "))
        found |= {n // 100: ("tea_party", [owner, 0]) for _, n in numbers(row) if n > 1000000}
    return found


def over(game, quests, listed, titles, points):
    """The World Quests of past events that the game does not mark as such: an event or one of its
    quests names them, nothing that stays in the game does, and they are not on the official map. The quests of a
    chapter stay, unless it has several and all of them are of an event."""
    # The oldest numbers are short, and look like others.
    known = {q["id"] for q in listed if KINDS[q.get("type")] == "world" and q["id"] >= 10000}
    found = named_by(game, EVENTS, known) | (known & set(after_event(game, quests)))
    found -= named_by(game, LASTING, known) | points
    chapters = {}
    for quest in listed:
        chapters.setdefault(titles.get(quest.get("chapterId")), set()).add(quest["id"])
    for chapter, some in chapters.items():
        if chapter and not (len(some) > 1 and some <= found):
            found -= some
    return found


def shown(quest, named, points):
    if quest.get("showType") == "QUEST_HIDDEN" or not named or quest.get("type") not in KINDS:
        return False
    passing = quest.get("activityId") or quest.get("mainQuestTag") in PASSING
    return quest["id"] in points or not (passing or quest.get("repeatable"))


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    paths = [QUESTS, REWARDS, CHAPTERS, CITIES, MARKS, STEPS, QUEST, *PEOPLE, *TABLES_READ]
    paths += [FIRST, AVATARS, ITEMS, WITCHES, WITCHES_FIRST, NATURALIST, TEA]
    with source(commit, paths + text_files()) as game:
        texts = {language: game.text(language) for language in LANGUAGES}
        chapters = {c["id"]: c for c in game.read(CHAPTERS)}
        marks, places, points = game.read(MARKS), people(game), linked()

        def title(quest, language="en"):
            return clean(texts[language].get(str(quest["titleTextMapHash"]), ""), "")

        def not_sent(quest):
            chapter = chapters.get(quest.get("chapterId"), {})
            names = (chapter.get(f"chapter{part}TextMapHash") for part in ("Num", "Title"))
            return any(NOT_SENT.search(texts["en"].get(str(name), "")) for name in names)

        cities = {c["cityId"]: c for c in game.read(CITIES)}
        city = city_name_key(cities.values(), texts["en"])
        def is_shown(quest):
            named = all(title(quest, language) for language in LANGUAGES)
            return shown(quest, named, points) and not not_sent(quest)

        quests = game.read(QUESTS)
        rewards = {r["rewardId"]: r["rewardItemList"] for r in game.read(REWARDS)}
        listed = [quest for quest in quests if is_shown(quest)]
        first = before(game, quests, marks, {quest["id"] for quest in listed})
        # The same title can have several numbers.
        titles = {n: texts["en"].get(str(c["chapterTitleTextMapHash"])) for n, c in chapters.items()}
        past = over(game, quests, listed, titles, points) | PAST
        needed = characters(game, texts["en"])
        rows, same = [], {}
        for quest in listed:
            number, chapter = quest["id"], quest.get("chapterId", 0)
            kind, character = needed.get(number, (KINDS[quest.get("type")], None))
            # The other kinds are in the order of their chapters.
            where = region(number) if kind == "world" else 0
            at = start(number, game, marks, places)
            if row := same.get((kind, where, title(quest))):
                row[0].append(number)
                row[4] = row[4] or at
                row[5] = sorted({*row[5], *first[number]} - {*row[0]})
                row[7] += waits(game, number)
                row[8] = max(row[8], primogems(quest, rewards))
                row[9] &= number in past
                continue
            row = [[number], kind, where, chapter if chapter in chapters else 0, at]
            row += [sorted(first[number]), chapters.get(chapter, {}).get("needPlayerLevel", 0)]
            row += [list(waits(game, number)), primogems(quest, rewards)]
            row += [number in past, character]
            same[kind, where, title(quest)] = row
            rows.append((row, quest))

        def order(both):
            row, quest = both
            numbers, _, where, chapter, *_ = row
            return where == 0, where, chapter == 0, chapter, quest.get("series", 0), numbers[0]

        rows.sort(key=order)
        for language in LANGUAGES:
            text = texts[language]

            def words(hash_):
                return clean(text.get(str(hash_), ""), "")

            used = {row[3] for row, _ in rows if row[3]}
            names = {
                "regions": {r: words(cities[r][city]) for r in sorted(set(REGIONS.values()))},
                "quests": {
                    row[0][0]: [title(q, language), words(q["descTextMapHash"])] for row, q in rows
                },
                "chapters": {
                    c: [words(chapters[c][f"chapter{part}TextMapHash"]) for part in ("Num", "Title")]
                    for c in sorted(used)
                },
            }
            write("quests.json", [json.dumps(names, ensure_ascii=False, separators=(",", ":"))], language)
            left = [t for some in names["quests"].values() for t in some if re.search(r"[{}<>#$]", t)]
            print(language, "markup left:", len(left), left[:8])
    write("quests.json", [json.dumps([row for row, _ in rows], separators=(",", ":"))])
    for kind in sorted({row[1] for row, _ in rows}):
        some = [row for row, _ in rows if row[1] == kind]
        print(kind, len(some), "of which", sum(row[4] is not None for row in some), "with a start,",
              sum(bool(row[5]) for row in some), "after another")


if __name__ == "__main__":
    main()
