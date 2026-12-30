#!/usr/bin/env python3
"""Builds data/teyvat_marks.json: which point of the official map each number of Teyvat.me's
own map is.

    python3 tools/build_marks.py

Source: https://github.com/tawan475/teyvat.me-tracker (MIT), at the commit of sources.toml. It
publishes the table for those who host the site themselves. A number is never given again:
an old table only lacks the newest points.
"""

import json
import subprocess
import tempfile
from pathlib import Path

from source import sources, write

FILE = "self-host/map-import-ids.json"


def main():
    with tempfile.TemporaryDirectory() as root:

        def git(*args):
            subprocess.run(["git", "-C", root, *args], check=True)

        site = sources()["marks"]
        git("init", "-q")
        git("remote", "add", "origin", site["url"])
        git("config", "remote.origin.promisor", "true")
        git("config", "remote.origin.partialclonefilter", "blob:none")
        git("sparse-checkout", "set", "--no-cone", f"/{FILE}")
        git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", site["commit"])
        git("-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD")
        table = json.loads((Path(root) / FILE).read_text("utf-8"))
    assert table["v"] == 1 and table["source"] == "h", "format changed"
    # Map of the site, scene of the game, first number, then the steps between the points.
    runs = table["runs"]
    count = sum(len(points.split(",")) for *_, points in runs)
    assert count == table["rows"] > 90_000, "format changed"
    write("teyvat_marks.json", [json.dumps(runs, separators=(",", ":"))])
    print(f"{count} points")


if __name__ == "__main__":
    main()
