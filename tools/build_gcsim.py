#!/usr/bin/env python3
"""Génère data/gcsim.json : personnages, armes et ensembles connus de gcsim.

    python3 tools/build_gcsim.py

Source : https://github.com/genshinsim/gcsim (MIT), toujours la dernière version.
"""

import json
import re
import subprocess
import tempfile
from pathlib import Path

from source import write

REPO = "https://github.com/genshinsim/gcsim.git"
FILES = {"characters": "character", "weapons": "weapon", "sets": "artifact"}


def main():
    with tempfile.TemporaryDirectory() as root:

        def git(*args):
            subprocess.run(["git", "-C", root, *args], check=True)

        git("clone", "-q", "--depth", "1", "--filter=blob:none", "--sparse", REPO, ".")
        git("sparse-checkout", "set", "--no-cone", "/pkg/shortcut/")
        table = {}
        for name, file in FILES.items():
            code = (Path(root) / f"pkg/shortcut/{file}.dm.go").read_text("utf-8")
            table[name] = sorted(set(re.findall(r'^\s*"([^"]+)":\s+keys\.', code, re.M)))
            assert len(table[name]) > 50, f"{file} : format changé"
    write("gcsim.json", [json.dumps(table, separators=(",", ":"))])
    print({k: len(v) for k, v in table.items()})


if __name__ == "__main__":
    main()
