"""Makes the fonts of this folder from Inter's release. Only to run for a new version of Inter.

python3 -m pip install fonttools && python3 crates/aaru-core/src/fonts/make.py

Keeps the letters of European languages, for a small executable: Windows and Linux draw the
others with their own fonts. All digits get the same width, for columns to line up and figures
that change not to move what follows. Inter's license reserves no name, so the result can still
be called Inter: see config/LICENSE-inter.
"""

import hashlib
import io
import urllib.request
import zipfile
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

URL = "https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip"
SHA256 = "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e"
# Those that the interface uses.
WEIGHTS = ["Regular", "Medium", "SemiBold", "Bold"]
KEPT = [
    *range(0x20, 0x250),  # Latin
    *range(0x2B0, 0x370),  # accents
    *range(0x370, 0x530),  # Greek, Cyrillic
    *range(0x1E00, 0x1F00),  # Vietnamese and others
    *range(0x2000, 0x2070),  # punctuation and spaces
    *range(0x20A0, 0x20D0),  # currencies
    *range(0x2100, 0x2400),  # arrows, mathematics
    *range(0x25A0, 0x2800),  # shapes, ticks
]
# Without Inter's contextual forms, which change what is written: "->" becomes an arrow.
FEATURES = ["ccmp", "kern", "locl", "mark", "mkmk"]
FONTS = Path(__file__).parent


def same_width(font):
    """Uses the digits of the `tnum` feature everywhere."""
    table = font["GSUB"].table
    swaps = {}
    for record in table.FeatureList.FeatureRecord:
        if record.FeatureTag == "tnum":
            for index in record.Feature.LookupListIndex:
                for part in table.LookupList.Lookup[index].SubTable:
                    swaps.update(getattr(part, "ExtSubTable", part).mapping)
    for table in font["cmap"].tables:
        for digit in range(ord("0"), ord("9") + 1):
            if table.isUnicode() and digit in table.cmap:
                name = table.cmap[digit]
                table.cmap[digit] = swaps.get(name, name)
    names = font.getBestCmap()
    widths = {font["hmtx"][names[ord(digit)]][0] for digit in "0123456789"}
    assert len(widths) == 1, widths


def main():
    with urllib.request.urlopen(URL) as answer:
        archive = answer.read()
    assert hashlib.sha256(archive).hexdigest() == SHA256, "not the expected archive"
    archive = zipfile.ZipFile(io.BytesIO(archive))
    for weight in WEIGHTS:
        file = archive.read(f"extras/ttf/Inter-{weight}.ttf")
        font = TTFont(io.BytesIO(file), recalcTimestamp=False)
        same_width(font)
        options = subset.Options(layout_features=FEATURES, hinting=False)
        # Medium and SemiBold are only part of the "Inter" family by names 16 and 17.
        options.name_IDs = ["*"]
        maker = subset.Subsetter(options)
        maker.populate(unicodes=KEPT)
        maker.subset(font)
        font.save(FONTS / f"Inter-{weight}.ttf")
    license = archive.read("LICENSE.txt").decode()
    (FONTS.parents[3] / "config/LICENSE-inter").write_text(license.replace("\r\n", "\n"))


if __name__ == "__main__":
    main()
