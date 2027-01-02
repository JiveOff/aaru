#!/usr/bin/env python3
"""Builds data/gear.json: weapons, artifacts, talents and enemies.

    python3 tools/build_gear.py [commit]

Same source as build_zones.py. Overwrites data/gear.json.
"""

import json
import re
import sys

from source import source, write

FILES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in (
        "Avatar",
        "AvatarCodex",
        "Monster",
        "MonsterDescribe",
        "AnimalDescribe",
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
# Flower, plume, sands, goblet, circlet.
SLOTS = ["EQUIP_BRACER", "EQUIP_NECKLACE", "EQUIP_SHOES", "EQUIP_RING", "EQUIP_DRESS"]


def real(avatar):
    """Leaves out trial and test characters."""
    return avatar.get("useType") == "AVATAR_FORMAL" and avatar["id"] < 10000900


# Same as `RESISTS` in crates/aaru-core/src/account/gear.rs.
RESISTS = [f"{e}SubHurt" for e in ("physical", "fire", "water", "grass", "elec", "ice", "wind", "rock")]
ABILITIES = "BinOutput/Ability/Temp/AvatarAbilities/"
# The icon name tells what a variant casts.
CASTS = {"Skill_A_": "attack", "Skill_S_": "skill", "Skill_E_": "burst"}
# Named and drawn as a skill, but pressed to move while a skill goes on, as Mizuki's drift.
MOVES = re.compile(r"Sprint|SpecialJump|Retreat")


def tapped(texts):
    """Skills of which the game counts the taps one by one: Linnea feeding Lumi."""
    found = set()
    for text in texts:
        if "ClickCount" in text:
            abilities = [next(iter(a.values())) for a in json.loads(text)]
            found |= {a["abilityName"] for a in abilities if "ClickCount" in json.dumps(a)}
    return found


def casts(avatars, depots, skills, taps):
    """Every talent cast with a button, variants included, and its characters."""
    found = {}
    for a in filter(real, avatars):
        for depot in {a["skillDepotId"], *a.get("candSkillDepotIds", [])}:
            d = depots.get(depot, {})
            # Not by icon: those of the Cryo and Dendro Travelers are swapped.
            main = {}
            if d.get("energySkill") and len(d.get("skills", [])) >= 2:
                main = {d["skills"][0]: "attack", d["skills"][1]: "skill", d["energySkill"]: "burst"}
            for id_ in [*d.get("skills", []), d.get("energySkill"), *d.get("subSkills", [])]:
                skill = skills.get(id_, {})
                kind = main.get(id_) or CASTS.get((skill.get("skillIcon") or "")[:8])
                if not skill.get("triggerID"):
                    name = skill.get("abilityName") or ""
                    # The attack button changes icon in some forms.
                    if re.search(r"Attack(_|$)", name):
                        kind = "attack"
                    elif re.search(r"Exit|EndSpecialMove|Quit|Cancel", name):
                        continue
                # Ayaka's and Mona's own sprints have no name, only a cost in stamina.
                move = skill.get("costStamina") or MOVES.search(skill.get("abilityName") or "")
                if kind == "skill" and skill.get("cdTime", 0) < 1 and move:
                    continue
                if kind:
                    entry = found.setdefault(id_, {"kind": kind, "avatars": []})
                    if skill.get("cdTime", 0) >= 1:
                        # Same icon: the first skill under another number, such as a hold.
                        first = skills.get((d.get("skills") or [0, 0])[1], {})
                        own = kind == "skill" and skill["skillIcon"] != first.get("skillIcon")
                        # Some characters list a skill of another one.
                        entry["follows"] = own and entry.get("follows", True)
                    elif kind == "skill" and skill.get("abilityName"):
                        # Clorinde's names the button: what hurts has the same name without "_Input".
                        entry["ability"] = skill["abilityName"].removesuffix("_Input")
                    if skill.get("abilityName") in taps:
                        entry["taps"] = True
                    if (charges := skill.get("maxChargeNum", 1)) > 1:
                        entry["charges"] = charges
                    if a["id"] not in entry["avatars"]:
                        entry["avatars"].append(a["id"])
    return found


def monster_icons(monsters, descriptions):
    """Icon of each enemy, leaving out fish and event extras."""
    icons = {d["id"]: d.get("icon") or "" for d in descriptions}
    found = {m["id"]: icons.get(m.get("describeId"), "") for m in monsters}
    return {id_: icon for id_, icon in found.items() if icon.startswith(("UI_MonsterIcon_", "UI_AnimalIcon_"))}


def harmless(monsters, animals):
    """Animals not worth a fight: birds, squirrels, fish, pets, but also boars, wolves, crabs...

    Those that cannot attack all have the same base attack, 0.51, whatever their HP. The
    others have few HP and no battle music, unlike the Great Snowboar King and the animals
    of challenges. A few enemies have an attack of 0.51 too, but are not animals.
    """
    known = {a["id"] for a in animals}

    def ordinary(m):
        return m["attackBase"] == 0.51 or (m["hpBase"] < 100 and not m.get("combatBGMLevel"))

    return [m["id"] for m in monsters if m.get("describeId") in known and ordinary(m)]


def avatar(a, releases):
    entry = {"stars": STARS[a["qualityType"]], "icon": a["iconName"]}
    # Missing for the Traveler, who has no page in the archive.
    if a["id"] in releases:
        entry["release"] = releases[a["id"]]
    # The Traveler of the shooter mode: a separate character, with a crossbow.
    if a["weaponType"] == "WEAPON_CROSSBOW":
        entry["shooter"] = True
    return entry


def stat(prop):
    return prop.removeprefix("FIGHT_PROP_")


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [*FILES.values(), ABILITIES]) as game:
        t = {name: game.read(path) for name, path in FILES.items()}
        taps = tapped(p.read_text("utf-8") for p in (game.root / ABILITIES).glob("*.json"))

    skills = {s["id"]: ELEMENTS.get(s.get("costElemType")) for s in t["AvatarSkill"]}
    # Constellations add levels to a group, not to the talent.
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
                "talents": d.get("talents", []),
            }

    # Grows with every release, also between characters of the same day, unlike the IDs.
    releases = {c["avatarId"]: c["sortFactor"] for c in t["AvatarCodex"]}
    promotions = {}
    for p in t["WeaponPromote"]:
        bonus = next((a.get("value", 0) for a in p["addProps"] if a.get("propType") == "FIGHT_PROP_BASE_ATTACK"), 0)
        promotions.setdefault(p["weaponPromoteId"], {})[p.get("promoteLevel", 0)] = bonus
    weapons, used = {}, set()
    for w in t["Weapon"]:
        # Base attack, then the secondary stat if there is one.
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
        "avatars": {a["id"]: avatar(a, releases) for a in t["Avatar"] if real(a)},
        "depots": depots,
        "casts": casts(
            t["Avatar"],
            {d["id"]: d for d in t["AvatarSkillDepot"]},
            {s["id"]: s for s in t["AvatarSkill"]},
            taps,
        ),
        # Almost every enemy resists 10% of everything: only the others are listed.
        "resists": {
            m["id"]: r
            for m in t["Monster"]
            if (r := [round(m.get(k, 0), 3) for k in RESISTS]) != [0.1] * len(RESISTS)
        },
        # Same rule as gcsim: bosses are never frozen.
        "bosses": [m["id"] for m in t["Monster"] if m.get("type") == "MONSTER_BOSS"],
        "harmless": harmless(t["Monster"], t["AnimalDescribe"]),
        "monster_icons": monster_icons(t["Monster"], [*t["AnimalDescribe"], *t["MonsterDescribe"]]),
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
