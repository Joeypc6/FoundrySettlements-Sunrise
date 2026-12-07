"""Draws the AP0 underwear-only citizen textures: assets/.../entity/citizen/underwear_<sex>_<skin>.png.

Each starts from the plain citizen texture (none_<sex>1_<skin>.png: face, hair, beard stay as
MineColonies draws them) and repaints the body, arms and legs: the base layer is bare skin with an
off-white undershirt (short sleeves, neckline, hem) and grey-brown shorts; the clothes layer on top
(jacket second skin) is cleared so nothing hides the underwear. Skin tone is sampled from the hand.

Run: python -I tools/make_underwear.py
"""

import json
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DIR = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "citizen")
DATA = os.path.join(ROOT, "src", "engine", "citizen_models.json")

SHIRT = (226, 222, 208, 255)
SHIRT_SHADE = (196, 191, 176, 255)
SHORTS = (112, 100, 88, 255)
SHORTS_SHADE = (88, 78, 68, 255)
CLEAR = (0, 0, 0, 0)


def shade(c, k):
    return (max(0, int(c[0] * k)), max(0, int(c[1] * k)), max(0, int(c[2] * k)), 255)


def faces(u, v, w, h, d):
    """Box faces as (name, x, y, width, height); y rows run top to bottom of the part for the sides."""
    return [
        ("top", u + d, v, w, d),
        ("bottom", u + d + w, v, w, d),
        ("right", u, v + d, d, h),
        ("front", u + d, v + d, w, h),
        ("left", u + d + w, v + d, d, h),
        ("back", u + d + w + d, v + d, w, h),
    ]


def paint(px, cube, part, skin):
    u, v = cube["uv"]
    w, h, d = (int(round(x)) for x in cube["size"])
    for name, x, y, fw, fh in faces(u, v, w, h, d):
        for j in range(fh):
            for i in range(fw):
                c = skin
                if part == "body":
                    if name == "bottom":
                        c = SHORTS
                    elif name == "top":
                        c = SHIRT
                    else:
                        c = SHORTS if j >= fh - 3 else SHIRT
                        if j == fh - 4:
                            c = SHIRT_SHADE  # hem
                        if j == fh - 3:
                            c = SHORTS_SHADE  # waistband
                        if name == "front" and j < 1 and fw // 2 - 2 <= i <= fw // 2 + 1:
                            c = shade(skin, 0.92)  # neckline
                elif part == "arm":
                    if name == "top":
                        c = SHIRT
                    elif name != "bottom":
                        c = SHIRT if j < 3 else skin
                        if j == 3:
                            c = SHIRT_SHADE  # sleeve hem
                elif part == "leg":
                    if name == "top":
                        c = SHORTS
                    elif name != "bottom":
                        c = SHORTS if j < 5 else skin
                        if j == 4:
                            c = SHORTS_SHADE  # shorts hem
                elif part == "chest":  # female breast boxes
                    c = SHIRT
                px[x + i, y + j] = c


def clear(px, cube):
    u, v = cube["uv"]
    w, h, d = (int(round(x)) for x in cube["size"])
    for _, x, y, fw, fh in faces(u, v, w, h, d):
        for j in range(fh):
            for i in range(fw):
                px[x + i, y + j] = CLEAR


def main():
    data = json.load(open(DATA, encoding="utf-8"))
    for sex in ("male", "female"):
        model = data["models"]["none_" + sex]
        for suf in data["suffixes"]:
            src = Image.open(os.path.join(DIR, f"none_{sex}1_{suf}.png")).convert("RGBA")
            px = src.load()
            # Skin: the lowest rows of the right arm's front face (the hand).
            arm = next(p for p in model["parts"] if p["name"] == "right_arm")["cubes"][0]
            u, v = arm["uv"]
            d = int(arm["size"][2])
            w = int(arm["size"][0])
            hand = [px[u + d + i, v + d + 11] for i in range(w)]
            skin = tuple(sum(p[k] for p in hand) // len(hand) for k in range(3)) + (255,)
            for part in model["parts"]:
                name = part["name"]
                kind = {"body": "body", "right_arm": "arm", "left_arm": "arm", "right_leg": "leg", "left_leg": "leg", "breast": "chest"}.get(name)
                if name == "dress":
                    for cube in part["cubes"]:
                        clear(px, cube)
                elif kind:
                    cubes = part["cubes"]
                    paint(px, cubes[0], kind, skin)
                    for cube in cubes[1:]:
                        if kind == "chest":
                            paint(px, cube, kind, skin)  # the second breast box over the first
                        else:
                            clear(px, cube)
            out = os.path.join(DIR, f"underwear_{sex}_{suf}.png")
            src.save(out)
            print("wrote", out, skin)


main()
