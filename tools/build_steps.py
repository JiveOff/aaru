#!/usr/bin/env python3
"""Builds data/steps.json: which hit of a string, from its internal name.

    python3 tools/build_steps.py [commit]

N1 to N9 = normal attack, C = charged or aimed, P = plunging. N alone = the
normal attack that follows the one before: nothing tells these shots apart.
Same source as build_zones.py. Overwrites data/steps.json.
"""

import json
import re
import sys

from source import DATA, source

AVATARS = "BinOutput/Avatar/"
ABILITIES = "BinOutput/Ability/Temp/AvatarAbilities/"
EVENTS = "BinOutput/Ability/Temp/AvatarAniEventAbilities/"
GADGETS = "ExcelBinOutput/GadgetExcelConfigData.json"

CHARGED = r"ExtraAttack|ATKExtra|ExtarATK|ChargeAttack|ChargedAttack|PressShoot|ShootArrow_Aiming"
NORMAL = r"(?:ATK|Attack|ShootArrow|Arrow|NormalAttack_Bullet)_?0?([1-9])(?!\d)"
# Cast on their own, without the player attacking. Minazuki: Xingqiu's rain swords.
AUTOMATIC = r"Constellation|PermanentSkill|Talent|ProudSkill|Crow|FlameWave|Blink|_Auto|Minazuki"
SKILL = r"ElementalArt|ElementalBurst|Elemental_Burst|EArt|_Burst_|_Skill_[SE]"

# Forms whose normal attack is described in the skill. The number: steps
# missing from the public data, to add to the rank (checked in game, 7.3).
FORMS = {
    "Avatar_Anastasya_ElementalArt_Hold": 2,
    "Avatar_LittleIdol_ElementalArt": 0,
    "Avatar_Freminet_ElementalArt": 0,
    # Not checked in game.
    "Avatar_Xilonen_NyxState_Attack": 0,
    "Avatar_Danica_ElementalArt_CombatMaid": 0,
    "Avatar_Mualani_ElementalArt_Combat": 0,
}

# Attacks of a stance fired by an effect of its own. Not checked in game.
STANCES = {
    "Avatar_Wanderer_ElementalArt_HoverAir_Shoot_1": "N1",
    "Avatar_Wanderer_ElementalArt_HoverAir_Shoot_2": "N2",
    "Avatar_Wanderer_ElementalArt_HoverAir_Shoot_3": "N3",
    "Avatar_Clorinde_ElementalArt_GunShot": "N",
    # Her bursts fire the same bullets: only this effect tells them apart.
    "Avatar_Chasca_MultiAimAttack_Shoot": "C",
    "Avatar_Chasca_MultiAimAttack_Shoot_Enhanced": "C",
    "Avatar_Ifa_HoverAir_Attack": "N1",
    "Avatar_Ifa_HoverAttack_Charge_TriggerBullet": "C",
}
# Projectiles whose effect also does something else.
PROJECTILES = {
    41011005: "N1",  # Kinich, circling his target
    42113002: "N1",  # Ifa, on the ground
    42113003: "N2",
    42113004: "N3",
}


def step(name):
    if re.search(AUTOMATIC, name):
        return None
    if re.search(r"FallingAnthem|FallingAttack", name):
        return "P"
    if re.search(CHARGED, name):
        return "C"
    normal = re.search(NORMAL, name)
    return f"N{normal[1]}" if normal else None


def tagged(value):
    """The attack an effect deals, as the game labels it."""
    if isinstance(value, list):
        return next((found for item in value if (found := tagged(item))), None)
    if not isinstance(value, dict):
        return None
    if tag := re.fullmatch(r"NormalAttack_0?([1-9])", str(value.get("attackTag"))):
        return f"N{tag[1]}"
    return tagged(list(value.values()))


def ability_step(name):
    """A skill can also have an "Attack01": that is not an attack."""
    if name in STANCES:
        return STANCES[name]
    if re.search(SKILL, name) and not re.search(r"NormalAttack|ExtraAttack", name):
        return None
    return step(name)


def events(value):
    if isinstance(value, list):
        for item in value:
            yield from events(item)
    elif isinstance(value, dict):
        for key, item in value.items():
            if "nimEvent" in key or key == "attackEvents":
                names = [item] if isinstance(item, str) else item
                yield from (n for n in names or [] if isinstance(n, str))
            yield from events(item)


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [AVATARS, ABILITIES, EVENTS, GADGETS]) as game:

        def files(folder):
            return [json.loads(p.read_text("utf-8")) for p in sorted((game.root / folder).glob("*.json"))]

        avatars, configs, animations = files(AVATARS), files(ABILITIES), files(EVENTS)
        gadgets = game.read(GADGETS)

    names = {name for content in (avatars, configs, animations) for name in events(content)}
    abilities, modifiers = {}, {}
    for config in configs:
        for entry in config if isinstance(config, list) else []:
            ability = entry.get("Default", entry)
            name = ability.get("abilityName") or ""
            if found := ability_step(name):
                abilities[name] = found
            attack = re.search(r"NormalAttack|ExtraAttack|FallingAnthem", name)
            if name in FORMS or attack and not re.search(AUTOMATIC, name):
                # The game numbers these steps in alphabetical order.
                places = sorted((ability.get("modifiers") or {}).items())
                steps = {i: step(m) or tagged(effect) for i, (m, effect) in enumerate(places, FORMS.get(name, 0))}
                if steps := {i: s for i, s in steps.items() if s}:
                    modifiers[name] = steps
    shots = {
        g["id"]: s
        for g in gadgets
        if g["id"] // 1_000_000 == 41 and (s := ability_step(g.get("jsonName") or ""))
    }
    out = {
        # Emilie's last constellation renames her attacks.
        "events": {n: s for n in sorted(names) if (s := step(n.removesuffix("_Talent")))},
        "abilities": dict(sorted(abilities.items())),
        "modifiers": dict(sorted(modifiers.items())),
        "gadgets": dict(sorted((shots | PROJECTILES).items())),
    }
    (DATA / "steps.json").write_text(json.dumps(out, indent=0, separators=(",", ":")) + "\n", "utf-8")
    print(", ".join(f"{len(v)} {k}" for k, v in out.items()))


if __name__ == "__main__":
    main()
