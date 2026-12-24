"""Draw the ten melee weapon sprites in every material (#496). Shapes are ours; the ramps come from Foundry's ingots."""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets/foundry_settlements/textures/item"

# Dark to light: outline, soft outline, shadow, middle, light, shine.
MATERIALS = {
    "steel": ((40, 41, 43), (61, 63, 67), (82, 85, 90), (110, 113, 120), (149, 154, 160), (200, 204, 210)),
    "plasteel": ((49, 63, 69), (79, 94, 106), (108, 130, 146), (151, 177, 191), (190, 212, 221), (234, 246, 249)),
    "uranium": ((39, 48, 36), (60, 70, 46), (84, 100, 60), (119, 138, 86), (158, 181, 129), (206, 224, 170)),
    "jade": ((27, 46, 35), (31, 79, 52), (54, 111, 80), (83, 157, 117), (125, 196, 160), (190, 236, 212)),
    "gold": ((92, 48, 4), (138, 75, 6), (192, 125, 16), (230, 172, 28), (250, 214, 74), (255, 247, 184)),
}
WOOD = ((43, 30, 19), (74, 53, 35), (106, 78, 52), (142, 107, 72))
LEATHER = ((44, 24, 18), (78, 42, 30), (116, 66, 46), (150, 92, 64))

CELLS = [(x, y) for y in range(16) for x in range(16)]


def along(x, y):
    """Distance along the weapon, from the grip (0) in the lower left to the tip (30) in the upper right."""
    return x - y + 15


def across(x, y):
    """Distance across it: negative is the lit upper left side."""
    return x + y - 15


def band(start, end, low, high):
    return {c for c in CELLS if start <= along(*c) <= end and low <= across(*c) <= high}


