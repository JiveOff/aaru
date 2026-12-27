#!/usr/bin/env python3
"""Génère data/origins.toml : attaque, compétence, déchaînement ou passif.

    python3 tools/build_origins.py [commit]

Même source que build_zones.py. Écrase data/origins.toml.
"""

import json
import re
import sys

from source import source, write

AVATARS = "BinOutput/Avatar/"
SKILLS = "ExcelBinOutput/AvatarSkillExcelConfigData.json"
GADGETS = "ExcelBinOutput/GadgetExcelConfigData.json"

NAMES = [
    ("burst", r"ElementalBurst"),
    ("skill", r"ElementalArt"),
    ("passive", r"PermanentSkill|Constellation"),
    ("attack", r"NormalAttack|ExtraAttack|FallingAnthem|ShootArrow|PressShoot|_Attack_?\d"),
]
# Le jeu nomme les icônes d'après la touche : attaque, compétence, déchaînement.
ICONS = {"Skill_A_": "attack", "Skill_S_": "skill", "Skill_E_": "burst"}


def by_name(name):
    return next((origin for origin, pattern in NAMES if re.search(pattern, name)), None)


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [AVATARS, SKILLS, GADGETS]) as game:
        files = sorted((game.root / AVATARS).glob("*.json"))
        avatars = [json.loads(p.read_text("utf-8")) for p in files]
        skills, gadgets = game.read(SKILLS), game.read(GADGETS)
        commit = game.commit

    abilities, owners = {}, set()
    for avatar in avatars:
        for ability in avatar.get("abilities") or [] if isinstance(avatar, dict) else []:
            name = ability.get("abilityName") or ""
            if owner := re.match(r"Avatar_[A-Za-z]+_", name):
                owners.add(owner[0])
            if origin := by_name(name):
                abilities[name] = origin
    for skill in skills:
        name, icon = skill.get("abilityName"), skill.get("skillIcon") or ""
        if name and name not in abilities:
            if origin := by_name(name) or ICONS.get(icon[:8]):
                abilities[name] = origin

    # Absents de ces fichiers, mais toujours nommés ainsi.
    for owner in owners:
        for name in (*(f"PermanentSkill_{i}" for i in (1, 2, 3)), *(f"Constellation_{i}" for i in range(1, 7))):
            abilities.setdefault(owner + name, "passive")

    # 41 et 42 : objets des personnages, mais aussi de quelques ennemis.
    objects = {
        g["id"]: origin
        for g in gadgets
        if g["id"] // 1_000_000 in (41, 42) and (origin := by_name(g.get("jsonName") or ""))
    }
    lines = [
        "# D'où viennent les dégâts : attack, skill, burst ou passive.",
        "# Régénéré par tools/build_origins.py.",
        f"# Source : gitlab.com/Dimbreath/animegamedata2, commit {commit}",
        "",
        "# Effets, par nom interne.",
        "[abilities]",
        *(f"{json.dumps(name)} = {json.dumps(o)}" for name, o in sorted(abilities.items())),
        "",
        "# Projectiles et invocations, par ID.",
        "[gadgets]",
        *(f"{id_} = {json.dumps(o)}" for id_, o in sorted(objects.items())),
    ]
    write("origins.toml", lines)
    print(f"{len(abilities)} effets, {len(objects)} objets")


if __name__ == "__main__":
    main()
