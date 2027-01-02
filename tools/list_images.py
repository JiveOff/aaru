#!/usr/bin/env python3
"""Builds data/images.json: where to download the images Aaru shows.

    python3 tools/list_images.py [commit]

They come from gi.yatta.moe. `crates/aaru-core/src/online/images.rs` fetches each one when it is shown.
"""

import json
import re
import sys
import tomllib

from build_gear import FILES, SLOTS, real
from source import DATA, source, write

SITE = "https://gi.yatta.moe/assets/UI"
# About twice the displayed size: the application scales large images down poorly.
WIDTHS = {
    "elements": 36,
    "glyphs": 128,
    "items": 40,
    "materials": 96,
    "avatars": 92,
    "weapons": 128,
    "artifacts": 128,
    "skills": 72,
    "constellations": 52,
    "achievements": 64,
    "regions": 104,
    # The same, drawn small: the window does not shrink a large image well.
    "emblems": 48,
    "bosses": 144,
    "modes": 144,
    "monsters": 48,
    "pictures": 128,
    "namecards": 560,
    "splash": 1400,
}
ELEMENTS = {
    "pyro": "Fire",
    "hydro": "Water",
    "anemo": "Wind",
    "electro": "Electric",
    "dendro": "Grass",
    "cryo": "Ice",
    "geo": "Rock",
}
PROFILE = [f"ExcelBinOutput/{n}ExcelConfigData.json" for n in ("Material", "ProfilePicture")]
RESIN = 106
# Endgame modes, by the icon of their achievements: no other icon of them is on the site.
MODES = {"abyss": "B005", "theater": "B006"}
TABLES = ("Avatar", "AvatarSkillDepot", "AvatarSkill", "AvatarTalent", "Weapon", "Reliquary")


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [*(FILES[n] for n in TABLES), *PROFILE]) as game:
        avatars, depots, skills, talents, weapons, artifacts = (game.read(FILES[n]) for n in TABLES)
        materials, pictures = map(game.read, PROFILE)

    jobs = {f"elements/{e}": f"UI_Buff_Element_{n}" for e, n in ELEMENTS.items()}
    for a in filter(real, avatars):
        icon = a["iconName"]
        jobs[f"avatars/{a['id']}"] = icon
        jobs[f"splash/{a['id']}"] = icon.replace('AvatarIcon', 'Gacha_AvatarImg')
    skills = {s["id"]: s.get("skillIcon") for s in skills}
    talents = {t["talentId"]: t.get("icon") for t in talents}
    used = {a["skillDepotId"] for a in avatars if real(a)}
    used.update(d for a in avatars if real(a) for d in a.get("candSkillDepotIds", []))
    for d in depots:
        if d["id"] not in used or not d.get("energySkill"):
            continue
        for i, skill in enumerate([*d["skills"][:2], d["energySkill"]]):
            if skills.get(skill):
                jobs[f"skills/{d['id']}_{i}"] = skills[skill]
        for i, talent in enumerate(d.get("talents", [])):
            if talents.get(talent):
                jobs[f"constellations/{d['id']}_{i}"] = talents[talent]
    for w in weapons:
        jobs[f"weapons/{w['id']}"] = w['icon']
    for r in artifacts:
        if r.get("setId") and re.fullmatch(r"UI_RelicIcon_\d+_\d", r["icon"]):
            slot = SLOTS.index(r["equipType"])
            jobs[f"artifacts/{r['setId']}_{slot}"] = f"reliquary/{r['icon']}"

    for goal in json.loads((DATA / "achievements.json").read_text())["goals"]:
        jobs[f"achievements/{goal['id']}"] = f"achievement/{goal['icon']}"
    jobs["items/primogem"] = "UI_ItemIcon_201"
    bag = json.loads((DATA / "materials.json").read_text())["items"]
    for m in materials:
        # The currencies are not in the bag.
        if str(m["id"]) in bag or 201 <= m["id"] <= 204 or m["id"] == RESIN:
            jobs[f"materials/{m['id']}"] = m["icon"]

    # Large elements, for the loading screen.
    for e, n in ELEMENTS.items():
        jobs[f"glyphs/{e}"] = f"UI_Buff_Element_{n}"
    zones = tomllib.loads((DATA / "en" / "zones.toml").read_text("utf-8"))
    for url in zones["images"].values():
        path = url.removeprefix(f"{SITE}/").removesuffix(".png")
        jobs[f"regions/{path.rsplit('/', 1)[-1]}"] = path
        jobs[f"emblems/{path.rsplit('/', 1)[-1]}"] = path
    for id_, boss in json.loads((DATA / "endgame.json").read_text())["bosses"].items():
        jobs[f"bosses/{id_}"] = f"monster/{boss['icon']}"
    for mode, icon in MODES.items():
        jobs[f"modes/{mode}"] = f"achievement/UI_AchievementIcon_{icon}"
    for icon in set(json.loads((DATA / "gear.json").read_text())["monster_icons"].values()):
        jobs[f"monsters/{icon}"] = f"monster/{icon}"
    for m in materials:
        if m.get("materialType") == "MATERIAL_NAMECARD" and m.get("picPath"):
            jobs[f"namecards/{m['id']}"] = f"namecard/{m['picPath'][-1]}"
    for p in filter(lambda p: p.get("iconPath"), pictures):
        # Without "_Circle", the icon is the same and always exists on the site.
        jobs[f"pictures/{p['id']}"] = p['iconPath'].removesuffix('_Circle')

    folders = {folder: {"width": width, "files": {}} for folder, width in WIDTHS.items()}
    for name, path in sorted(jobs.items()):
        folder, name = name.split("/")
        folders[folder]["files"][name] = path
    lines = [f'  "{name}": {json.dumps(folder)}' for name, folder in folders.items()]
    folders = ",\n".join(lines)
    write("images.json", [f'{{"site": "{SITE}", "folders": {{\n{folders}\n}}}}'])
    print(f"{len(jobs)} images", flush=True)


if __name__ == "__main__":
    main()
