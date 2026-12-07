"""Hand-drawn 16x16 icons for the 28 Foundry body parts and bionics (spec ART-part-icons).

Reproducible: `python tools/make_part_icons.py` writes
  assets/foundry_settlements/textures/item/<id>.png            gore-ON set (default item textures)
  art/icons-v2/contact-gore-on.png / contact-gore-off.png     contact sheets (1x + 4x, hotbar and chest mocks)
The gore-OFF (censored) set lives in textures/item/censored/<id>.png and is NOT generated here (kept unchanged from the old sealed cases).
peg_leg and wooden_hand keep their existing textures.

Each silhouette is a 16x16 grid of role letters; a 1 px darker outline is added automatically around the fill.
Roles: h light, m mid, d dark (top-left light), a/b/c secondary light/mid/dark, k darkest detail, w white highlight,
B/N blue power light (bright/dark), G/Y gold trim (bright/dark). '.' is transparent.
Bionics reuse the part silhouette with the steel palette, plus blue light and gold overlays.
"""
import os
import sys
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ITEMS = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "item")
OUT = os.path.join(ROOT, "art", "icons-v2")

SHAPES = {}

SHAPES["rod"] = """
................
...SSSSS........
...STTTS........
...SSSSS........
....hmd.........
....hmd.........
....hmd.........
....hmd.........
....hmd.........
....hmd.........
....hmd.........
....hmd.........
....hmd.....hh..
....hhmd....hmd.
.....hhmmmmmmd..
................
"""

SHAPES["heart"] = """
................
.........bb.....
...hhhh.mbbm....
..hwhhhmmmmmm...
..hhhhhmmmmdd...
..hhhhmmmmmmd...
..hhhmmmmmmmd...
...hhmmmmmmdd...
...hmmmmmmmdd...
....mmmmmmdd....
.....mmmmdd.....
......mmdd......
.......dd.......
................
................
................
"""

SHAPES["lung"] = """
................
.......aa.......
.......aa.......
..hhh..aa..mmm..
.hhhhhhaammmmmm.
.hwhhhh..mmmmmd.
.hhhhhh..mmmmmd.
.hhhhhh..mmmmmd.
.hhhhhm..mmmmdd.
.hhhhmm..mmmmdd.
.hhhmmm..mmmmdd.
..hmmmm..mmmddd.
...mmmd..mmdd...
................
................
................
"""

SHAPES["kidney"] = """
................
................
................
................
................
................
.....hhhhhh.....
...hhhhhhhmmm...
..hhhhhhhmmmmm..
..hhhhhh..mmmmd.
..hhhhm....mmmd.
...hmmm.aa..dd..
....ddd.ab......
........ab......
.........bb.....
................
"""

SHAPES["liver"] = """
................
................
................
................
..hhhhhhh.......
.hhhhhhhhhhh....
.hhwhhhhhmmmmmm.
.hhhhhhhmmmmmmd.
.hhhhhhmmmmmmdd.
.hmmmmmmmmmmddd.
..dddddddddd.aa.
............ab..
................
................
................
................
"""

SHAPES["stomach"] = """
................
...aa...........
...aa...........
...hhh..........
..hhhhhh........
..hhhhhhmm......
.hhwhhhmmmm.....
.hhhhhdmmmmmm...
.hhhhmmmdmmmmm..
.hhhmmmmmmdmmmd.
..hhmmmmmmmmmdd.
..hmmmdmmmmmddb.
...mmmmmmmmddbb.
....mmmmmddbbb..
......dddd.bb...
................
"""

SHAPES["eye"] = """
................
................
................
....hhhhhhh.....
...hhhhhhhhm....
...hhhaaahhm....
...hhaabbahm....
...hhabkkbam....
...hhaabbahm....
...hhhhhhhdd.e..
....mmmmmmd.ee..
..........ee....
..........e.....
................
................
................
"""

SHAPES["ear"] = """
................
.......hhhhh....
......hhhhhhhh..
.....hhhhmmmmhd.
.....hhhm..mmhd.
.....hhm.dd.mhd.
.....hhm.dk.mhd.
.....hhhm..mmhd.
.....hhhhmmmmhd.
.....hhhhhmmmmd.
......hhhhmmmd..
.......hhmmmd...
........hmmd....
........rdd.....
................
................
"""

