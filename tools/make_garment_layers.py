"""Draws the worn-garment layer textures (AP1-AP3, #200):
- assets/.../entity/citizen/garment_<kind>.png (8 greyscale 64x64 layers tinted per material/quality/taint)
- assets/.../entity/equipment/humanoid/prisoner_uniform.png (64x32 chest/arms armor layer)
- assets/.../entity/equipment/humanoid_leggings/prisoner_uniform.png (64x32 leggings armor layer)

Uses vanilla humanoid armor UV proportions and shading: cylindrical falloff, crisp dark seams,
collars, lapels, belts/buckles, pockets, knee reinforcements, fur cuffs/collars, and subtle weave.

Run: python -I tools/make_garment_layers.py
"""

import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CITIZEN_DIR = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "citizen")
EQUIP_HUMANOID = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "equipment", "humanoid")
EQUIP_LEGGINGS = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "equipment", "humanoid_leggings")

KINDS = ["thermals", "shirt", "trousers", "jacket", "duster", "parka", "hat", "cap"]

# Cube origins and sizes (width, height, depth) in the 64x64 / 64x32 humanoid layout.
HEAD = ((0, 0), (8, 8, 8))
BODY = ((16, 16), (8, 12, 4))
ARM = ((40, 16), (4, 12, 4))
LEG = ((0, 16), (4, 12, 4))
BRIM = ((0, 32), (12, 1, 12))
VISOR = ((0, 48), (8, 1, 3))

# Vanilla-style directional face shading.
SHADE = {"top": 1.06, "bottom": 0.68, "front": 1.0, "back": 0.92, "right": 0.86, "left": 0.86}


def clamp(v):
    return max(0, min(255, int(round(v))))


def faces(u, v, w, h, d):
    return [
        ("top", u + d, v, w, d),
        ("bottom", u + d + w, v, w, d),
        ("right", u, v + d, d, h),
        ("front", u + d, v + d, w, h),
        ("left", u + d + w, v + d, d, h),
        ("back", u + d + w + d, v + d, w, h),
    ]


def weave(x, y, k):
    """Subtle organic fabric/leather micro-grain (-6..+6), like vanilla leather armor."""
    n = ((x * 73856093) ^ (y * 19349663) ^ (k * 83492791)) & 0xFFFFFFFF
    speck = ((n >> 9) % 7) - 3
    twill = 2 if (x + y) % 2 == 0 else -2
    return speck + twill


def cyl_shade(i, j, w, h):
    """Soft cylindrical + top-down vanilla armor shading factor (0.84..1.08)."""
    cx = (w - 1) * 0.5
    dx = abs(i - cx) / max(1.0, cx)
    edge = 1.0 - 0.13 * (dx * dx)
    vert = 1.06 - 0.14 * (j / max(1.0, h - 1))
    return edge * vert


def paint_grey(px, cube, k, fn):
    (u, v), (w, h, d) = cube
    for name, x, y, fw, fh in faces(u, v, w, h, d):
        for j in range(fh):
            for i in range(fw):
                g = fn(name, i, j, fw, fh)
                if g is None:
                    continue
                if isinstance(g, tuple):
                    val, scale = g
                else:
                    val, scale = g, True
                if scale:
                    val = val * SHADE[name] * cyl_shade(i, j, fw, fh) + weave(x + i, y + j, k)
                else:
                    val = val * SHADE[name] + weave(x + i, y + j, k) * 0.5
                c = clamp(val)
                px[x + i, y + j] = (c, c, c, 255)


