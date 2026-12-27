#!/usr/bin/env python3
"""Fetches character, gear and enemy images from gi.yatta.moe.

    python3 tools/fetch_images.py [commit]

Fetches those of EVERY character: the site cannot guess which ones are owned,
and the application never needs the Internet. Requires cwebp. Running it again
resumes where it stopped. Images stay in images/, outside git.
"""

import json
import re
import subprocess
import sys
import time
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from build_gear import FILES, SLOTS, real
from source import DATA, source

SITE = "https://gi.yatta.moe/assets/UI"
OUT = Path(__file__).resolve().parent.parent / "images"
# About twice the displayed size: the application scales large images down poorly.
WIDTHS = {
    "splash": 1400,
    "avatars": 92,
    "weapons": 128,
    "artifacts": 128,
    "skills": 72,
    "constellations": 52,
    "elements": 36,
    "achievements": 64,
    "items": 40,
    "glyphs": 128,
    "namecards": 560,
    "regions": 104,
    "bosses": 144,
    "monsters": 48,
    "pictures": 128,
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
TABLES = ("Avatar", "AvatarSkillDepot", "AvatarSkill", "AvatarTalent", "Weapon", "Reliquary")


def fetch(job):
    path, url = job
    out = OUT / path
    if out.with_suffix(".webp").exists():
        return None
    request = Request(url, headers={"User-Agent": "personal-image-cache"})
    for wait in (5, 20, 0):
        try:
            with urlopen(request, timeout=60) as response:
                data = response.read()
            break
        except HTTPError as e:
            if e.code == 404:
                return f"{path} absente"
            if not wait:
                return f"{path}: {e}"
            time.sleep(wait)
        except OSError as e:
            if not wait:
                return f"{path}: {e}"
            time.sleep(wait)
    out.parent.mkdir(parents=True, exist_ok=True)
    part = out.with_suffix(".part.png")
    part.write_bytes(data)
    part.rename(out)
    return None


def convert(png):
    """Shrinks and compresses: about five times lighter in the executable."""
    width = WIDTHS[png.parent.name]
    # A PNG's width is stored in its bytes 16 to 19.
    large = int.from_bytes(png.read_bytes()[16:20], "big") > width
    resize = ["-resize", str(width), "0"] if large else []
    out = png.with_suffix(".webp")
    subprocess.run(["cwebp", "-quiet", "-q", "90", "-alpha_q", "95", *resize, png, "-o", out], check=True)
    png.unlink()


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    with source(commit, [*(FILES[n] for n in TABLES), *PROFILE]) as game:
        avatars, depots, skills, talents, weapons, artifacts = (game.read(FILES[n]) for n in TABLES)
        materials, pictures = map(game.read, PROFILE)

    jobs = {f"elements/{e}.png": f"{SITE}/UI_Buff_Element_{n}.png" for e, n in ELEMENTS.items()}
    for a in filter(real, avatars):
        icon = a["iconName"]
        jobs[f"avatars/{a['id']}.png"] = f"{SITE}/{icon}.png"
        jobs[f"splash/{a['id']}.png"] = f"{SITE}/{icon.replace('AvatarIcon', 'Gacha_AvatarImg')}.png"
    skills = {s["id"]: s.get("skillIcon") for s in skills}
    talents = {t["talentId"]: t.get("icon") for t in talents}
    used = {a["skillDepotId"] for a in avatars if real(a)}
    used.update(d for a in avatars if real(a) for d in a.get("candSkillDepotIds", []))
    for d in depots:
        if d["id"] not in used or not d.get("energySkill"):
            continue
        for i, skill in enumerate([*d["skills"][:2], d["energySkill"]]):
            if skills.get(skill):
                jobs[f"skills/{d['id']}_{i}.png"] = f"{SITE}/{skills[skill]}.png"
        for i, talent in enumerate(d.get("talents", [])):
            if talents.get(talent):
                jobs[f"constellations/{d['id']}_{i}.png"] = f"{SITE}/{talents[talent]}.png"
    for w in weapons:
        jobs[f"weapons/{w['id']}.png"] = f"{SITE}/{w['icon']}.png"
    for r in artifacts:
        if r.get("setId") and re.fullmatch(r"UI_RelicIcon_\d+_\d", r["icon"]):
            slot = SLOTS.index(r["equipType"])
            jobs[f"artifacts/{r['setId']}_{slot}.png"] = f"{SITE}/reliquary/{r['icon']}.png"

    for goal in json.loads((DATA / "achievements.json").read_text())["goals"]:
        jobs[f"achievements/{goal['id']}.png"] = f"{SITE}/achievement/{goal['icon']}.png"
    jobs["items/primogem.png"] = f"{SITE}/UI_ItemIcon_201.png"

    # Large elements, for the loading screen.
    for e, n in ELEMENTS.items():
        jobs[f"glyphs/{e}.png"] = f"{SITE}/UI_Buff_Element_{n}.png"
    zones = tomllib.loads((DATA / "en" / "zones.toml").read_text("utf-8"))
    for url in zones["images"].values():
        jobs[f"regions/{url.rsplit('/', 1)[-1]}"] = url
    for id_, boss in json.loads((DATA / "endgame.json").read_text())["bosses"].items():
        jobs[f"bosses/{id_}.png"] = f"{SITE}/monster/{boss['icon']}.png"
    for icon in set(json.loads((DATA / "gear.json").read_text())["monster_icons"].values()):
        jobs[f"monsters/{icon}.png"] = f"{SITE}/monster/{icon}.png"
    for m in materials:
        if m.get("materialType") == "MATERIAL_NAMECARD" and m.get("picPath"):
            jobs[f"namecards/{m['id']}.png"] = f"{SITE}/namecard/{m['picPath'][-1]}.png"
    for p in filter(lambda p: p.get("iconPath"), pictures):
        # Without "_Circle", the icon is the same and always exists on the site.
        jobs[f"pictures/{p['id']}.png"] = f"{SITE}/{p['iconPath'].removesuffix('_Circle')}.png"

    print(f"{len(jobs)} images", flush=True)
    with ThreadPoolExecutor(3) as pool:
        for problem in filter(None, pool.map(fetch, jobs.items())):
            print(problem, flush=True)
        list(pool.map(convert, OUT.glob("*/*.png")))
    print("done")


if __name__ == "__main__":
    main()