SHAPES["jaw"] = """
................
................
..hhh......mmm..
..hhhw....wmmm..
..hhhr....rmmm..
..hhhw....wmmm..
..hhhr....rmmm..
..hhhhwwwwmmmd..
..hhhhhhhhmmmd..
...hhhhhhhmmd...
....hhhhmmdd....
.....dddddd.....
................
................
................
................
"""

SHAPES["nose"] = """
................
................
................
.......hh.......
......hwhh......
......hwhhm.....
.....hhhhhmd....
.....hhhhhmd....
....hhhhhhhmd...
....hhhhhhhmmd..
...hhhhhhhhhmmd.
...hhhd...dhhmd.
...rrrr...rrrr..
...rwwr...rwwr..
................
................
"""

SHAPES["arm"] = """
................
..rrrrr.........
..rwwwrm........
..hhhhhm........
..hhhhhmd.......
..hhhhhmd.......
..hhhhhmd.......
..hhhhhmd..hhh..
..hhhhhhhhhhhhm.
..hhhhhhhhhhhmm.
...hhhhhhhhhhmd.
....mmmmmmmmmmd.
................
................
................
................
"""

SHAPES["hand"] = """
................
.......h........
.......h.h......
.....h.h.h......
.....h.h.h.h....
.....h.h.h.h....
....hhhhhhhhm...
...hhhhhhhhhmd..
..hhhhhhhhhhmmd.
...hhhhhhhhhmmd.
....hhhhhhhmmmd.
.....hhhhhhmmd..
......rrrrrrm...
......rwwwwrm...
................
................
"""

SHAPES["leg"] = """
................
.......rrrrrr...
.......rwwwwrm..
.......hhhhhhm..
......hhhhhmmd..
......hhhhhmmd..
......hhhhhmmd..
.....hhhhhhmmd..
.....hhhhhhmmdd.
.....hhhhhhmmd..
.....hhhhmmd....
.....hhhhmd.....
....hhhhmd......
....hhhhmd......
...rwwrrd.......
................
"""

SHAPES["foot"] = """
................
................
........rrrr....
........rwwr....
........hwwm....
........hhhmd...
........hhhmd...
.....hhhhhhhmd..
..hhhhhhhhhhmmd.
.hhhhhhhhhhmmmd.
.hwhwhwhwhmmmmd.
.hhhhhhhhhmmmdd.
..ddddddddddddd.
................
................
................
"""

SHAPES["finger"] = """
................
................
............hh..
...........hwwh.
..........hwwhm.
.........hhhhmd.
........hhhhmd..
.......hhhmmd...
.......hhhmmd...
......hhhmmd....
.....hhhmmd.....
....hhhmmdd.....
....rwwmd.......
....rrrmd.......
................
................
"""

SHAPES["toe"] = """
................
................
................
................
................
.......hhhh.....
......hwwhhm....
.....hhwwhhmd...
.....hhhhhhmd...
....hhhhhhmmd...
....hhhhhmmd....
....rrrrrrd.....
....rwwrd.......
................
................
................
"""

# ---------------------------------------------------------------- palettes
def P(h, m, d, a=None, b=None, c=None, k=None, w=None, **kw):
    return dict(h=h, m=m, d=d, a=a or h, b=b or m, c=c or d, k=k or d, w=w or h, **kw)


