#!/usr/bin/env python3
"""Makes the static cuts of the poster type again: uvx --from fonttools python scripts/cuts.py

A normal build doesn't need this: the cuts are in the repository. uvx comes with uv, https://docs.astral.sh/uv.

gpui has no width axis, so every second width between 50 and 150 is a font of its own at weight 900. The typeface has
masters only at 50, 100 and 150: between them everything runs in straight lines, so those three carry the kerning and
the other cuts only shapes. Glyphs have the same numbers in all of them.
"""
import io
import pathlib
import shutil

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

FONTS = pathlib.Path(__file__).resolve().parent.parent / "crates/ui/assets/fonts"
SOURCE, OUT = FONTS / "Anybody-Variable.ttf", FONTS / "poster"
MASTERS = (50, 100, 150)
LATIN = [*range(0x20, 0x7F), *range(0xA0, 0x180), 0x2013, 0x2014, 0x2018, 0x2019, 0x201A, 0x201C, 0x201D, 0x201E, 0x2022,
         0x2026, 0x2039, 0x203A, 0x20AC, 0x2122, 0x2190, 0x2192, 0x2212]
# Changed copies get a name of their own, so nobody takes them for the original.
FAMILY = "Freshcoat Poster"
SHAPES_ONLY = ("GPOS", "GSUB", "GDEF")


def cut(width: int) -> bytes:
    font = instancer.instantiateVariableFont(TTFont(SOURCE), {"wdth": width, "wght": 900})
    options = subset.Options()
    options.hinting = False
    options.glyph_names = False
    options.name_IDs = [0, 13, 14]
    options.layout_features = ["kern", "ccmp", "locl", "mark", "mkmk"]
    options.drop_tables += ["STAT", "DSIG", "gasp", "prep", "MVAR"]
    options.notdef_outline = True
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=LATIN)
    subsetter.subset(font)
    if width not in MASTERS:
        for table in SHAPES_ONLY:
            if table in font:
                del font[table]
    family, script = f"{FAMILY} {width}", f"FreshcoatPoster-{width}"
    for number, text in {1: family, 2: "Regular", 3: script, 4: family, 6: script}.items():
        font["name"].setName(text, number, 3, 1, 0x409)
    font["OS/2"].usWidthClass = 5
    font["head"].fontRevision = 1.0
    font.recalcTimestamp = False
    font["head"].created = font["head"].modified = 0
    data = io.BytesIO()
    font.save(data)
    return data.getvalue()


OUT.mkdir(exist_ok=True)
for old in OUT.glob("*.ttf"):
    old.unlink()
total = 0
for width in range(50, 151, 2):
    data = cut(width)
    total += len(data)
    (OUT / f"{width}.ttf").write_bytes(data)
shutil.copyfile(FONTS / "OFL-Anybody.txt", OUT / "OFL.txt")
print(f"{len(range(50, 151, 2))} cuts, {total / 1e6:.2f} MB")
