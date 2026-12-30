"""Public game data: https://gitlab.com/Dimbreath/animegamedata2

A single `git` request, limited to the files needed: the site quickly blocks
file-by-file downloads.
"""

import json
import subprocess
import tempfile
import tomllib
import zlib
from contextlib import contextmanager
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
DATA = TOOLS.parent / "data"
SOURCES = TOOLS / "sources.toml"
LANGUAGES = ["en", "fr"]

# Which scripts and sources data/ was made with, for crates/aaru-core/build.rs.
STAMP = DATA / "made-with"


def sources():
    return tomllib.loads(SOURCES.read_text("utf-8"))


def stamp():
    """Same as `stamp` in crates/aaru-core/build.rs."""
    crc = 0
    for path in sorted([*TOOLS.glob("*.py"), SOURCES], key=lambda p: p.name):
        crc = zlib.crc32(path.read_bytes().replace(b"\r", b""), crc)
    return str(crc)


class Source:
    def __init__(self, root, commit, title):
        self.root, self.commit, self.title = Path(root), commit, title

    def read(self, path):
        return json.loads((self.root / path).read_text("utf-8"))

    def text(self, language):
        """All the game's text in one language."""
        return {k: v for path in text_files([language]) for k, v in self.read(path).items()}


def text_files(languages=LANGUAGES):
    return [f"TextMap/TextMap{kind}{l.upper()}.json" for l in languages for kind in ("_Medium", "")]


@contextmanager
def source(commit, paths):
    """Empty `commit`: the one of sources.toml. `paths`: files, or folders ending in /."""
    game = sources()["game"]
    with tempfile.TemporaryDirectory() as root:

        def git(*args):
            done = subprocess.run(["git", "-C", root, *args], check=True, stdout=subprocess.PIPE)
            return done.stdout.decode().strip()

        git("init", "-q")
        git("remote", "add", "origin", game["url"])
        git("config", "remote.origin.promisor", "true")
        git("config", "remote.origin.partialclonefilter", "blob:none")
        git("sparse-checkout", "set", "--no-cone", *(f"/{p}" for p in paths))
        git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit or game["commit"])
        git("-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD")
        yield Source(root, git("rev-parse", "HEAD"), git("log", "-1", "--format=%s"))


def write(name, lines, language=""):
    out = DATA / language / name
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