def body_fn(kind):
    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        if face == "top":
            return 224 if kind != "parka" else 248
        front = face == "front"
        back = face == "back"
        side = face in ("left", "right")
        g = 228

        if kind == "thermals":
            g = 224 - (14 if j % 2 else 0)
            if j == 0:
                g = 158
            elif j == h - 1:
                g = 166
            if front and j <= 1 and 2 <= i <= 5:
                g = 132 if j == 0 else 160
            if side and i in (0, w - 1):
                g -= 18
            return g

        if kind == "shirt":
            if j == 0:
                g = 168
            elif j == h - 1:
                g = 152  # hem shadow
            elif j == h - 2:
                g = 192
            if front:
                # Laced V-neck collar & yoke
                if j == 0 and 2 <= i <= 5:
                    return (96, False)
                if j == 1 and i in (2, 5):
                    g = 154
                if j == 1 and i in (3, 4):
                    return (118, False)
                if j == 2 and i in (3, 4):
                    g = 168
                if j == 3 and i in (3, 4):
                    g = 202
                if j == 1 and i in (0, 1, 6, 7):
                    g = 242  # lit shoulder yoke
            if back and j == 1:
                g = 196  # back yoke seam
            if side and i == 1:
                g = 164  # side seam
            return g

        if kind == "jacket":
            if j == 0:
                g = 162  # collar
            elif j == h - 1:
                g = 138  # dark banded hem
            elif j == h - 2:
                g = 168
            if front:
                # Lapels + buttoned center placket
                if j <= 2 and i in (2, 5):
                    g = 244  # lapel edge highlight
                if j == 0 and i in (3, 4):
                    return (92, False)
                if j >= 1 and i in (3, 4):
                    g = 122 if (j % 3 == 0 and i == 3) else 156
                # Hip pockets
                if 7 <= j <= 9 and (i in (1, 2) or i in (5, 6)):
                    g = 148 if j == 7 else 188
            if back and j == 2:
                g = 176
            if side and i == 1:
                g = 154
            return g

        if kind == "duster":
            if j == 0:
                g = 156
            elif j == h - 1:
                g = 142
            if front:
                # Wide riding lapels + double-breasted buttons
                if j <= 3 and i in (1, 2, 5, 6):
                    g = 238 if i in (2, 5) else 206
                if j == 0 and i in (3, 4):
                    return (88, False)
                if j >= 1 and i in (3, 4):
                    g = 114 if (j in (3, 5, 10) and i == 3) else 148
                # Waist belt + brass buckle highlight
                if j == 7:
                    g = 116
                if j == 7 and i in (3, 4):
                    return (248, False)
                if j == 8:
                    g = 176  # belt cast shadow
            else:
                if j == 7:
                    g = 122  # belt all around
                elif j == 8:
                    g = 176
            if side and i == 1:
                g = 152
            return g

        if kind == "parka":
            # Thick fur-trimmed collar, quilted baffles, toggle placket
            if j <= 1:
                return (252 if (i + j) % 2 == 0 else 218, False)
            if j == 2:
                g = 160  # shadow under fur collar
            elif j in (5, 8):
                g = 172  # horizontal quilt baffle seam
            elif j == 9:
                g = 142  # drawstring waist
            elif j == h - 1:
                return (246 if (i + j) % 2 == 0 else 212, False)  # fur hem
            if front:
                if j >= 2 and i in (3, 4):
                    g = 116 if j in (3, 6, 9) else 154
                if 6 <= j <= 8 and (i in (1, 2) or i in (5, 6)):
                    g = 158 if j == 6 else 198
            return g

        return g

    return f


def arm_fn(kind):
    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        if face == "top":
            return 236
        reach = {"thermals": 11, "shirt": 10, "jacket": 11, "duster": 11, "parka": 11}[kind]
        if j >= reach:
            return None
        g = 226
        if kind == "thermals":
            g = 222 - (14 if j % 2 else 0)
            if j == reach - 1:
                g = 160
        elif kind == "shirt":
            if j == 0:
                g = 176  # shoulder seam
            if j == reach - 1:
                g = 156  # folded cuff
            elif j == reach - 2:
                g = 198
        elif kind == "jacket":
            if j == 0:
                g = 172
            if j == reach - 1:
                g = 136
            elif j == reach - 2:
                g = 166
        elif kind == "duster":
            if j == 0:
                g = 168
            if j == reach - 1:
                g = 134
            elif j == reach - 2:
                g = 164
        elif kind == "parka":
            if j in (3, 6):
                g = 174  # quilted sleeve baffle
            if j >= reach - 2:
                return (250 if (i + j) % 2 == 0 else 214, False)  # fur cuff
        return g

    return f


