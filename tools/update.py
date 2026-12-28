#!/usr/bin/env python3
"""Rebuilds all data after a game update: see docs/game-update.md.

    python3 tools/update.py [commit]
    python3 tools/update.py --check

Latest public data by default. Review `git diff data/` afterwards, then
rebuild. Packet numbers (data/protocol.toml) also change with every game
version, but are not part of this data. The rotations of the Training page are
left out: they do not come from the game, see tools/build_rotations.py.

`--check` only says which game version is public, and which one data/ is for.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

from source import DATA, REPO

TOOLS = Path(__file__).resolve().parent
APART = {"build_rotations.py"}
# They read what the others have just written: a new banner needs the new names.
LAST = [TOOLS / "build_banners.py", TOOLS / "list_images.py"]
# Titles look like CNRELWin7.3.0_R50170760_S50181778_D50196918. REL: a public
# version, never a beta.
RELEASE = re.compile(r"RELWin(\d+)\.(\d+)\.")


def version(title):
    found = RELEASE.search(title)
    return (int(found[1]), int(found[2])) if found else None


def latest():
    """Commit, day and title of the newest data. Other commits only touch the README."""
    with tempfile.TemporaryDirectory() as root:

        def git(*args):
            done = subprocess.run(["git", "-C", root, *args], check=True, stdout=subprocess.PIPE)
            return done.stdout.decode()

        git("init", "-q")
        git("fetch", "-q", "--depth", "20", "--filter=tree:0", REPO, "HEAD")
        for line in git("log", "--format=%H %cs %s", "FETCH_HEAD").splitlines():
            commit, day, title = line.split(" ", 2)
            if version(title):
                return commit, day, title
    raise SystemExit("no game version in the latest commits: did their titles change?")


def check():
    _, day, title = latest()
    public = version(title)
    # Written by build_zones.py.
    ours = version((DATA / "en" / "zones.toml").read_text("utf-8"))
    if not ours:
        raise SystemExit("no game version in data/en/zones.toml")
    dotted = lambda v: ".".join(map(str, v))
    print(f"public data: {dotted(public)}, last changed on {day} ({title})")
    print(f"data/: {dotted(ours)}")
    print("NEW VERSION" if public > ours else "up to date")


def main():
    if sys.argv[1:] == ["--check"]:
        return check()
    # The same commit for all, even if the repository changes meanwhile.
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    if not commit:
        commit, _, title = latest()
        print(title, commit, flush=True)
    scripts = sorted(s for s in TOOLS.glob("build_*.py") if s.name not in APART)
    for script in [*(s for s in scripts if s not in LAST), *LAST]:
        print(f"\n== {script.name}", flush=True)
        subprocess.run([sys.executable, "-B", script, commit], check=True)


if __name__ == "__main__":
    main()
