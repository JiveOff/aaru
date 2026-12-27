#!/usr/bin/env python3
"""Rebuilds all data and images after a game update.

    python3 tools/update.py [commit]

Latest public data by default. Review `git diff data/` afterwards, then
rebuild. Packet numbers (data/protocol.toml) also change with every game
version, but are not part of this data.
"""

import subprocess
import sys
from pathlib import Path

from source import source

TOOLS = Path(__file__).resolve().parent


def main():
    # The same commit for all, even if the repository changes meanwhile.
    with source(sys.argv[1] if len(sys.argv) > 1 else None, ["README.md"]) as game:
        commit = game.commit
        print(game.title, commit, flush=True)
    for script in [*sorted(TOOLS.glob("build_*.py")), TOOLS / "fetch_images.py"]:
        print(f"\n== {script.name}", flush=True)
        subprocess.run([sys.executable, "-B", script, commit], check=True)


if __name__ == "__main__":
    main()
