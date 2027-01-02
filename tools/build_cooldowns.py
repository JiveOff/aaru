#!/usr/bin/env python3
"""Builds data/cooldowns.json: the effects that reset or change a cooldown.

    python3 tools/build_cooldowns.py [commit]

The game reports each step of an effect that it puts on someone. Some of them change a
cooldown as they start, such as the passive of the Sacrificial series. Lists what it leaves
out: a change made elsewhere than at a start, or under a condition that no report tells.
"""

import json
import sys

from source import source, write

FOLDERS = [
    f"BinOutput/Ability/Temp/{kind}Abilities/" for kind in ("Avatar", "Equip", "Team", "Gadget")
]
SLOTS = {2: "skill", 5: "burst"}
ACTION = "ModifyAvatarSkillCD"
# They only leave out a cooldown that is already over, or a passive whose amount is then zero.
HARMLESS = {"BySkillReady", "ByUnlockTalentParam"}


def actions(part):
    if isinstance(part, dict):
        if part.get("$type") == ACTION:
            yield part
        for value in part.values():
            yield from actions(value)
    elif isinstance(part, list):
        for value in part:
            yield from actions(value)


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


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    effects, left = {}, set()
    with source(commit, FOLDERS) as game:
        for folder in FOLDERS:
            for path in sorted((game.root / folder).rglob("*.json")):
                text = path.read_text("utf-8")
                if ACTION not in text:
                    continue
                for entry in json.loads(text):
                    ability = entry.get("Default", {})
                    told = 0
                    modifiers = ability.get("modifiers") or {}
                    for step, name in enumerate(sorted(modifiers)):
                        starts = modifiers[name].get("onAdded", [])
                        starts = [a for a in starts if a.get("$type") == ACTION]
                        if changes := [c for a in starts if (c := change(a))]:
                            told += len(changes)
                            steps = effects.setdefault(ability["abilityName"], {})
                            steps[step] = changes
                    if told < sum(1 for _ in actions(ability)):
                        left.add(ability["abilityName"])
    lines = [f"{json.dumps(name)}: {json.dumps(effects[name])}" for name in sorted(effects)]
    write("cooldowns.json", ["{", ",\n".join(lines), "}"])
    print(f"{len(effects)} effects change a cooldown. Left out, whole or in part:")
    print("  " + "\n  ".join(sorted(left)))


if __name__ == "__main__":
    main()