def leg_fn(kind):
    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        if face == "top":
            return 210
        reach = {"thermals": 12, "trousers": 12, "duster": 9, "parka": 7}[kind]
        if j >= reach:
            return None
        g = 222
        if kind == "thermals":
            g = 220 - (14 if j % 2 else 0)
            if j == reach - 1:
                g = 160
        elif kind == "trousers":
            if j == 0:
                g = 136  # waistband / belt
                if face == "front" and i == 3:
                    return (242, False)  # buckle glints at inner hip
            elif j == 1:
                g = 176
            elif j == reach - 1:
                g = 144  # hem cuff
            elif j == reach - 2:
                g = 178
            if face == "front" and 5 <= j <= 7 and 1 <= i <= 2:
                g = 192 if j == 5 else (164 if j == 7 else 206)  # reinforced knee patch
            if face in ("left", "right") and i == 1:
                g = 164  # outer seam
        elif kind == "duster":
            if j == reach - 1:
                g = 142
            if face == "front" and i == 3:
                return None  # open coat-tail slit in front
            if face == "front" and i == 2:
                g = 152  # coat-tail inner hem
        elif kind == "parka":
            if j == 3:
                g = 174
            if j >= reach - 2:
                return (248 if (i + j) % 2 == 0 else 214, False)  # fur hem
        return g

    return f


def head_fn(kind):
    rows = 4 if kind == "hat" else 3

    def f(face, i, j, w, h):
        if face == "bottom":
            return None
        if face == "top":
            # Creased crown on hat, stitched panels on cap
            if kind == "hat" and 3 <= i <= 4 and 1 <= j <= 6:
                return 176
            if kind == "cap" and (i == 3 or j == 3):
                return 192
            return 234
        if j >= rows:
            return None
        if j == rows - 1:
            if kind == "hat":
                if face == "front" and i in (3, 4):
                    return (240, False)  # hatband buckle
                return 118  # dark hatband
            return 152  # cap band
        if j == 0:
            return 240  # top crown highlight
        return 222

    return f


