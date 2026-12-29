"""Prepares the two bundled text fonts (both SIL Open Font License).

Some of their outlines begin with a point that is off the curve, which not every
system reads correctly. This moves the start of each contour to a point on the
curve. No shape changes. Because they are modified copies they get their own names.

    cd tools/original-fonts; python3 ../fix_fonts.py ArchivoBlack-Regular.ttf AbrilFatface-Regular.ttf"""
import sys
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.ttLib.scaleUpem import scale_upem
from fontTools.ttLib.tables._g_l_y_f import GlyphCoordinates

OUT = Path(__file__).resolve().parent.parent / "assets"
for src, family in zip(sys.argv[1:], ("LyricWall Sans", "LyricWall Serif")):
    f = TTFont(src)
    # A finer grid, so that points halfway between two others are exact.
    scale_upem(f, f["head"].unitsPerEm * 2)
    glyf = f["glyf"]
    moved = 0
    for name in glyf.keys():
        g = glyf[name]
        if g.numberOfContours <= 0:
            continue
        pts, flags, ends, start = [], [], [], 0
        for end in g.endPtsOfContours:
            p, k = list(g.coordinates[start:end + 1]), [b & 1 for b in g.flags[start:end + 1]]
            if not k[0]:
                if 1 not in k:
                    # Only curve controls: the point halfway between two is implied.
                    p = [((p[0][0] + p[-1][0]) / 2, (p[0][1] + p[-1][1]) / 2)] + p
                    assert all(v == int(v) for v in p[0]), name
                    k = [1] + k
                i = k.index(1)
                p, k = p[i:] + p[:i], k[i:] + k[:i]
                moved += 1
            pts += p
            flags += k
            ends.append(len(pts) - 1)
            start = end + 1
        g.coordinates, g.flags, g.endPtsOfContours = GlyphCoordinates(pts), bytearray(flags), ends
        g.removeHinting()
    for t in ("fpgm", "prep", "cvt ", "gasp", "DSIG", "hdmx", "VDMX", "LTSH"):
        if t in f:
            del f[t]
    for r in f["name"].names:
        if r.nameID in (1, 4, 16):
            r.string = family
        elif r.nameID in (2, 17):
            r.string = "Regular"
        elif r.nameID in (3, 6):
            r.string = family.replace(" ", "")
    f["OS/2"].usWeightClass = 400
    f["OS/2"].fsSelection = (f["OS/2"].fsSelection & ~0x21) | 0x40
    f["head"].macStyle = 0
    to = OUT / (family.replace(" ", "") + ".ttf")
    f.save(to)
    print(to.name, moved, "contours moved,", to.stat().st_size, "bytes")
