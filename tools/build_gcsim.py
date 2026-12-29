#!/usr/bin/env python3
"""Builds data/gcsim.json: characters, weapons and sets known to gcsim.

    python3 tools/build_gcsim.py

Source: https://github.com/genshinsim/gcsim (AGPL-3.0), at the commit of sources.toml.
"""

import json
import re
import subprocess
import tempfile
from pathlib import Path

from source import sources, write

FILES = {"characters": "character", "weapons": "weapon", "sets": "artifact"}


def main():
    with tempfile.TemporaryDirectory() as root:

        def git(*args):
            subprocess.run(["git", "-C", root, *args], check=True)

        gcsim = sources()["gcsim"]
        git("init", "-q")
        git("remote", "add", "origin", gcsim["url"])
        git("config", "remote.origin.promisor", "true")
        git("config", "remote.origin.partialclonefilter", "blob:none")
        git("sparse-checkout", "set", "--no-cone", "/pkg/shortcut/")
        git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", gcsim["commit"])
        git("-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD")
        table = {}
        for name, file in FILES.items():
            code = (Path(root) / f"pkg/shortcut/{file}.dm.go").read_text("utf-8")
            table[name] = sorted(set(re.findall(r'^\s*"([^"]+)":\s+keys\.', code, re.M)))
            assert len(table[name]) > 50, f"{file}: format changed"
    write("gcsim.json", [json.dumps(table, separators=(",", ":"))])
    print({k: len(v) for k, v in table.items()})


if __name__ == "__main__":
    main()