RED = (180, 68, 60)
SKIN = P((232, 178, 142), (217, 160, 122), (168, 106, 72), a=(239, 232, 212), b=(207, 198, 176), c=(168, 106, 72), k=(122, 70, 50), w=(239, 232, 212), r=RED)
NATURAL_PAL = {
    "heart": P((216, 100, 90), (180, 68, 60), (122, 30, 30), a=(112, 126, 184), b=(90, 106, 168), w=(232, 150, 138)),
    "lung": P((232, 150, 150), (216, 138, 138), (168, 90, 96), a=(232, 216, 184), b=(196, 176, 148), w=(246, 196, 196)),
    "kidney": P((168, 80, 90), (122, 46, 52), (78, 26, 34), a=(232, 216, 184), b=(196, 176, 148), w=(200, 120, 128)),
    "liver": P((140, 64, 56), (107, 42, 36), (64, 22, 15), a=(90, 122, 58), b=(68, 98, 44), w=(170, 96, 84)),
    "stomach": P((226, 166, 150), (201, 134, 122), (142, 80, 72), a=(222, 120, 120), b=(176, 92, 96), w=(244, 200, 180)),
    "eye": P((239, 239, 230), (214, 214, 204), (168, 164, 158), a=(98, 140, 190), b=(74, 120, 176), c=(180, 68, 60), k=(16, 16, 24), w=(255, 255, 250), e=(180, 68, 60)),
    "ear": SKIN, "arm": SKIN, "hand": SKIN, "leg": SKIN, "foot": SKIN, "finger": SKIN, "toe": SKIN,
    "nose": SKIN,
    "jaw": P((207, 198, 168), (190, 178, 148), (140, 126, 100), a=(207, 198, 168), b=(190, 178, 148), c=(140, 126, 100), k=(96, 72, 56), w=(239, 232, 212), r=RED),
}
NATURAL_EDITS = {"lung": [(5, 4, "a"), (6, 4, "a"), (9, 4, "a"), (10, 4, "a"), (4, 5, "a"), (3, 6, "a"), (11, 5, "a"), (12, 6, "a")],
                 "stomach": [(x, 9, "d") for x in range(4, 9)] + [(x, 8, "d") for x in range(9, 11)],
                 "eye": [(3, 7, "c"), (4, 9, "c")], "jaw": [(7, 9, "r"), (8, 9, "r"), (9, 9, "r")]}

STEEL = P((180, 188, 196), (138, 146, 155), (86, 92, 102), a=(206, 212, 218), b=(160, 168, 176), c=(100, 106, 116), k=(30, 32, 38), w=(230, 234, 238),
          B=(79, 163, 255), N=(42, 111, 192), G=(216, 176, 74), Y=(160, 128, 48))
GRAPHITE = P((106, 112, 124), (90, 96, 108), (74, 79, 90), a=(130, 136, 148), b=(106, 112, 124), c=(58, 62, 72), k=(24, 26, 32), w=(150, 156, 168),
             B=(79, 163, 255), N=(42, 111, 192), G=(216, 176, 74), Y=(160, 128, 48))
IRON = P((168, 170, 176), (142, 144, 150), (106, 108, 116), a=(190, 192, 196), b=(150, 152, 158), c=(74, 79, 90), k=(50, 52, 60), w=(200, 202, 206),
         S=(122, 82, 48), T=(90, 60, 36), C=(199, 124, 72))
# relic: white-gold with a pale violet-white glow (V bright, v soft); no blue light
RELIC = P((250, 240, 200), (232, 206, 120), (180, 140, 52), a=(255, 250, 232), b=(232, 206, 120), c=(140, 106, 40), k=(70, 54, 24), w=(255, 255, 250),
              G=(240, 196, 80), V=(230, 217, 255), v=(184, 160, 232))
OUT_FLESH, OUT_STEEL = (42, 32, 24), (35, 38, 44)


def parse(txt):
    rows = txt.strip("\n").split("\n")
    assert len(rows) == 16, f"{len(rows)} rows"
    for i, r in enumerate(rows):
        assert len(r) == 16, f"row {i} width {len(r)}: {r!r}"
    return [list(r) for r in rows]


