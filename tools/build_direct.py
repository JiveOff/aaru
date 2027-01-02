#!/usr/bin/env python3
"""Builds data/direct.json: the attacks that count as a Lunar or Stellar reaction.

    python3 tools/build_direct.py [commit]

The same name often covers hits that do and hits that do not. Each hit tells its "place" in
the ability, which is one action of it: see `place`. Same source as build_steps.py.
Overwrites data/direct.json.
"""

import json
import sys

from build_steps import FORMS
from source import DATA, source

ABILITIES = "BinOutput/Ability/Temp/AvatarAbilities/"
EVENTS = "BinOutput/Ability/Temp/AvatarAniEventAbilities/"
GADGETS = "BinOutput/Gadget/"
LIST = "ExcelBinOutput/GadgetExcelConfigData.json"

TAGS = {
    "MoonOvergrowDamage": "lunar_bloom",
    "MoonShockDamage": "lunar_charged",
    "MoonCrystallizeWaterDamage": "lunar_crystallize",
    "StarSuperconductorIceDamage": "stellar_conduct",
    "StarSuperconductorElectricDamage": "stellar_conduct",
    "StarSwirlIceDamage": "stellar_swirl",
    "StarSwirlWindDamage": "stellar_swirl",
}

# The lists of actions of an ability and of a modifier, in the game's order.
OF_ABILITY = ["onAdded", "onRemoved", "onAbilityStart"]
OF_MODIFIER = ["onAdded", "onRemoved", "onBeingHit", "onAttackLanded", "onHittingOther", "onThinkInterval"]
# Actions inside another one, in the order that they are counted.
NESTED = ["actions", "LKGBCAFNFDH", "successActions", "failActions"]


def actions(listed):
    for action in listed or []:
        yield action
        for key in NESTED:
            if isinstance(action.get(key), list):
                yield from actions(action[key])


def place(kind, rank, when, count):
    """First 3 bits: 1 = the ability, 3 = a modifier, whose rank follows on 6 bits. Then
    which list, on 6 bits, and which action of it, from 1."""
    return 1 | when << 3 | count << 9 if kind == 1 else 3 | rank << 3 | when << 9 | count << 15


def attack(action):
    info = (action.get("attackEvent") or {}).get("attackInfo") or action.get("attackInfo") or {}
    return info.get("attackTag")


def places(ability):
    """The place of every attack, with its reaction or None."""
    first = FORMS.get(ability.get("abilityName"), 0)
    holders = [(1, 0, ability, OF_ABILITY)]
    for rank, (_, modifier) in enumerate(sorted((ability.get("modifiers") or {}).items()), first):
        holders.append((3, rank, modifier, OF_MODIFIER))
    return {
        place(kind, rank, when, count): TAGS.get(tag)
        for kind, rank, holder, lists in holders
        for when, name in enumerate(lists)
        for count, action in enumerate(actions(holder.get(name)), 1)
        if (tag := attack(action)) is not None
    }


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [ABILITIES, EVENTS, GADGETS, LIST]) as game:

        def files(folder):
            return [json.loads(p.read_text("utf-8")) for p in sorted((game.root / folder).glob("*.json"))]

        configs, objects = [*files(ABILITIES), *files(EVENTS)], files(GADGETS)
        listed = game.read(LIST)

    every = {}
    for config in configs:
        for entry in config if isinstance(config, list) else []:
            ability = entry.get("Default", entry)
            if name := ability.get("abilityName"):
                every[name] = places(ability)
    only = lambda found: {p: r for p, r in sorted(found.items()) if r}
    abilities = {name: only(found) for name, found in sorted(every.items()) if only(found)}

    # Some objects never say which ability their hits come from.
    held = {}
    for config in objects:
        for name, thing in config.items() if isinstance(config, dict) else []:
            if isinstance(thing, dict):
                held[name] = [a.get("abilityName") for a in thing.get("abilities") or []]
    gadgets = {}
    for thing in listed:
        found = [every[a] for a in held.get(thing.get("jsonName"), []) if a in every]
        sure = {}
        for other in found:
            for p, reaction in other.items():
                sure[p] = reaction if sure.get(p, reaction) == reaction else None
        if only(sure):
            gadgets[thing["id"]] = only(sure)

    out = {"abilities": abilities, "gadgets": dict(sorted(gadgets.items()))}
    (DATA / "direct.json").write_text(json.dumps(out, indent=0, separators=(",", ":")) + "\n", "utf-8")
    print(", ".join(f"{len(v)} {k}" for k, v in out.items()))


if __name__ == "__main__":
    main()
