#!/usr/bin/env python3
"""Génère data/gear.json : armes, artefacts et aptitudes.

    python3 tools/build_gear.py [commit]

Même source que build_zones.py. Écrase data/gear.json.
"""

import json
import re
import sys

from source import source, write

FILES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in (
        "Avatar",
        "Monster",
        "AvatarSkillDepot",
        "AvatarSkill",
        "AvatarTalent",
        "Weapon",
        "WeaponCurve",
        "WeaponPromote",
        "Reliquary",
        "ReliquaryMainProp",
        "ReliquaryAffix",
        "ReliquaryLevel",
    )
}
STARS = {"QUALITY_ORANGE": 5, "QUALITY_ORANGE_SP": 5, "QUALITY_PURPLE": 4}
ELEMENTS = {
    "Fire": "pyro",
    "Water": "hydro",
    "Grass": "dendro",
    "Electric": "electro",
    "Ice": "cryo",
    "Wind": "anemo",
    "Rock": "geo",
}
# Fleur, plume, sablier, coupe, couronne.
SLOTS = ["EQUIP_BRACER", "EQUIP_NECKLACE", "EQUIP_SHOES", "EQUIP_RING", "EQUIP_DRESS"]


def real(avatar):
    """Écarte les personnages d'essai et de test."""
    return avatar.get("useType") == "AVATAR_FORMAL" and avatar["id"] < 10000900


# Comme `RESISTS` dans src/gear.rs.
RESISTS = [f"{e}SubHurt" for e in ("physical", "fire", "water", "grass", "elec", "ice", "wind", "rock")]
# Le nom de l'icône dit ce que lance un bouton.
CASTS = {"Skill_A_": "attack", "Skill_S_": "skill", "Skill_E_": "burst"}


def casts(avatars, depots, skills):
    """Chaque aptitude lancée par un bouton, variantes comprises, et ses personnages."""
    found = {}
    for a in filter(real, avatars):
        for depot in {a["skillDepotId"], *a.get("candSkillDepotIds", [])}:
            d = depots.get(depot, {})
            for id_ in [*d.get("skills", []), d.get("energySkill"), *d.get("subSkills", [])]:
                skill = skills.get(id_, {})
                kind = CASTS.get((skill.get("skillIcon") or "")[:8])
                if not skill.get("triggerID"):
                    name = skill.get("abilityName") or ""
                    # Le bouton d'attaque change d'icône dans certaines formes.
                    if re.search(r"Attack(_|$)", name):
                        kind = "attack"
                    elif re.search(r"Exit|EndSpecialMove|Quit|Cancel", name):
                        continue
                if kind:
                    entry = found.setdefault(id_, {"kind": kind, "avatars": []})
                    if a["id"] not in entry["avatars"]:
                        entry["avatars"].append(a["id"])
    return found


def stat(prop):
    return prop.removeprefix("FIGHT_PROP_")


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, FILES.values()) as game:
        t = {name: game.read(path) for name, path in FILES.items()}

    skills = {s["id"]: ELEMENTS.get(s.get("costElemType")) for s in t["AvatarSkill"]}
    # Les constellations ajoutent des niveaux à un groupe, pas à l'aptitude.
    groups = {s["id"]: s.get("proudSkillGroupId", 0) for s in t["AvatarSkill"]}
    depots = {}
    for d in t["AvatarSkillDepot"]:
        burst = d.get("energySkill")
        if burst and len(d["skills"]) >= 2:
            ids = [*d["skills"][:2], burst]
            depots[d["id"]] = {
                "element": skills.get(burst),
                "skills": ids,
                "groups": [groups.get(i, 0) for i in ids],
            }

    promotions = {}
    for p in t["WeaponPromote"]:
        bonus = next((a.get("value", 0) for a in p["addProps"] if a.get("propType") == "FIGHT_PROP_BASE_ATTACK"), 0)
        promotions.setdefault(p["weaponPromoteId"], {})[p.get("promoteLevel", 0)] = bonus
    weapons, used = {}, set()
    for w in t["Weapon"]:
        # Attaque de base, puis statistique secondaire s'il y en a une.
        props = [
            {"stat": stat(p["propType"]), "value": p["initValue"], "curve": p["type"]}
            for p in w["weaponProp"]
            if p.get("propType") and p.get("initValue")
        ]
        used.update(p["curve"] for p in props)
        steps = promotions.get(w.get("weaponPromoteId"), {})
        weapons[w["id"]] = {
            "stars": w["rankLevel"],
            "props": props,
            "promotions": [steps[i] for i in sorted(steps)],
        }
    curves = {}
    for row in sorted(t["WeaponCurve"], key=lambda r: r["level"]):
        for c in row["curveInfos"]:
            if c["type"] in used:
                curves.setdefault(c["type"], []).append(c["value"])

    main_values = {}
    for row in sorted(t["ReliquaryLevel"], key=lambda r: (r.get("rank", 0), r["level"])):
        if row.get("rank"):
            for p in row["addProps"]:
                main_values.setdefault(row["rank"], {}).setdefault(stat(p["propType"]), []).append(p["value"])

    table = {
        "commit": game.commit,
        "avatars": {a["id"]: {"stars": STARS[a["qualityType"]], "icon": a["iconName"]} for a in t["Avatar"] if real(a)},
        "depots": depots,
        "casts": casts(
            t["Avatar"], {d["id"]: d for d in t["AvatarSkillDepot"]}, {s["id"]: s for s in t["AvatarSkill"]}
        ),
        # Presque tous les ennemis résistent à 10 % de tout : seuls les autres sont là.
        "resists": {
            m["id"]: r
            for m in t["Monster"]
            if (r := [round(m.get(k, 0), 3) for k in RESISTS]) != [0.1] * len(RESISTS)
        },
        "weapons": weapons,
        "weapon_curves": curves,
        "artifacts": {
            r["id"]: {"set": r["setId"], "slot": SLOTS.index(r["equipType"]), "stars": r["rankLevel"]}
            for r in t["Reliquary"]
            if r.get("setId")
        },
        "main_stats": {p["id"]: stat(p["propType"]) for p in t["ReliquaryMainProp"]},
        "main_values": main_values,
        "sub_stats": {
            a["id"]: {"stat": stat(a["propType"]), "value": a["propValue"]} for a in t["ReliquaryAffix"]
        },
    }
    write("gear.json", [json.dumps(table, separators=(",", ":"))])
    print({k: len(v) for k, v in table.items() if k != "commit"})


if __name__ == "__main__":
    main()
