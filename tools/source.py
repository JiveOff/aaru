"""Données publiques du jeu : https://gitlab.com/Dimbreath/animegamedata2

Une seule requête `git`, limitée aux fichiers utiles : le site bloque vite les
téléchargements fichier par fichier.
"""

import json
import subprocess
import tempfile
from contextlib import contextmanager
from pathlib import Path

REPO = "https://gitlab.com/Dimbreath/animegamedata2.git"
DATA = Path(__file__).resolve().parent.parent / "data"
LANGUAGES = ["en", "fr"]


class Source:
    def __init__(self, root, commit, title):
        self.root, self.commit, self.title = Path(root), commit, title

    def read(self, path):
        return json.loads((self.root / path).read_text("utf-8"))

    def text(self, language):
        """Tous les textes du jeu dans une langue."""
        return {k: v for path in text_files([language]) for k, v in self.read(path).items()}


def text_files(languages=LANGUAGES):
    return [f"TextMap/TextMap{kind}{l.upper()}.json" for l in languages for kind in ("_Medium", "")]


@contextmanager
def source(commit, paths):
    """`commit` vide : le plus récent. `paths` : fichiers, ou dossiers finis par /."""
    with tempfile.TemporaryDirectory() as root:

        def git(*args):
            done = subprocess.run(["git", "-C", root, *args], check=True, stdout=subprocess.PIPE)
            return done.stdout.decode().strip()

        git("init", "-q")
        git("remote", "add", "origin", REPO)
        git("config", "remote.origin.promisor", "true")
        git("config", "remote.origin.partialclonefilter", "blob:none")
        git("sparse-checkout", "set", "--no-cone", *(f"/{p}" for p in paths))
        git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit or "HEAD")
        git("-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD")
        yield Source(root, git("rev-parse", "HEAD"), git("log", "-1", "--format=%s"))


def write(name, lines, language=""):
    out = DATA / language / name
    out.parent.mkdir(exist_ok=True)
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