def paint_prisoner_uniform():
    """64x32 vanilla humanoid armor layers for prisoner_tunic (humanoid) and prisoner_trousers (humanoid_leggings)."""
    orange = (194, 106, 52)
    cream = (224, 216, 198)
    trim = (112, 62, 34)

    def stripe_col(j, shade_k, grain):
        base = cream if (j % 3 == 1) else orange
        return (
            clamp(base[0] * shade_k + grain),
            clamp(base[1] * shade_k + grain),
            clamp(base[2] * shade_k + grain),
            255,
        )

    def paint_rgb(px, cube, k, fn):
        (u, v), (w, h, d) = cube
        for name, x, y, fw, fh in faces(u, v, w, h, d):
            for j in range(fh):
                for i in range(fw):
                    col = fn(name, i, j, fw, fh, x + i, y + j, k)
                    if col is not None:
                        px[x + i, y + j] = col

    # Layer 1: chest + arms (humanoid/prisoner_uniform.png, 64x32)
    img1 = Image.new("RGBA", (64, 32), (0, 0, 0, 0))
    px1 = img1.load()

    def p_body(face, i, j, w, h, gx, gy, k):
        if face == "bottom":
            return None
        sk = SHADE[face] * cyl_shade(i, j, w, h)
        gr = weave(gx, gy, k)
        if face == "top":
            return (clamp(orange[0] * sk + gr), clamp(orange[1] * sk + gr), clamp(orange[2] * sk + gr), 255)
        if face == "front" and j == 0 and 2 <= i <= 5:
            return (clamp(trim[0] * 0.7), clamp(trim[1] * 0.7), clamp(trim[2] * 0.7), 255)
        if j in (0, h - 1):
            return (clamp(trim[0] * sk + gr), clamp(trim[1] * sk + gr), clamp(trim[2] * sk + gr), 255)
        return stripe_col(j, sk, gr)

    def p_arm(face, i, j, w, h, gx, gy, k):
        if face == "bottom" or j >= 10:
            return None
        sk = SHADE[face] * cyl_shade(i, j, w, h)
        gr = weave(gx, gy, k)
        if face == "top":
            return (clamp(orange[0] * sk + gr), clamp(orange[1] * sk + gr), clamp(orange[2] * sk + gr), 255)
        if j == 9:
            return (clamp(trim[0] * sk + gr), clamp(trim[1] * sk + gr), clamp(trim[2] * sk + gr), 255)
        return stripe_col(j, sk, gr)

    paint_rgb(px1, BODY, 91, p_body)
    paint_rgb(px1, ARM, 92, p_arm)
    os.makedirs(EQUIP_HUMANOID, exist_ok=True)
    img1.save(os.path.join(EQUIP_HUMANOID, "prisoner_uniform.png"))

    # Layer 2: leggings (humanoid_leggings/prisoner_uniform.png, 64x32)
    img2 = Image.new("RGBA", (64, 32), (0, 0, 0, 0))
    px2 = img2.load()

    def p_waist(face, i, j, w, h, gx, gy, k):
        if face == "bottom" or j < 9:
            return None
        sk = SHADE[face] * cyl_shade(i, j, w, h)
        gr = weave(gx, gy, k)
        if j == 9:
            return (clamp(trim[0] * sk + gr), clamp(trim[1] * sk + gr), clamp(trim[2] * sk + gr), 255)
        return stripe_col(j, sk, gr)

    def p_leg(face, i, j, w, h, gx, gy, k):
        if face == "bottom":
            return None
        sk = SHADE[face] * cyl_shade(i, j, w, h)
        gr = weave(gx, gy, k)
        if face == "top":
            return (clamp(trim[0] * sk), clamp(trim[1] * sk), clamp(trim[2] * sk), 255)
        if j in (0, h - 1):
            return (clamp(trim[0] * sk + gr), clamp(trim[1] * sk + gr), clamp(trim[2] * sk + gr), 255)
        return stripe_col(j, sk, gr)

    paint_rgb(px2, BODY, 93, p_waist)
    paint_rgb(px2, LEG, 94, p_leg)
    os.makedirs(EQUIP_LEGGINGS, exist_ok=True)
    img2.save(os.path.join(EQUIP_LEGGINGS, "prisoner_uniform.png"))


def main():
    os.makedirs(CITIZEN_DIR, exist_ok=True)
    for n, kind in enumerate(KINDS):
        img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
        px = img.load()
        if kind in ("thermals", "shirt", "jacket", "duster", "parka"):
            paint_grey(px, BODY, n, body_fn(kind))
            paint_grey(px, ARM, n, arm_fn(kind))
        if kind in ("thermals", "trousers", "duster", "parka"):
            paint_grey(px, LEG, n, leg_fn(kind))
        if kind in ("hat", "cap"):
            paint_grey(px, HEAD, n, head_fn(kind))
        if kind == "hat":
            paint_grey(px, BRIM, n, lambda face, i, j, w, h: 172 if face == "bottom" else (228 if face == "top" else 188))
        if kind == "cap":
            paint_grey(px, VISOR, n, lambda face, i, j, w, h: 158 if face == "bottom" else 192)
        out = os.path.join(CITIZEN_DIR, f"garment_{kind}.png")
        img.save(out)
        print("wrote", out)
    paint_prisoner_uniform()
    print("wrote prisoner_uniform humanoid + leggings layers")


if __name__ == "__main__":
    main()
