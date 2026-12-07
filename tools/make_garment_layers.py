"""Draws the worn-garment layer textures (AP1-AP3, research D): assets/.../entity/citizen/garment_<kind>.png.

One greyscale 64x64 texture per garment kind (thermals, shirt, trousers, jacket, duster, parka, hat,
cap), in the player-model UV layout the garment models use (`engine/citizens.rs` `garment_model`):
head (0,0), body (16,16), arm (40,16), leg (0,16), plus a hat brim box at (0,32) and a cap visor box
at (0,48). Only the parts a kind covers are painted; the rest stays transparent. The game tints the
texture per garment (material, quality, tainted: `citizens::tint`), so the grey carries only the
cut, the seams, the trim and a little weave; no colour is drawn here.

Run: python -I tools/make_garment_layers.py
"""

import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DIR = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "citizen")

BASE = 236
TRIM = 168
DARK = 140
LIGHT = 255
KINDS = ["thermals", "shirt", "trousers", "jacket", "duster", "parka", "hat", "cap"]

# Cube origins and sizes (width, height, depth) in the 64x64 garment layout.
HEAD = ((0, 0), (8, 8, 8))
BODY = ((16, 16), (8, 12, 4))
ARM = ((40, 16), (4, 12, 4))
LEG = ((0, 16), (4, 12, 4))
BRIM = ((0, 32), (12, 1, 12))
VISOR = ((0, 48), (8, 1, 3))

# Face shading: the cut reads from every side (tint multiplies this).
SHADE = {"top": 1.0, "bottom": 0.7, "front": 1.0, "back": 0.93, "right": 0.88, "left": 0.88}


def faces(u, v, w, h, d):
    """Box faces as (name, x, y, width, height); the side faces' rows run top to bottom."""
    return [
        ("top", u + d, v, w, d),
        ("bottom", u + d + w, v, w, d),
        ("right", u, v + d, d, h),
        ("front", u + d, v + d, w, h),
        ("left", u + d + w, v + d, d, h),
        ("back", u + d + w + d, v + d, w, h),
    ]


def noise(x, y, k):
    """A small deterministic weave: a checker plus a hashed speckle, -5..+5."""
    n = (x * 73856093) ^ (y * 19349663) ^ (k * 83492791)
    speck = ((n >> 7) % 5) - 2
    return speck + (3 if (x + y) % 2 == 0 else -3)


def paint(px, cube, k, fn):
    """Paints one box: `fn(face, i, j, w, h)` gives a grey (0-255) or None to leave it clear."""
    (u, v), (w, h, d) = cube
    for name, x, y, fw, fh in faces(u, v, w, h, d):
        for j in range(fh):
            for i in range(fw):
                g = fn(name, i, j, fw, fh)
                if g is None:
                    continue
                g = int(g * SHADE[name]) + noise(x + i, y + j, k)
                g = max(0, min(255, g))
                px[x + i, y + j] = (g, g, g, 255)


