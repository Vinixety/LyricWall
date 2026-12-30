"""Makes two fonts, each one weight with the letters of European languages:
assets/LyricWallBook.ttf from Source Serif 4 (OFL)
    python make_text_fonts.py Book SourceSerif4[opsz,wght].ttf out.ttf
assets/LyricWallChat.ttf from Inter (OFL)
    python make_text_fonts.py Chat Inter[opsz,wght].ttf out.ttf"""
import sys
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

kind = sys.argv[1]
axes, weight = {"Book": ({"opsz": 40, "wght": 380}, 400), "Chat": ({"opsz": 26, "wght": 620}, 600)}[kind]
f = instantiateVariableFont(TTFont(sys.argv[2]), axes, inplace=False)
o = subset.Options()
o.layout_features, o.hinting, o.name_IDs, o.notdef_outline = [], False, [0, 13, 14], True
s = subset.Subsetter(o)
s.populate(unicodes=[*range(0x20, 0x7F), *range(0xA0, 0x180), 0x218, 0x219, 0x21A, 0x21B, *range(0x370, 0x3D0), *range(0x400, 0x460), 0x490, 0x491,
                     *range(0x1EA0, 0x1EFA), 0x2013, 0x2014, 0x2018, 0x2019, 0x201A, 0x201C, 0x201D, 0x201E, 0x2026, 0x20AC])
s.subset(f)
n = f["name"]
name = f"LyricWall {kind}"
for i, t in ((1, name), (2, "Regular"), (3, f"{name} 1"), (4, name), (6, f"LyricWall{kind}-Regular")):
    n.setName(t, i, 3, 1, 0x409)
f["OS/2"].usWeightClass, f["OS/2"].fsSelection = weight, 0x40
f.save(sys.argv[3])
print(len(f.getBestCmap()), "letters")
