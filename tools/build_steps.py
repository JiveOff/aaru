#!/usr/bin/env python3
"""Génère data/steps.json : quel coup d'un enchaînement, d'après son nom interne.

    python3 tools/build_steps.py [commit]

N1 à N9 = attaque normale, C = chargée ou visée, P = plongeante.
Même source que build_zones.py. Écrase data/steps.json.
"""

import json
import re
import sys

from source import DATA, source

AVATARS = "BinOutput/Avatar/"
ABILITIES = "BinOutput/Ability/Temp/AvatarAbilities/"
EVENTS = "BinOutput/Ability/Temp/AvatarAniEventAbilities/"
GADGETS = "ExcelBinOutput/GadgetExcelConfigData.json"

CHARGED = r"ExtraAttack|ATKExtra|ExtarATK|ChargeAttack|ChargedAttack|PressShoot"
NORMAL = r"(?:ATK|Attack|ShootArrow|Arrow|NormalAttack_Bullet)_?0?([1-9])(?!\d)"
# Lancés tout seuls, sans que le joueur attaque.
AUTOMATIC = r"Constellation|PermanentSkill|Talent|ProudSkill|Crow|FlameWave|Blink|_Auto"
SKILL = r"ElementalArt|ElementalBurst|Elemental_Burst|EArt|_Burst_|_Skill_[SE]"

# Formes où l'attaque normale est décrite dans la compétence. Le nombre : étapes
# absentes des données publiques, à ajouter au rang (vérifié en jeu, 7.3).
FORMS = {
    "Avatar_Anastasya_ElementalArt_Hold": 2,
    "Avatar_LittleIdol_ElementalArt": 0,
    "Avatar_Freminet_ElementalArt": 0,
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


def ability_step(name):
    """Une compétence peut aussi avoir un « Attack01 » : ce n'est pas une attaque."""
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
                # Le jeu numérote ces étapes par ordre alphabétique.
                places = sorted(ability.get("modifiers") or {})
                steps = {i: step(m) for i, m in enumerate(places, FORMS.get(name, 0))}
                if steps := {i: s for i, s in steps.items() if s}:
                    modifiers[name] = steps
    out = {
        "events": {n: s for n in sorted(names) if (s := step(n))},
        "abilities": dict(sorted(abilities.items())),
        "modifiers": dict(sorted(modifiers.items())),
        "gadgets": {
            g["id"]: s
            for g in sorted(gadgets, key=lambda g: g["id"])
            if g["id"] // 1_000_000 == 41 and (s := ability_step(g.get("jsonName") or ""))
        },
    }
    (DATA / "steps.json").write_text(json.dumps(out, indent=0, separators=(",", ":")) + "\n", "utf-8")
    print(", ".join(f"{len(v)} {k}" for k, v in out.items()))


if __name__ == "__main__":
    main()