def body_fn(kind):
    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        g = BASE
        if face == "top":
            return g
        front = face == "front"
        centre = front and i in (w // 2 - 1, w // 2)
        if kind == "thermals":
            g = BASE - (10 if j % 2 else 0)  # ribbing
            if j == 0 or j == h - 1:
                g = TRIM + 30
        elif kind == "shirt":
            if j == h - 1:
                g = TRIM + 40  # hem
            if front and j <= 1 and w // 2 - 2 <= i <= w // 2 + 1:
                g = TRIM  # collar
            if face in ("left", "right") and i == 0:
                g = BASE - 22  # side seam
        elif kind == "jacket":
            if j == h - 1:
                g = TRIM  # hem
            if j == 0:
                g = TRIM + 20  # collar
            if centre:
                g = DARK  # zip
            if front and 7 <= j <= 8 and (1 <= i <= 2 or w - 3 <= i <= w - 2):
                g = TRIM + 40  # pockets
        elif kind == "duster":
            if j == h - 1:
                g = TRIM
            if j == 0:
                g = TRIM + 20
            if front and i == w // 2 - 1 and j % 3 == 1:
                g = DARK  # buttons
            if j == 7:
                g = TRIM + 10  # belt
        elif kind == "parka":
            if j <= 1:
                g = LIGHT  # fur collar
                if (i + j) % 2:
                    g = LIGHT - 26
            elif j == h - 1:
                g = TRIM + 30
            if j >= 2 and centre:
                g = DARK  # zip
            if j == 8:
                g = TRIM + 20  # drawstring
            if front and 6 <= j <= 7 and (1 <= i <= 2 or w - 3 <= i <= w - 2):
                g = TRIM + 40
        return g

    return f


def arm_fn(kind):
    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        if face == "top":
            return BASE
        reach = {"thermals": 11, "shirt": 10, "jacket": 11, "duster": 11, "parka": 11}[kind]
        if j >= reach:
            return None
        g = BASE
        if kind == "thermals":
            g = BASE - (10 if j % 2 else 0)
            if j == reach - 1:
                g = TRIM + 30
        elif kind == "shirt":
            if j == reach - 1:
                g = TRIM + 40
            if j == 0 and face in ("front", "back"):
                g = BASE - 14  # shoulder seam
        elif kind == "jacket":
            if j == reach - 1:
                g = TRIM
        elif kind == "duster":
            if j == reach - 1:
                g = TRIM
        elif kind == "parka":
            if j >= reach - 2:
                g = LIGHT - (26 if (i + j) % 2 else 0)  # fur cuff
        return g

    return f


def leg_fn(kind):
    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        if face == "top":
            return BASE
        reach = {"thermals": 12, "trousers": 12, "duster": 9, "parka": 7}[kind]
        if j >= reach:
            return None
        g = BASE
        if kind == "thermals":
            g = BASE - (10 if j % 2 else 0)
            if j == reach - 1:
                g = TRIM + 30
        elif kind == "trousers":
            if j == 0:
                g = TRIM + 30  # waistband
            if j == reach - 1:
                g = TRIM + 20  # cuff
            if face == "front" and 5 <= j <= 6 and 1 <= i <= w - 2:
                g = BASE - 22  # knee patch
            if face in ("left", "right") and i == 0:
                g = BASE - 20  # seam
        elif kind == "duster":
            if j == reach - 1:
                g = TRIM
            if face == "front" and i == 0:
                g = BASE - 24  # the coat's slit
        elif kind == "parka":
            if j == reach - 1:
                g = LIGHT - (26 if (i + j) % 2 else 0)
        return g

    return f


def head_fn(kind):
    rows = 3 if kind == "hat" else 2

    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        if face == "top":
            return BASE
        if j >= rows:
            return None
        if j == rows - 1:
            return DARK if kind == "hat" else TRIM  # band
        return BASE

    return f


def solid(grey):
    return lambda face, i, j, w, h: None if face == "bottom" and grey > 200 else grey


def main():
    os.makedirs(DIR, exist_ok=True)
    for n, kind in enumerate(KINDS):
        img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
        px = img.load()
        if kind in ("thermals", "shirt", "jacket", "duster", "parka"):
            paint(px, BODY, n, body_fn(kind))
            paint(px, ARM, n, arm_fn(kind))
        if kind in ("thermals", "trousers", "duster", "parka"):
            paint(px, LEG, n, leg_fn(kind))
        if kind in ("hat", "cap"):
            paint(px, HEAD, n, head_fn(kind))
        if kind == "hat":
            paint(px, BRIM, n, lambda face, i, j, w, h: BASE - 24 if face != "top" else BASE)
        if kind == "cap":
            paint(px, VISOR, n, lambda face, i, j, w, h: TRIM + 30)
        out = os.path.join(DIR, f"garment_{kind}.png")
        img.save(out)
        print("wrote", out)


main()