def render(grid, pal, outline):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    fill = [[grid[y][x] != "." for x in range(16)] for y in range(16)]
    for y in range(16):
        for x in range(16):
            ch = grid[y][x]
            if ch != ".":
                img.putpixel((x, y), pal[ch] + (255,))
                if x in (0, 15) or y in (0, 15):
                    raise SystemExit(f"fill touches the canvas edge at {x},{y}")
            elif any(0 <= x + dx < 16 and 0 <= y + dy < 16 and fill[y + dy][x + dx] for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                img.putpixel((x, y), outline + (255,))
    return img


def overlay(grid, edits):
    g = [r[:] for r in grid]
    for x, y, ch in edits:
        assert g[y][x] != ".", f"overlay on empty pixel {x},{y}"
        g[y][x] = ch
    return g


def retone(grid, mapping):
    return [[mapping.get(c, c) for c in r] for r in grid]


def gold_edge(g):
    """Gold trim on the top-left outline highlights (every body pixel with empty space left of or above it)."""
    out = [r[:] for r in g]
    for y in range(16):
        for x in range(16):
            if g[y][x] in "hamw" and (g[y][x - 1] == "." or g[y - 1][x] == "."):
                out[y][x] = "G"
    return out


G = {k: parse(v) for k, v in SHAPES.items()}
for k, e in NATURAL_EDITS.items():
    G[k] = overlay(G[k], e)
G["spine"] = parse("""
................
......hhhh......
.....hhhhmm.....
......mmdd......
.....hhhhhm.....
....hhhhhhmm....
.....mmmmdd.....
......hhhhh.....
.....hhhhhmm....
....hhhhhhhmm...
.....mmmmmdd....
......hhhhh.....
.....hhhhhmm....
......dddddd....
................
................
""")

NOFLESH = {"w": "a", "r": "m"}  # bionics never show bone or flesh red
BIONICS = {}


def bionic(id_, base, edits, pal=STEEL, remap=None, trim=False):
    g = retone(G[base], remap or NOFLESH)
    if trim:
        g = gold_edge(g)
    BIONICS[id_] = (overlay(g, edits), pal)


ARM_LIGHT = [(8, 9, "B"), (9, 9, "B"), (8, 10, "N")]
LEG_LIGHT = [(6, 8, "B"), (7, 8, "B"), (6, 9, "N")]
ARM_SEAMS = [(x, 4, "c") for x in range(2, 7)] + [(6, 8, "c"), (6, 9, "c"), (6, 10, "c"), (4, 9, "k"), (12, 8, "c"), (12, 9, "c")]
LEG_SEAMS = [(x, 5, "c") for x in range(6, 11)] + [(x, 12, "c") for x in range(4, 8)]
EYE_MAP = {"a": "B", "b": "N", "c": "d", "e": "d", "w": "a"}
bionic("bionic_heart", "heart", [(5, 6, "B"), (6, 6, "B"), (5, 7, "N")], remap={"a": "b", "b": "c", "w": "a", "r": "m"})
bionic("bionic_stomach", "stomach", [(8, 8, "B"), (9, 8, "B"), (8, 9, "N"), (4, 10, "c"), (6, 10, "c"), (10, 10, "c"), (12, 10, "c")], remap={"a": "b", "b": "c", "w": "a", "r": "m"})
bionic("bionic_eye", "eye", [], remap=EYE_MAP)
bionic("bionic_ear", "ear", [(6, 5, "B"), (6, 6, "B"), (7, 5, "N")])
bionic("bionic_arm", "arm", ARM_LIGHT + ARM_SEAMS)
bionic("bionic_leg", "leg", LEG_LIGHT + LEG_SEAMS)
bionic("bionic_spine", "spine", [(7, 8, "B"), (8, 8, "B"), (7, 9, "N")])
bionic("advanced_bionic_arm", "arm", ARM_LIGHT + [(10, 8, "G"), (10, 9, "G"), (10, 10, "G"), (10, 11, "G")] + ARM_SEAMS, pal=GRAPHITE, trim=True)
bionic("advanced_bionic_leg", "leg", LEG_LIGHT + LEG_SEAMS, pal=GRAPHITE, trim=True)
bionic("advanced_bionic_eye", "eye", [], pal=GRAPHITE, remap=EYE_MAP, trim=True)
ARCH_ARM = [(x, 9, "V") for x in range(7, 11)] + [(8, 10, "v"), (9, 10, "v")]
ARCH_LEG = [(7, 6, "V"), (7, 7, "V"), (7, 8, "V"), (7, 9, "V"), (6, 8, "v"), (8, 8, "v")]
bionic("relic_arm", "arm", ARCH_ARM + ARM_SEAMS, pal=RELIC, trim=True)
bionic("relic_leg", "leg", ARCH_LEG + LEG_SEAMS, pal=RELIC, trim=True)
bionic("relic_eye", "eye", [], pal=RELIC, remap={"a": "V", "b": "v", "c": "d", "e": "d", "w": "a"}, trim=True)
# simple prosthetics: dull iron with leather straps, no light
bionic("simple_prosthetic_arm", "rod", [], pal=IRON, remap={})
bionic("simple_prosthetic_leg", "leg", [(6, 4, "S"), (7, 4, "S"), (8, 4, "S"), (9, 4, "S"), (10, 4, "T"), (4, 12, "S"), (5, 12, "S"), (6, 12, "S"), (7, 12, "T")], pal=IRON)
bionic("cochlear_implant", "ear", [(6, 8, "a"), (7, 8, "a"), (8, 8, "a"), (9, 8, "a"), (7, 9, "C"), (8, 9, "C")], pal=IRON)

NATURAL = ["heart", "lung", "kidney", "liver", "stomach", "eye", "ear", "jaw", "arm", "hand", "leg", "foot", "finger", "toe", "nose"]
BIONIC_IDS = ["simple_prosthetic_arm", "simple_prosthetic_leg", "cochlear_implant", "bionic_arm", "bionic_leg", "bionic_eye", "bionic_ear", "bionic_spine",
              "bionic_heart", "bionic_stomach", "advanced_bionic_arm", "advanced_bionic_leg", "advanced_bionic_eye",
              "relic_arm", "relic_leg", "relic_eye"]
ALL = ["part_" + n for n in NATURAL] + BIONIC_IDS  # the 28 redrawn (each also has an unchanged <id>_clean.png)
RODS = ["peg_leg", "wooden_hand"]
FAMILIES = [  # one silhouette on purpose (bionics wear their part's outline); colour tells them apart
    {"part_arm", "bionic_arm", "advanced_bionic_arm", "relic_arm"}, {"part_leg", "simple_prosthetic_leg", "bionic_leg", "advanced_bionic_leg", "relic_leg"},
    {"part_eye", "bionic_eye", "advanced_bionic_eye", "relic_eye"}, {"part_ear", "bionic_ear", "cochlear_implant"}, {"part_heart", "bionic_heart"},
    {"part_stomach", "bionic_stomach"}]


def build():
    icons = {}
    for n in NATURAL:
        icons["part_" + n] = render(G[n], NATURAL_PAL[n], OUT_FLESH)
    for k, (g, pal) in BIONICS.items():
        icons[k] = render(g, pal, OUT_STEEL)
    return icons


def opaque(img):
    return {(x, y) for y in range(16) for x in range(16) if img.getpixel((x, y))[3] > 0}


def checks(icons):
    """Colour budget and pairwise silhouette IoU (< 0.75) over all 30 gore-ON icons. Returns the list of problems."""
    bad = []
    full = dict(icons)
    for r in RODS:
        full[r] = Image.open(os.path.join(ITEMS, r + ".png")).convert("RGBA")
    for n, im in icons.items():
        cols = {im.getpixel((x, y))[:3] for x, y in opaque(im)}
        if len(cols) > 12:
            bad.append(f"{n}: {len(cols)} colours (max 12)")
    names = list(full)
    for i, a in enumerate(names):
        for b in names[i + 1:]:
            if any(a in f and b in f for f in FAMILIES):
                continue
            ma, mb = opaque(full[a]), opaque(full[b])
            iou = len(ma & mb) / len(ma | mb)
            if iou >= 0.75:
                bad.append(f"{a} / {b}: silhouette IoU {iou:.2f}")
    return bad


def mean_colour(im):
    px = [im.getpixel(p)[:3] for p in opaque(im)]
    return [sum(c[i] for c in px) / len(px) for i in range(3)]


GROUPS = [
    ("organs + senses + jaw", ["part_heart", "part_lung", "part_kidney", "part_liver", "part_stomach", "part_eye", "part_ear", "part_jaw"]),
    ("limbs", ["part_arm", "part_hand", "part_leg", "part_foot", "part_finger", "part_toe", "peg_leg", "wooden_hand"]),
    ("bionics 1", ["simple_prosthetic_arm", "simple_prosthetic_leg", "cochlear_implant", "bionic_arm", "bionic_leg", "bionic_eye", "bionic_ear", "bionic_spine", "bionic_heart"]),
    ("bionics 2", ["bionic_stomach", "advanced_bionic_arm", "advanced_bionic_leg", "advanced_bionic_eye", "relic_arm", "relic_leg", "relic_eye"]),
]


def sheet(icons, label, path):
    names = ALL[:15] + RODS + ALL[15:]
    S, cols, pad, bg, slot = 4, 10, 8, (58, 58, 62), (139, 139, 139)
    cell = 16 * S + 12
    im = Image.new("RGB", (max(pad * 2 + cols * cell, 720), 1400), bg)
    d = ImageDraw.Draw(im)
    y = pad
    d.text((pad, y), label + " - 4x nearest-neighbour, all 30 items", fill=(255, 255, 255))
    y += 14
    for i, n in enumerate(names):
        cx, cy = pad + (i % cols) * cell, y + (i // cols) * (16 * S + 22)
        d.rectangle([cx, cy, cx + 16 * S + 1, cy + 16 * S + 1], fill=slot)
        big = icons[n].resize((16 * S, 16 * S), Image.NEAREST)
        im.paste(big, (cx + 1, cy + 1), big)
        d.text((cx, cy + 16 * S + 3), n.replace("part_", "").replace("_prosthetic", "_pros").replace("advanced_", "adv_")[:14], fill=(220, 220, 220))
    y += ((len(names) + cols - 1) // cols) * (16 * S + 22) + 6
    d.text((pad, y), "1x raw pixels", fill=(255, 255, 255))
    y += 14
    for i, n in enumerate(names):
        im.paste(icons[n], (pad + i * 17, y), icons[n])
    y += 24
    d.text((pad, y), "hotbar mocks: 1x row (slot 20 px, GUI scale 1) then GUI scale 2 row, per group", fill=(255, 255, 255))
    y += 14
    for gl, g in GROUPS:
        for i, n in enumerate(g):  # 1x
            sx = pad + i * 20
            d.rectangle([sx, y, sx + 19, y + 19], fill=(100, 100, 100), outline=(30, 30, 30))
            d.rectangle([sx + 2, y + 2, sx + 17, y + 17], fill=slot)
            im.paste(icons[n], (sx + 2, y + 2), icons[n])
        d.text((pad + 200, y + 4), gl, fill=(200, 200, 200))
        y += 22
        for i, n in enumerate(g):  # 2x
            sx = pad + i * 40
            d.rectangle([sx, y, sx + 39, y + 39], fill=(100, 100, 100), outline=(30, 30, 30))
            d.rectangle([sx + 4, y + 4, sx + 35, y + 35], fill=slot)
            big = icons[n].resize((32, 32), Image.NEAREST)
            im.paste(big, (sx + 4, y + 4), big)
        y += 46
    d.text((pad, y), "chest grid mock (GUI scale 3, 9 columns)", fill=(255, 255, 255))
    y += 14
    for i, n in enumerate(names):
        sx, sy = pad + (i % 9) * 54, y + (i // 9) * 54
        d.rectangle([sx, sy, sx + 53, sy + 53], fill=slot, outline=(55, 55, 55))
        big = icons[n].resize((48, 48), Image.NEAREST)
        im.paste(big, (sx + 3, sy + 3), big)
    y += ((len(names) + 8) // 9) * 54 + 6
    im.crop((0, 0, im.width, y)).save(path)


def write_models():
    mdir = os.path.join(ROOT, "assets", "foundry_settlements", "models", "item")
    for n in ALL:
        with open(os.path.join(mdir, n + "_clean.json"), "w", newline="\n") as f:
            f.write('{\n  "parent": "minecraft:item/generated",\n  "textures": {\n    "layer0": "foundry_settlements:item/%s_clean"\n  }\n}\n' % n)


def write_item_definitions():
    """Item definitions: range_dispatch on foundry_settlements:gore (1.0 = gore ON -> the gore model, else <id>_clean)."""
    idir = os.path.join(ROOT, "assets", "foundry_settlements", "items")
    for n in ALL:
        with open(os.path.join(idir, n + ".json"), "w", newline="\n") as f:
            f.write(
                '{\n  "model": {\n    "type": "minecraft:range_dispatch",\n    "property": "foundry_settlements:gore",\n'
                '    "fallback": {\n      "type": "minecraft:model",\n      "model": "foundry_settlements:item/%s_clean"\n    },\n'
                '    "entries": [\n      {\n        "threshold": 0.5,\n        "model": {\n          "type": "minecraft:model",\n'
                '          "model": "foundry_settlements:item/%s"\n        }\n      }\n    ]\n  }\n}\n' % (n, n)
            )


NOSE_CLEAN_GLYPH = [(7, 3), (8, 3), (7, 4), (8, 4), (6, 5), (7, 5), (8, 5), (9, 5)]  # rows 3-5 of the sealed case: a small nose


def write_nose_clean():
    """part_nose_clean.png: the jaw's sealed case (limb family) with a nose glyph on the label strip."""
    case = Image.open(os.path.join(ITEMS, "part_jaw_clean.png")).convert("RGBA")
    dark, light = case.getpixel((7, 4)), case.getpixel((4, 4))
    for x in range(3, 13):
        for y in (3, 4, 5):
            case.putpixel((x, y), light)
    for x, y in NOSE_CLEAN_GLYPH:
        case.putpixel((x, y), dark)
    case.save(os.path.join(ITEMS, "part_nose_clean.png"))


def write_relic_clean():
    """relic_*_clean.png: the advanced case in white-gold, its lights violet-white."""
    for n in ("arm", "leg", "eye"):
        case = Image.open(os.path.join(ITEMS, f"advanced_bionic_{n}_clean.png")).convert("RGBA")
        for y in range(16):
            for x in range(16):
                r, g, b, a = case.getpixel((x, y))
                luma = 0.3 * r + 0.59 * g + 0.11 * b
                if a == 0 or luma < 60:
                    continue
                if b > 200 and r < 120:
                    new = RELIC["V"]
                elif luma < 100:
                    new = RELIC["d"]
                elif luma < 150:
                    new = RELIC["m"]
                else:
                    new = RELIC["h"]
                case.putpixel((x, y), new + (a,))
        case.save(os.path.join(ITEMS, f"relic_{n}_clean.png"))


def main():
    if "--nose" in sys.argv:  # only the nose: texture, sealed case, models and item definition
        icons = build()
        icons["part_nose"].save(os.path.join(ITEMS, "part_nose.png"))
        write_nose_clean()
        write_models()
        write_item_definitions()
        return
    if "--items" in sys.argv:
        write_models()
        write_item_definitions()
        return
    icons = build()
    bad = checks(icons)
    for b in bad:
        print("PROBLEM:", b)
    if "--check" in sys.argv:
        sys.exit(1 if bad else 0)
    for n, im in icons.items():
        im.save(os.path.join(ITEMS, n + ".png"))
    write_relic_clean()
    write_models()
    write_item_definitions()
    os.makedirs(OUT, exist_ok=True)
    full = dict(icons)
    for r in RODS:
        full[r] = Image.open(os.path.join(ITEMS, r + ".png")).convert("RGBA")
    sheet(full, "gore ON (default)", os.path.join(OUT, "contact-gore-on.png"))
    cens = {n: Image.open(os.path.join(ITEMS, n + "_clean.png")).convert("RGBA") for n in ALL}
    cens.update({r: full[r] for r in RODS})
    sheet(cens, "gore OFF (censored cases, unchanged)", os.path.join(OUT, "contact-gore-off.png"))
    d = mean_colour(icons["part_heart"]), mean_colour(icons["bionic_heart"])
    print("heart vs bionic_heart mean colour distance:", round(sum((a - b) ** 2 for a, b in zip(*d)) ** 0.5))
    print("wrote", len(icons), "gore icons;", "problems:", len(bad))


if __name__ == "__main__":
    main()
