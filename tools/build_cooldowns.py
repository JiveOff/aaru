#!/usr/bin/env python3
"""Builds data/cooldowns.json: the effects that start, reset or change a cooldown.

    python3 tools/build_cooldowns.py [commit]

The game reports each step of an effect that it puts on someone. Some of them change a
cooldown as they start, such as the passive of the Sacrificial series. Others come with the
start of a skill, and tell that it was really used. Lists what it leaves out: a change made
elsewhere than at a start, or under a condition that no report tells.

It also gives the cooldown of each skill, in seconds, and whether it is known to start, whole,
as soon as the skill does.
"""

import json
import sys
from collections import Counter

from source import source, write

FOLDERS = [
    f"BinOutput/Ability/Temp/{kind}Abilities/" for kind in ("Avatar", "Equip", "Team", "Gadget")
]
SKILLS = "ExcelBinOutput/AvatarSkillExcelConfigData.json"
SLOTS = {2: "skill", 5: "burst"}
ACTION = "ModifyAvatarSkillCD"
START = "AvatarSkillStart"
# They only leave out a cooldown that is already over, or a passive whose amount is then zero.
HARMLESS = {"BySkillReady", "ByUnlockTalentParam"}


def actions(part, kind=ACTION):
    if isinstance(part, dict):
        if part.get("$type") == kind:
            yield part
        for value in part.values():
            yield from actions(value, kind)
    elif isinstance(part, list):
        for value in part:
            yield from actions(value, kind)


def conditions(action):
    for test in action.get("predicates", []):
        inner = test.get("predicates", []) if test["$type"] == "ByNot" else [test]
        yield from (part["$type"] for part in inner)


def change(action):
    """`None` if the report is not enough to tell it."""
    tests = set(conditions(action))
    amount = action.get("cdDelta")
    sure = tests <= HARMLESS and ("ByUnlockTalentParam" not in tests or amount is not None)
    slots = [SLOTS[slot] for slot in action.get("skillSlot", []) if slot in SLOTS]
    if not sure or not (action.get("skillID") or slots):
        return None
    if action.get("target", "Caster") != "Caster":
        return None
    found = {"skill": action["skillID"]} if "skillID" in action else {"slots": slots}
    if "target" in action:
        found["caster"] = True
    if amount is not None:
        return found | {"seconds": amount if isinstance(amount, list) else [amount]}
    ratio = action.get("cdRatio")
    return found | {"ratio": ratio} if isinstance(ratio, float) else None


def started(actions):
    """The skills that always start there, with their whole cooldown."""
    return [
        {"skill": a["skillID"], "start": True}
        for a in actions
        if a.get("$type") == START
        and "skillID" in a
        and a.get("cdRatio", 1.0) == 1.0
        and not a.get("predicates")
    ]


def put(part):
    """The names of the steps that `part` gives or takes away."""
    if isinstance(part, dict):
        if "modifierName" in part:
            yield part["modifierName"]
        for value in part.values():
            yield from put(value)
    elif isinstance(part, list):
        for value in part:
            yield from put(value)


def starts(ability):
    """Each step that comes with the start of a skill. The start of an ability is not reported,
    but a step that only it gives is."""
    modifiers = ability.get("modifiers") or {}
    for name in modifiers:
        if skills := started(modifiers[name].get("onAdded", [])):
            yield name, skills
    opening = ability.get("onAbilityStart", [])
    if skills := started(opening):
        uses = Counter(put(ability))
        for action in opening:
            name = action.get("modifierName")
            given = action["$type"] in ("ApplyModifier", "AttachModifier")
            own = action.get("target", "Caster") == "Caster" and not action.get("predicates")
            if given and own and name in modifiers and uses[name] == 1:
                yield name, skills


def at_once(ability):
    """Each start of a skill, with whether its whole cooldown starts with it."""
    lists = [ability.get("onAbilityStart", [])]
    lists += [step.get("onAdded", []) for step in (ability.get("modifiers") or {}).values()]
    first = [id(start) for part in lists for start in part if start.get("$type") == START]
    # Under a condition, such as Bennett's shorter one during his burst, the usual one counts.
    under = [id(start) for part in lists for start in actions(part, START)]
    for start in actions(ability, START):
        usual = start.get("cdRatio", 1.0) == 1.0 or id(start) not in first
        yield start.get("skillID"), id(start) in under and usual


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    effects, left, whole = {}, set(), {}
    with source(commit, [*FOLDERS, SKILLS]) as game:
        skills = game.read(SKILLS)
        for folder in FOLDERS:
            for path in sorted((game.root / folder).rglob("*.json")):
                text = path.read_text("utf-8")
                if ACTION not in text and START not in text:
                    continue
                for entry in json.loads(text):
                    ability = entry.get("Default", {})
                    told = 0
                    for skill, sure in at_once(ability):
                        whole[skill] = whole.get(skill, True) and sure
                    modifiers = ability.get("modifiers") or {}
                    names = sorted(modifiers)
                    for name, started_there in starts(ability):
                        steps = effects.setdefault(ability["abilityName"], {})
                        steps.setdefault(names.index(name), []).extend(started_there)
                    for step, name in enumerate(names):
                        added = modifiers[name].get("onAdded", [])
                        added = [a for a in added if a.get("$type") == ACTION]
                        if changes := [c for a in added if (c := change(a))]:
                            told += len(changes)
                            steps = effects.setdefault(ability["abilityName"], {})
                            steps.setdefault(step, []).extend(changes)
                    if told < sum(1 for _ in actions(ability)):
                        left.add(ability["abilityName"])
    lines = [f"{json.dumps(name)}: {json.dumps(effects[name])}" for name in sorted(effects)]
    lengths = {
        s["id"]: [s["cdTime"], whole[s["id"]]] for s in skills if s.get("cdTime") and s["id"] in whole
    }
    write(
        "cooldowns.json",
        ['{"effects": {', ",\n".join(lines), f'}}, "skills": {json.dumps(lengths)}}}'],
    )
    print(f"{len(effects)} effects start or change a cooldown. Changes left out, whole or in part:")
    print("  " + "\n  ".join(sorted(left)))


if __name__ == "__main__":
    main()
