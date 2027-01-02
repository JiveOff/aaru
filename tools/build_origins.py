#!/usr/bin/env python3
"""Builds data/origins.toml: attack, skill, burst or passive.

    python3 tools/build_origins.py [commit]

Same source as build_zones.py. Overwrites data/origins.toml.
"""

import json
import re
import sys
from collections import Counter, defaultdict

from source import source, write

AVATARS = "BinOutput/Avatar/"
OBJECTS = "BinOutput/Gadget/"
SKILLS = "ExcelBinOutput/AvatarSkillExcelConfigData.json"
GADGETS = "ExcelBinOutput/GadgetExcelConfigData.json"
# What each level of a talent, each passive and each constellation changes, and in which effect.
CHANGES = "BinOutput/Talent/AvatarTalents/"
EFFECTS = "BinOutput/Ability/Temp/AvatarAbilities/"
DEPOTS = "ExcelBinOutput/AvatarSkillDepotExcelConfigData.json"
TALENTS = "ExcelBinOutput/ProudSkillExcelConfigData.json"
CONSTELLATIONS = "ExcelBinOutput/AvatarTalentExcelConfigData.json"

NAMES = [
    # Minazuki: Xingqiu's rain swords.
    ("burst", r"Element(?:al)?_?Burst|Minazuki|Xingqiu_PhantomBurst|_Skill_E(?:_|$)|Keaya_FrozenTrap"),
    ("skill", r"Element(?:al)?_?Art|_Skill_S(?:_|$)"),
    ("passive", r"PermanentSkill|Constellation"),
    ("attack", r"NormalAttack|ExtraAttack|FallingAnthem|ShootArrow|PressShoot|_Attack_?\d|NyxState_Attack$"),
    ("passive", r"ProudSkill|_Talent_?\d"),
]
# An effect with the numbers of several talents goes to the one that gives most of them.
MOST = 0.75
# The game names icons after the button: attack, skill, burst.
ICONS = {"Skill_A_": "attack", "Skill_S_": "skill", "Skill_E_": "burst"}


def by_name(name):
    return next((origin for origin, pattern in NAMES if re.search(pattern, name)), None)


def ability_names(value):
    """At any depth."""
    if isinstance(value, dict):
        if isinstance(name := value.get("abilityName"), str):
            yield name
        value = value.values()
    elif not isinstance(value, list):
        return
    for one in value:
        yield from ability_names(one)


def by_talent(game):
    """Each effect goes to the talent that gives its numbers."""
    group = {s["id"]: s.get("proudSkillGroupId") for s in game.read(SKILLS)}
    config = {t["proudSkillGroupId"]: t.get("openConfig") for t in game.read(TALENTS)}
    origins = {config.get(c): "passive" for c in config}
    for depot in game.read(DEPOTS):
        attack, skill, *_ = (depot.get("skills") or [0, 0]) + [0, 0]
        for id_, origin in ((attack, "attack"), (skill, "skill"), (depot.get("energySkill"), "burst")):
            if id_ in group:
                origins[config.get(group[id_])] = origin
    origins |= {c.get("openConfig"): "passive" for c in game.read(CONSTELLATIONS)}

    numbers, others = defaultdict(Counter), set()
    for path in sorted((game.root / CHANGES).glob("*.json")):
        for talent, changes in json.loads(path.read_text("utf-8")).items():
            origin = origins.get(talent)
            for change in changes if origin else []:
                name = change.get("abilityName")
                if name and change["$type"] == "ModifyAbility" and origin != "passive":
                    numbers[name][origin] += 1
                elif name and origin == "passive":
                    others.add(name)
    found = dict.fromkeys(others, "passive")
    for name, count in numbers.items():
        found.pop(name, None)
        origin, most = count.most_common(1)[0]
        if most >= MOST * count.total():
            found[name] = origin
    return found


def made(value):
    """The characters' objects that an effect creates, at any depth."""
    if isinstance(value, dict):
        value = value.values()
    elif not isinstance(value, list):
        return
    for one in value:
        if isinstance(one, int) and one // 1_000_000 in (41, 42):
            yield one
        else:
            yield from made(one)


