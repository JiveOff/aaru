#!/usr/bin/env python3
"""Refait toutes les données et images après une mise à jour du jeu.

    python3 tools/update.py [commit]

Dernières données publiques par défaut. Relire `git diff data/` après coup,
puis recompiler. Les numéros de paquets (src/protocol.rs) changent aussi à
chaque version du jeu, mais ne sont pas dans ces données.
"""

import subprocess
import sys
from pathlib import Path

from source import source

TOOLS = Path(__file__).resolve().parent


def main():
    # Le même commit pour tous, même si le dépôt change entre-temps.
    with source(sys.argv[1] if len(sys.argv) > 1 else None, ["README.md"]) as game:
        commit = game.commit
        print(game.title, commit, flush=True)
    for script in [*sorted(TOOLS.glob("build_*.py")), TOOLS / "fetch_images.py"]:
        print(f"\n== {script.name}", flush=True)
        subprocess.run([sys.executable, "-B", script, commit], check=True)


if __name__ == "__main__":
    main()
