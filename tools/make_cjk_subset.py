#!/usr/bin/env python3
# =============================================================================
# EH3D-PHOENIX-CAD - tools/make_cjk_subset.py
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
# GPL-3.0-or-later - see LICENSE
# =============================================================================
"""Makes the two small fonts the PDF sheets embed for Japanese and Chinese.

The sheets (PDF) of the drawings write their own words in every language of the program. The 14 standard fonts of PDF have no Japanese or Chinese
glyph, so the program carries a subset of Noto Sans CJK (SIL Open Font License 1.1, see docs/THIRD_PARTY_NOTICES): the characters that the sources
of the program write for the two languages, plus the Latin and punctuation of the sheets, as a TrueType font with quadratic outlines and a format 12
character map only, kept in crates/eh3d-phoenix-cad/fonts. The program cuts that font down again to the characters of each sheet when it writes it.

Run (needs the fontTools package and the two full fonts, which are not kept in the repository):

    py -3 tools/make_cjk_subset.py --jp NotoSansCJKjp-Regular.otf --sc NotoSansCJKsc-Regular.otf

The full fonts are at https://github.com/notofonts/noto-cjk (Sans/OTF/Japanese and Sans/OTF/SimplifiedChinese). The list of characters is read from the
sources, so run it again when a text in Japanese or Chinese gains a character the subset lacks: the test `every_character_of_the_sources_has_a_glyph` says so.
Exit code: 0 done, 1 a font has none of the characters it was asked for, 2 wrong use.
"""
import argparse
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCES = ROOT / "crates"
OUT = ROOT / "crates" / "eh3d-phoenix-cad" / "fonts"

# the ranges that hold the characters of Japanese and Chinese text and their punctuation
RANGES = [(0x2E80, 0x2FDF), (0x3000, 0x30FF), (0x3190, 0x31FF), (0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xF900, 0xFAFF), (0xFF00, 0xFFEF), (0x2010, 0x203F)]


def wanted_chars():
    chars = set(chr(c) for c in range(0x20, 0x7F))
    chars |= set(chr(c) for c in range(0xA0, 0x100))
    chars |= set("⌀−–—°±µ≤≥∅Ωμ")
    for path in sorted(SOURCES.rglob("*.rs")):
        for ch in path.read_text(encoding="utf-8", errors="replace"):
            if any(lo <= ord(ch) <= hi for lo, hi in RANGES):
                chars.add(ch)
    return chars


def make(src, dest, chars):
    from fontTools import subset
    from fontTools.ttLib import TTFont, newTable
    from fontTools.pens.cu2quPen import Cu2QuPen
    from fontTools.pens.ttGlyphPen import TTGlyphPen
    from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

    opts = subset.Options()
    opts.layout_features = []
    opts.hinting = False
    opts.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14]
    opts.notdef_outline = True
    opts.glyph_names = False
    opts.drop_tables += ["GSUB", "GPOS", "GDEF", "vhea", "vmtx", "VORG", "BASE", "DSIG", "STAT", "MVAR", "HVAR", "avar", "fvar", "gasp", "meta"]
    font = TTFont(str(src))
    cmap = font.getBestCmap()
    present = sorted(c for c in chars if ord(c) in cmap)
    if not any(ord(c) > 0x2E80 for c in present):
        print(f"{src}: none of the characters asked for", file=sys.stderr)
        return None
    sub = subset.Subsetter(opts)
    sub.populate(unicodes=[ord(c) for c in present])
    sub.subset(font)
    # CFF outlines to quadratic ones
    order = font.getGlyphOrder()
    glyphs = font.getGlyphSet()
    quad = {}
    for name in order:
        pen = TTGlyphPen(glyphs)
        glyphs[name].draw(Cu2QuPen(pen, 1.0, reverse_direction=True))
        quad[name] = pen.glyph()
    font["loca"] = newTable("loca")
    glyf = font["glyf"] = newTable("glyf")
    glyf.glyphOrder = order
    glyf.glyphs = quad
    del font["CFF "]
    glyf.compile(font)
    hmtx = font["hmtx"]
    for name in order:
        g = quad[name]
        g.recalcBounds(glyf)
        hmtx[name] = (hmtx[name][0], getattr(g, "xMin", 0))
    maxp = font["maxp"] = newTable("maxp")
    maxp.tableVersion = 0x00010000
    maxp.numGlyphs = len(order)
    for key in ("maxZones", "maxTwilightPoints", "maxStorage", "maxFunctionDefs", "maxInstructionDefs", "maxStackElements", "maxSizeOfInstructions", "maxComponentElements"):
        setattr(maxp, key, 0)
    maxp.maxZones = 1
    maxp.maxPoints = maxp.maxContours = maxp.maxCompositePoints = maxp.maxCompositeContours = maxp.maxComponentDepth = 0
    maxp.recalc(font)
    post = font["post"]
    post.formatType = 3.0
    post.extraNames = []
    post.mapping = {}
    font.sfntVersion = "\x00\x01\x00\x00"
    # one character map: format 12, Windows, full Unicode
    table = CmapSubtable.newSubtable(12)
    table.platformID, table.platEncID, table.language = 3, 10, 0
    table.cmap = {c: n for c, n in font.getBestCmap().items()}
    font["cmap"].tables = [table]
    font["head"].indexToLocFormat = 1
    for t in ("OS/2",):
        if t in font:
            os2 = font[t]
            os2.ulUnicodeRange1 = os2.ulUnicodeRange2 = os2.ulUnicodeRange3 = os2.ulUnicodeRange4 = 0
    dest.parent.mkdir(parents=True, exist_ok=True)
    font.save(str(dest))
    return len(order), len(present)


def main():
    ap = argparse.ArgumentParser(description="the Japanese and Chinese fonts of the PDF sheets")
    ap.add_argument("--jp", required=True, type=pathlib.Path)
    ap.add_argument("--sc", required=True, type=pathlib.Path)
    a = ap.parse_args()
    chars = wanted_chars()
    print(f"{len(chars)} characters wanted")
    bad = False
    for name, src in (("NotoSansCJKjp-subset.ttf", a.jp), ("NotoSansCJKsc-subset.ttf", a.sc)):
        done = make(src, OUT / name, chars)
        if done is None:
            bad = True
            continue
        size = (OUT / name).stat().st_size
        print(f"{name}: {done[0]} glyphs, {done[1]} characters, {size} bytes")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
