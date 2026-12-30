#!/usr/bin/env python3
"""Makes data/, which is not in Git: see docs/game-update.md.

    python3 tools/update.py
    python3 tools/update.py --latest
    python3 tools/update.py --check

Needed once before the first build, then when the compiler says that data/ is not up to
date. Always gives the same result: the commits are in tools/sources.toml.

`--latest` first changes these commits to the newest ones. Packet numbers
(config/protocol.toml) also change with every game version, but are not part of this
data. The rotations of the Training page are left out: they do not come from the game,
see tools/build_rotations.py.

`--check` only says which game version is public, and which one tools/sources.toml has.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

from source import DATA, LANGUAGES, SOURCES, STAMP, sources, stamp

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
        git("fetch", "-q", "--depth", "20", "--filter=tree:0", sources()["game"]["url"], "HEAD")
        for line in git("log", "--format=%H %cs %s", "FETCH_HEAD").splitlines():
            commit, day, title = line.split(" ", 2)
            if version(title):
                return commit, day, title
    raise SystemExit("no game version in the latest commits: did their titles change?")


def check():
    _, day, title = latest()
    public = version(title)
    ours = version(sources()["game"]["title"])
    dotted = lambda v: ".".join(map(str, v))
    print(f"public data: {dotted(public)}, last changed on {day} ({title})")
    print(f"data/: {dotted(ours)}")
    print("NEW VERSION" if public > ours else "up to date")


def newest():
    """Writes the newest commits in sources.toml."""
    text = SOURCES.read_text("utf-8")
    commit, _, title = latest()
    old = sources()
    changes = {old["game"]["commit"]: commit, old["game"]["title"]: title}
    for name in ("banners", "gcsim", "marks"):
        listed = subprocess.run(
            ["git", "ls-remote", old[name]["url"], "HEAD"], check=True, stdout=subprocess.PIPE
        )
        changes[old[name]["commit"]] = listed.stdout.decode().split()[0]
    for before, after in changes.items():
        text = text.replace(f'"{before}"', f'"{after}"')
    SOURCES.write_text(text, "utf-8")
    print(text)


def main():
    match sys.argv[1:]:
        case ["--check"]:
            return check()
        case ["--latest"]:
            newest()
        case []:
            pass
        case _:
            raise SystemExit(__doc__)
    for language in LANGUAGES:
        (DATA / language).mkdir(parents=True, exist_ok=True)
    # Until everything is there, data/ is not up to date.
    STAMP.unlink(missing_ok=True)
    scripts = sorted(s for s in TOOLS.glob("build_*.py") if s.name not in APART)
    for script in [*(s for s in scripts if s not in LAST), *LAST]:
        print(f"\n== {script.name}", flush=True)
        subprocess.run([sys.executable, "-B", script], check=True)
    STAMP.write_text(stamp(), "utf-8")


if __name__ == "__main__":
    main()
