#!/usr/bin/env python3
"""Builds data/banners.json: what each event banner had on offer, and when.

    python3 tools/build_banners.py

Source: github.com/MadeBaruna/paimon-moe (MIT). The game data does not list
banners. The site adds them by hand, sometimes days after an update: change its
commit in sources.toml when the 50/50s of recent wishes are not shown.
"""

import json
import re
import tomllib
from urllib.request import urlopen

from source import DATA, sources

URL = "https://raw.githubusercontent.com/MadeBaruna/paimon-moe/{}/src/data/banners.js"
KINDS = {"character": "characters", "weapon": "weapons", "chronicled": "chronicled"}


def simplify(name):
    """Same as `simplify` in crates/aaru-core/src/wishes/wish_files.rs."""
    return "".join(c for c in name.lower() if c.isalnum())


def main():
    names = tomllib.loads((DATA / "en" / "names.toml").read_text("utf-8"))
    ids = {}
    for table in ("characters", "weapons"):
        for id_, name in names[table].items():
            key = simplify(name)
            # Test copies share the name of the real one, which comes first.
            ids[key] = min(int(id_), ids.get(key, int(id_)))

    with urlopen(URL.format(sources()["banners"]["commit"]), timeout=60) as response:
        script = response.read().decode()
    table = {}
    for kind, key in KINDS.items():
        section = re.search(rf"^  {key}: \[\n(.*?)^  \],", script, re.S | re.M)[1]
        banners = []
        for block in re.findall(r"^    \{\n(.*?)^    \},", section, re.S | re.M):
            text = lambda name: re.search(rf"^      {name}: '(.*?)'", block, re.M)[1]
            featured = re.search(r"^      featured: \[(.*?)\]", block, re.S | re.M)[1]
            items = [simplify(item) for item in re.findall(r"['\"](.+?)['\"]", featured)]
            for item in items:
                if item not in ids:
                    raise SystemExit(f"{text('name')}: unknown item {item}")
            banners.append(
                {
                    "start": text("start").replace(" ", "T"),
                    "end": text("end").replace(" ", "T"),
                    # The same moment everywhere, given in UTC+8. Otherwise, the
                    # same hour on every server.
                    "start_together": "timezoneDependent: true" in block,
                    "end_together": "timezoneDependentEnd: true" in block,
                    "featured": [ids[item] for item in items],
                }
            )
        table[kind] = banners
        print(f"{kind}: {len(banners)} banners, until {max(b['end'] for b in banners)}")
    lines = [
        f"{json.dumps(kind)}: [\n" + ",\n".join(json.dumps(b) for b in banners) + "\n]"
        for kind, banners in table.items()
    ]
    (DATA / "banners.json").write_text("{\n" + ",\n".join(lines) + "\n}\n", "utf-8")


if __name__ == "__main__":
    main()
