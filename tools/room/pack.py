"""Turns the rendered layers into the small files in assets/room.

    python pack.py <folder with wide_plate.png ...> <assets/room>

Prints the numbers that src/study.rs needs (where each piece was cut out).
"""
import sys
import numpy as np
from PIL import Image, ImageFilter

src, dst = sys.argv[1:3]
load = lambda v, l: Image.open(f"{src}/{v}_{l}.png")


def box(mask, pad, size):
    """The smallest rectangle around everything in the mask."""
    ys, xs = np.where(mask)
    w, h = size
    even = lambda a: int(a) // 4 * 4
    l, t = even(max(xs.min() - pad, 0)), even(max(ys.min() - pad, 0))
    r, b = min(even(xs.max() + pad) + 4, w), min(even(ys.max() + pad) + 4, h)
    return l, t, r, b


for v in ("wide", "tall"):
    plate = load(v, "plate").convert("RGB")
    size = plate.size
    plate.save(f"{dst}/{v}.jpg", quality=91, subsampling=0, optimize=True)
    light = load(v, "light").convert("RGB")
    light.save(f"{dst}/{v}_light.jpg", quality=90, subsampling=0, optimize=True)
    say = lambda name, b: print(f"{v} {name}: [{b[0]/size[0]:.6f}, {b[1]/size[1]:.6f}, {(b[2]-b[0])/size[0]:.6f}, {(b[3]-b[1])/size[1]:.6f}]")

    soft = lambda im, r: np.asarray(im.filter(ImageFilter.GaussianBlur(r)), "f4")
    # Everything but the wanted corner of the picture only differs by a little noise.
    def only(mask, l, t, r_, b_):
        out = np.zeros_like(mask); w, h = size
        c = np.s_[int(t * h):int(b_ * h), int(l * w):int(r_ * w)]
        out[c] = mask[c]
        return out

    # The stand without a cover, with all of the light that the cover holds back. The
    # outermost 1/14 on each side is blended into the picture.
    bare = load(v, "bare").convert("RGB")
    b = (0.15, 0.28, 0.45, 0.86) if v == "wide" else (0.0, 0.37, 0.72, 0.82)
    b = tuple(int(x * n) // 4 * 4 for x, n in zip(b, size * 2))
    bare.crop(b).save(f"{dst}/{v}_bare.jpg", quality=90, subsampling=0, optimize=True)
    say("bare", b)

    # How much of the light the tonearm takes away.
    s, p = soft(load(v, "shadow").convert("RGB"), 1.2), soft(plate, 1.2)
    ratio = np.clip((s.sum(2) + 6) / (p.sum(2) + 6), 0, 1)
    ratio = np.where(ratio > 0.975, 1.0, ratio)
    small = Image.fromarray((ratio * 255).astype("u1")).filter(ImageFilter.MedianFilter(5))
    b = box(only(np.asarray(small) < 236, *((0.36, 0.55, 0.66, 0.90) if v == "wide" else (0.14, 0.66, 0.90, 0.88))), 16, size)
    cut = small.crop(b)
    cut.resize((cut.width // 2, cut.height // 2), Image.LANCZOS).save(f"{dst}/{v}_shadow.png", optimize=True)
    say("shadow", b)

    arm = load(v, "arm")
    b = box(np.asarray(arm)[..., 3] > 0, 6, size)
    arm.crop(b).save(f"{dst}/{v}_arm.png", optimize=True)
    say("arm", b)
