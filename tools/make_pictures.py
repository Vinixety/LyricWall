"""Builds assets/Pictures.ttf: only the drawings listed in pictures.txt, taken from
Noto Emoji (SIL Open Font License) and moved to private code points U+E000 onwards,
one per line of the list.   make_pictures.py NotoEmoji[wght].ttf"""
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools import subset
from pathlib import Path
A = Path(__file__).resolve().parent.parent / "assets"
f = instantiateVariableFont(TTFont(sys.argv[1]), {"wght": 700})
cmap = f.getBestCmap()
want = [l.split()[0].replace("\ufe0f", "") for l in (A / "pictures.txt").read_text("utf-8").splitlines() if l.strip()]
missing = [w for w in want if ord(w) not in cmap]
assert not missing, missing
assert len(set(want)) == len(want), "the same picture is listed twice"
names = [cmap[ord(w)] for w in want]
o = subset.Options(layout_features=[], name_IDs=[0, 1, 2, 3, 4, 5, 6, 13, 14], notdef_outline=False, hinting=False, glyph_names=False)
s = subset.Subsetter(o)
s.populate(glyphs=names)
order = {n: i for i, n in enumerate(names)}
s.subset(f)
for t in f["cmap"].tables:
    t.cmap = {}
keep = [t for t in f["cmap"].tables if t.platformID == 3 and t.platEncID == 1][:1]
keep[0].cmap = {0xE000 + i: n for i, n in enumerate(names)}
f["cmap"].tables = keep
f["OS/2"].usFirstCharIndex, f["OS/2"].usLastCharIndex = 0xE000, 0xE000 + len(names) - 1
for r in f["name"].names:
    if r.nameID in (1, 4): r.string = "LyricWall Pictures"
    if r.nameID == 2: r.string = "Regular"
    if r.nameID in (3, 6): r.string = "LyricWallPictures"
f["OS/2"].usWeightClass = 400
f["OS/2"].fsSelection = (f["OS/2"].fsSelection & ~0x21) | 0x40
f["head"].macStyle = 0
f.save(A / "Pictures.ttf")
print(len(names), "pictures", (A / "Pictures.ttf").stat().st_size, "bytes")