def same(origins):
    """The only one of them, if they agree. A passive only adds to the talent."""
    found = {origin for origin in origins if origin}
    if len(found) > 1:
        found.discard("passive")
    return found.pop() if len(found) == 1 else None


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [AVATARS, OBJECTS, SKILLS, GADGETS, CHANGES, EFFECTS, DEPOTS, TALENTS, CONSTELLATIONS]) as game:
        files = sorted((game.root / AVATARS).glob("*.json"))
        avatars = [json.loads(p.read_text("utf-8")) for p in files]
        files = sorted((game.root / OBJECTS).rglob("*.json"))
        objects = [json.loads(p.read_text("utf-8")) for p in files]
        skills, gadgets = game.read(SKILLS), game.read(GADGETS)
        talents = by_talent(game)
        files = sorted((game.root / EFFECTS).glob("*.json"))
        effects = [one for p in files for one in json.loads(p.read_text("utf-8"))]
        commit = game.commit

    abilities, owners = {}, set()
    for avatar in avatars:
        for ability in avatar.get("abilities") or [] if isinstance(avatar, dict) else []:
            name = ability.get("abilityName") or ""
            if owner := re.match(r"Avatar_[A-Za-z]+_", name):
                owners.add(owner[0])
            if origin := by_name(name):
                abilities[name] = origin
    # Those of projectiles and summons, such as Odette's partner.
    for name in {name for one in objects for name in ability_names(one)}:
        if name.startswith("Avatar_") and (origin := by_name(name)):
            abilities.setdefault(name, origin)
    for skill in skills:
        name, icon = skill.get("abilityName"), skill.get("skillIcon") or ""
        if name and name not in abilities:
            if origin := by_name(name) or ICONS.get(icon[:8]):
                abilities[name] = origin

    # Missing from these files, but always named this way.
    for owner in owners:
        for name in (*(f"PermanentSkill_{i}" for i in (1, 2, 3)), *(f"Constellation_{i}" for i in range(1, 7))):
            abilities.setdefault(owner + name, "passive")

    # A passive that only touches an effect can add to a talent: whatever else tells wins.
    guesses = set()
    for name, origin in talents.items():
        if name not in abilities:
            abilities[name] = by_name(name) or origin
            if origin == "passive" and not by_name(name):
                guesses.add(name)

    # 41 and 42: characters' objects, but also those of a few enemies.
    carried = {name: list(ability_names(one)) for file in objects for name, one in file.items()}
    objects = {}
    for gadget in gadgets:
        name = gadget.get("jsonName") or ""
        if gadget["id"] // 1_000_000 in (41, 42):
            origin = by_name(name) or same(map(abilities.get, carried.get(name, ())))
            if origin:
                objects[gadget["id"]] = origin
            if origin == "passive" and not by_name(name):
                guesses.add(gadget["id"])
    # What only creates an object comes from the same talent.
    for effect in (effect for one in effects for effect in one.values()):
        name = effect.get("abilityName") or ""
        if name not in abilities and (origin := by_name(name) or same(map(objects.get, made(effect)))):
            abilities[name] = origin
            if origin == "passive" and not by_name(name):
                guesses.add(name)
    lines = [
        "# Where damage comes from: attack, skill, burst or passive.",
        "# Regenerated by tools/build_origins.py.",
        f"# Source: gitlab.com/Dimbreath/animegamedata2, commit {commit}",
        "",
        "# Only guessed: anything else that tells where the damage comes from wins.",
        *(f"guessed_{kind} = {json.dumps(sorted(g for g in guesses if isinstance(g, of)))}" for kind, of in (("abilities", str), ("gadgets", int))),
        "",
        "# Effects, by internal name.",
        "[abilities]",
        *(f"{json.dumps(name)} = {json.dumps(o)}" for name, o in sorted(abilities.items())),
        "",
        "# Projectiles and summons, by ID.",
        "[gadgets]",
        *(f"{id_} = {json.dumps(o)}" for id_, o in sorted(objects.items())),
    ]
    write("origins.toml", lines)
    print(f"{len(abilities)} effects, {len(objects)} objects")


if __name__ == "__main__":
    main()
