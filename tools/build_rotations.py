#!/usr/bin/env python3
"""Builds data/rotations.json: the rotations of the Training page.

    python3 tools/build_rotations.py

Never commit that file: its rotations belong to their authors. Only builds made with
`--features training` need it, see "Training" in docs/HANDOFF.md.

Source: the KQM Sim Database, https://db.kqm.gg. Each entry is a program for the
simulator, with loops and conditions: only playing it tells which buttons are
pressed, so this needs Go, to build the KQM edition of gcsim.
"""

import json
import os
import re
import shutil
import subprocess
import tempfile
import time
import tomllib
import urllib.parse
import urllib.request
from pathlib import Path

from source import DATA, write

API = "https://db.kqm.gg/api/db"
REPO = "https://github.com/KQM-git/kqmsim.git"
PLAYER = Path(__file__).resolve().parent / "rotations" / "main.go"
PAGE = 100
TRAVELERS = {"aether": 10000005, "lumine": 10000007}
NOTE_LENGTH = 300
# A loop is only trusted once it has been seen this many times.
SEEN = 1.6


def entries():
    found = {}
    while True:
        query = {"query": {}, "limit": PAGE, "skip": len(found), "sort": {"create_date": -1}}
        url = f"{API}?q={urllib.parse.quote(json.dumps(query))}"
        request = urllib.request.Request(url, headers={"User-Agent": "rotation-catalogue"})
        with urllib.request.urlopen(request, timeout=60) as answer:
            page = json.load(answer)["data"]
        new = {e["_id"]: e for e in page if e["_id"] not in found}
        if not new:
            return found
        found.update(new)
        time.sleep(0.3)


def play(found):
    """Buttons pressed in each entry, by ID."""
    with tempfile.TemporaryDirectory() as root:
        subprocess.run(["git", "clone", "-q", "--depth", "1", REPO, root], check=True)
        folder = Path(root) / "cmd" / "rotations"
        folder.mkdir()
        shutil.copy(PLAYER, folder)
        program = str(Path(root) / "rotations")
        subprocess.run(["go", "build", "-o", program, "./cmd/rotations"], cwd=root, check=True)
        lines = [json.dumps({"id": i, "config": e["config"]}) for i, e in found.items()]
        count = os.cpu_count() or 1
        running = []
        for part in range(count):
            source, answer = Path(root) / f"in{part}", Path(root) / f"out{part}"
            source.write_text("".join(f"{line}\n" for line in lines[part::count]), "utf-8")
            with source.open("rb") as stdin, answer.open("wb") as stdout:
                run = subprocess.Popen(
                    [program], stdin=stdin, stdout=stdout, stderr=subprocess.DEVNULL
                )
            running.append((run, answer))
        played = {}
        for run, answer in running:
            assert run.wait() == 0, "the simulator crashed"
            for line in answer.read_text("utf-8").splitlines():
                one = json.loads(line)
                played[one["id"]] = one
        return played


def steps(actions):
    """[frame, character, button] -> [frame, character, step], such as "N3C" or "2E".

    Same rules as `training::steps`, which reads what the player does.
    """
    out = []
    for frame, who, button in actions:
        last = out[-1] if out and out[-1][1] == who else None
        word = last[2] if last else ""
        attack = word[-1:] not in ("", "E", "Q")
        if button in ("E", "hE"):
            # Some skills are pressed several times in a row: "3E", or "hEE" held first.
            again = re.fullmatch(r"(\d*)E", word)
            if again and button == "E":
                last[2] = f"{int(again[1] or 1) + 1}E"
                continue
            if word.endswith("E"):
                last[2] += button
                continue
        elif button[0] == "N":
            if attack and button != "N1" and re.fullmatch(r"N\d+", word):
                last[2] = button
                continue
        elif button in ("D", "J"):
            if attack:
                last[2] += button
                continue
        elif button in ("C", "P"):
            if attack and "C" not in word and "P" not in word:
                last[2] += button
                continue
        out.append([frame, who, button])
    # Dashing around is not a step.
    return [step for step in out if step[2].strip("DJ")]


def loop(done):
    """Where the rotation starts to repeat, and how many steps it takes."""
    keys = [(who, step) for _, who, step in done]
    for length in range(4, len(keys) // 2 + 1):
        differ = (i for i in range(len(keys) - length - 1, -1, -1) if keys[i] != keys[i + length])
        start = next(differ, -1) + 1
        if len(keys) - start >= SEEN * length:
            return start, length
    return None


def character(name, ids):
    traveler = next((i for t, i in TRAVELERS.items() if name.startswith(t)), None)
    return traveler or ids.get(name)


def main():
    names = tomllib.loads((DATA / "en" / "names.toml").read_text("utf-8"))["characters"]
    ids = {re.sub("[^a-z0-9]", "", name.lower()): int(i) for i, name in names.items()}
    found = entries()
    played = play(found)

    out, left = [], {}
    for entry_id, entry in found.items():
        one = played[entry_id]
        team = [character(name, ids) for name in one.get("characters", [])]
        done = steps(one.get("actions", []))
        if one.get("error") or None in team or len(done) < 2:
            unknown = [n for n, i in zip(one.get("characters", []), team) if not i]
            why = one.get("error") or (f"unknown: {', '.join(unknown)}" if unknown else "too short")
            left[why] = left.get(why, 0) + 1
            continue
        summary = entry["summary"]
        by_name = {c["name"]: c for c in summary["team"] if c}
        first = done[0][0]
        rotation = {
            "id": entry_id,
            # Often a bare Discord number, which would mean nothing here.
            "by": "" if entry.get("submitter", "").isdigit() else entry.get("submitter", ""),
            "note": " ".join(entry.get("description", "").split())[:NOTE_LENGTH],
            "team": team,
            "cons": [by_name.get(n, {}).get("cons", 0) for n in one["characters"]],
            "dps": round(summary["mean_dps_per_target"] * summary.get("target_count", 1)),
        }
        repeat = loop(done)
        if repeat:
            start, length = repeat
            # In tenths of a second, like the steps.
            lasts = round((done[start + length][0] - done[start][0]) / 6)
            rotation["loop"] = [start, lasts]
            done = done[: start + length]
        rotation["steps"] = " ".join(
            f"{who}:{step}:{round((frame - first) / 6)}" for frame, who, step in done
        )
        out.append(rotation)
    assert len(out) > 0.95 * len(found), f"too many left out: {left}"
    out.sort(key=lambda r: r["id"])
    lines = [json.dumps(r, separators=(",", ":"), ensure_ascii=False) for r in out]
    write("rotations.json", ["[", *(f"{line}," for line in lines[:-1]), lines[-1], "]"])
    print({"rotations": len(out), "with a loop": sum("loop" in r for r in out), "left out": left})


if __name__ == "__main__":
    main()