class Sprite:
    def __init__(self):
        self.pixels = {}

    def shaft(self, start, end, ramp, ring=0):
        """A round handle three cells across; `ring` winds a dark turn round it every so many steps."""
        for cell in band(start, end, -1, 1):
            a, s = along(*cell), across(*cell)
            tone = 1 if s < 0 else 0 if s > 0 else 3 if (a // 2) % 2 else 2
            if ring and s <= 0 and (a // 2) % ring == 0:
                tone = 0 if s else 1
            if a in (start, start + 1) or a >= end:
                tone = min(tone, 1)
            self.pixels[cell] = ramp[tone]

    def part(self, mask, ramp, tone):
        """A solid part: a dark edge (softer where the light falls) round cells toned by `tone(a, s)`."""
        for x, y in mask:
            open_lit = (x - 1, y) not in mask or (x, y - 1) not in mask
            open_dark = (x + 1, y) not in mask or (x, y + 1) not in mask
            shade = 0 if open_dark else 1 if open_lit else tone(along(x, y), across(x, y))
            self.pixels[(x, y)] = ramp[shade]

    def image(self):
        out = Image.new("RGBA", (16, 16))
        for cell, colour in self.pixels.items():
            out.putpixel(cell, (*colour, 255))
        return out


def spans(rows):
    """The cells between `low` and `high` along the weapon, for each distance across it."""
    return {c for c in CELLS if across(*c) in rows and rows[across(*c)][0] <= along(*c) <= rows[across(*c)][1]}


def knife(metal):
    s = Sprite()
    s.shaft(4, 11, LEATHER, 2)
    back = {-2: 21, -1: 22, 0: 25, 1: 26, 2: 25}
    s.part({c for c in band(12, 26, -2, 2) if along(*c) <= back[across(*c)]}, metal, lambda a, c: 3 if c < 0 else 5)
    s.part(band(11, 13, -3, 3), WOOD, lambda a, c: 3)
    return s


def gladius(metal):
    s = Sprite()
    s.shaft(3, 9, LEATHER, 2)
    point = {26: 2, 27: 1, 28: 0}
    s.part({c for c in band(11, 28, -3, 3) if abs(across(*c)) <= point.get(along(*c), 3)}, metal, lambda a, c: 5 if c < 0 else 2 if c == 0 else 4)
    s.part(band(9, 12, -5, 5), WOOD, lambda a, c: 3 if c < 0 else 2)
    s.part(band(1, 4, -2, 2), WOOD, lambda a, c: 3)
    return s


def longsword(metal):
    s = Sprite()
    s.shaft(2, 8, LEATHER, 2)
    s.part(band(9, 30, -2, 2), metal, lambda a, c: 5 if c < 0 else 4 if c == 0 else 3)
    s.part(band(8, 10, -7, 7), metal, lambda a, c: 4 if c < 0 else 2)
    s.part(band(0, 2, -2, 2), metal, lambda a, c: 4)
    return s


def ikwa(metal):
    s = Sprite()
    s.shaft(2, 14, WOOD)
    leaf = {14: 1, 15: 2, 16: 2, 17: 3, 18: 3, 19: 3, 20: 3, 21: 3, 22: 3, 23: 3, 24: 3, 25: 2, 26: 2, 27: 2, 28: 2, 29: 1}
    s.part({c for c in band(14, 29, -4, 4) if abs(across(*c)) <= leaf[along(*c)]}, metal, lambda a, c: 5 if c < 0 else 1 if c == 0 else 3)
    s.part(band(11, 14, -1, 1), LEATHER, lambda a, c: 3)
    return s


def spear(metal):
    s = Sprite()
    s.shaft(0, 20, WOOD)
    leaf = {21: 2, 22: 3, 23: 3, 24: 3, 25: 3, 26: 2, 27: 2, 28: 2, 29: 1, 30: 0}
    s.part({c for c in band(21, 30, -3, 3) if abs(across(*c)) <= leaf[along(*c)]}, metal, lambda a, c: 5 if c < 0 else 4 if c == 0 else 2)
    s.part(band(18, 21, -1, 1), LEATHER, lambda a, c: 3)
    return s


def axe(metal):
    s = Sprite()
    s.shaft(2, 25, WOOD)
    s.part(spans({-7: (17, 23), -6: (15, 24), -5: (15, 25), -4: (16, 24), -3: (17, 23), **{s: (17, 23) for s in range(-2, 3)}}), metal, lambda a, c: 5 if c <= -5 else 4 if c <= -3 else 3 if c < 0 else 2)
    return s


BREACH_ROWS = {
    -9: (11, 21), -8: (9, 22), -7: (8, 23), -6: (9, 24), -5: (11, 24), -4: (14, 23), -3: (16, 22), -2: (16, 22), -1: (16, 22),
    0: (16, 22), 1: (16, 22), 2: (16, 22), 3: (17, 21), 4: (17, 21), 5: (18, 21), 6: (18, 20), 7: (18, 20),
}


def breach_axe(metal):
    s = Sprite()
    s.shaft(0, 25, WOOD)
    s.part(spans(BREACH_ROWS), metal, lambda a, c: 5 if c <= -6 else 4 if c <= -3 else 3 if c < 1 else 2)
    return s


def club(metal):
    s = Sprite()
    s.shaft(1, 9, LEATHER, 2)
    wide = lambda a: 2 if a < 15 else 3 if a < 20 else 4 if a < 28 else 3
    s.part({c for c in band(9, 29, -4, 4) if abs(across(*c)) <= wide(along(*c))}, metal, lambda a, c: 1 if a in (18, 19) else 5 if c < -1 else 4 if c < 0 else 3 if c < 2 else 2)
    return s


# Half the mace head's width at each step along it: flanges that swell out and draw in to a knob.
MACE_HEAD = {16: 1, 17: 2, 18: 3, 19: 4, 20: 5, 21: 6, 22: 5, 23: 6, 24: 5, 25: 4, 26: 3, 27: 2, 28: 2, 29: 1}


def mace(metal):
    s = Sprite()
    s.shaft(1, 15, WOOD)
    s.part({c for c in CELLS if abs(across(*c)) <= MACE_HEAD.get(along(*c), -1)}, metal, lambda a, c: 1 if c in (-2, 2) else 5 if c < -2 else 4 if c < 1 else 3 if c < 2 else 2)
    s.part(band(13, 15, -2, 2), metal, lambda a, c: 4)
    return s


def warhammer(metal):
    s = Sprite()
    s.shaft(0, 29, WOOD)
    s.part(band(18, 26, -7, 5), metal, lambda a, c: 1 if c in (-4, 2) else 5 if c < -4 else 4 if c < 0 else 3 if c < 2 else 2)
    return s


WEAPONS = (knife, gladius, longsword, ikwa, spear, axe, breach_axe, club, mace, warhammer)


def main():
    for material, ramp in MATERIALS.items():
        for weapon in WEAPONS:
            weapon(ramp).image().save(OUT / f"{material}_{weapon.__name__}.png")
    print(f"Wrote {len(MATERIALS) * len(WEAPONS)} weapon sprites")


if __name__ == "__main__":
    main()
