"""Generate the constructs' models, textures, item icons and data (MECHS #862). The shapes and pixels are ours.

Run it after `import_raiders.py`, which writes `raider_models.json` anew."""
import json
import math
import random
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
ASSETS = ROOT / "assets" / NS
DATA = ROOT / "data" / NS
MODELS = ROOT / "src" / "engine" / "raider_models.json"
SHEET = (128, 64)

# Five steps, dark to light.
IRON = ((38, 41, 46), (58, 62, 68), (80, 85, 91), (105, 110, 115), (138, 143, 146))
DARK = ((22, 23, 27), (32, 34, 39), (44, 47, 53), (58, 62, 69), (76, 81, 88))
BRASS = ((71, 46, 24), (103, 70, 34), (139, 98, 46), (176, 130, 62), (212, 170, 92))
RUST = ((56, 31, 24), (84, 46, 32), (112, 63, 41), (140, 83, 52), (166, 106, 69))
EDGE = ((96, 104, 112), (130, 139, 147), (164, 173, 179), (196, 203, 207), (226, 231, 232))
ARC = ((14, 58, 72), (24, 110, 128), (44, 172, 186), (122, 226, 226), (214, 255, 250))
EMBER = ((74, 22, 12), (148, 48, 16), (214, 96, 24), (246, 164, 56), (255, 226, 136))


def cube(origin, size, ramp=IRON, art=None, grow=0.0):
    """`art` maps a side to rows of pixels: a digit is a step of the ramp, a letter one of `INKS`, a dot leaves the plate."""
    return {"origin": origin, "size": size, "ramp": ramp, "art": art or {}, "grow": grow}


INKS = {"a": ARC[1], "b": ARC[2], "c": ARC[3], "d": ARC[4], "e": EMBER[1], "f": EMBER[2], "g": EMBER[3], "h": EMBER[4], "k": DARK[0], "l": DARK[1], "m": DARK[2], "p": BRASS[1], "q": BRASS[2], "r": BRASS[3], "s": BRASS[4]}


def part(name, pose, cubes, parent=None):
    return {"name": name, "pose": [*pose, *([0.0] * (6 - len(pose)))], "cubes": cubes, "parent": parent}


def winding_key(y, z):
    """The brass key every construct is wound up with, between its shoulders."""
    return part("winding_key", (0, y, z), [cube((-0.5, -0.5, 0), (1, 1, 2), BRASS), cube((-3, -1.5, 2), (6, 3, 1), BRASS, {"south": ("243342", "3k33k3", "233432"), "north": ("243342", "3k33k3", "233432")})], "body")


def legs(w, d, ramp, joint, foot):
    out = []
    for name, x, side in (("right_leg", -foot, -1), ("left_leg", foot, 1)):
        out.append(part(name, (x, 12, 0), [cube((-w / 2, 0, -d / 2), (w, 7, d), ramp), cube((-w / 2, 7, -d / 2 + 0.5), (w, 2, d - 1), joint), cube((-w / 2, 9, -d / 2 - 1), (w, 3, d + 1), ramp)]))
    return out


BLADE = [
    part("head", (0, 0, 0), [
        cube((-3, -7, -3), (6, 7, 6), DARK, {"north": ("333333", "344443", "3kkkk3", "kchhck".replace("c", "g"), "3kkkk3", ".3443.", "..22.."), "east": ("......", "......", "kk....", "gk....", "......", "......", "......"), "west": ("......", "......", "....kk", "....kg", "......", "......", "......")}),
        cube((-0.5, -9, -3), (1, 3, 7), BRASS),
    ]),
    part("body", (0, 0, 0), [
        cube((-4, 0, -2), (8, 5, 4), IRON, {"north": ("33444433", "3qrrrrq3", "3.qssq.3", ".3.qq.3.", "2.3223.2")}),
        cube((-2, 5, -1.5), (4, 4, 3), DARK, {"north": ("qrrq", "kkkk", "qrrq", "kkkk"), "south": ("qrrq", "kkkk", "qrrq", "kkkk"), "east": ("qrq", "kkk", "qrq", "kkk"), "west": ("qrq", "kkk", "qrq", "kkk")}),
        cube((-3, 9, -2), (6, 3, 4), IRON),
    ]),
    winding_key(2.5, 2),
    *[item for name, x, inner in (("right_arm", -5, -2), ("left_arm", 5, -1)) for item in (
        part(name, (x, 2, 0), [
            cube((inner - 0.5, -2.5, -2), (4, 4, 4), BRASS),
            cube((inner + 0.5, 1.5, -1), (2, 3, 2), DARK),
            cube((inner, 4.5, -1.5), (3, 4, 3), IRON),
        ]),
        part(name.replace("arm", "blade"), (0, 8.5, 0), [cube((inner + 1, 0, -1.5), (1, 9, 3), EDGE, {"east": ("342", "342", "342", "342", "342", "342", "342", "442", ".4."), "west": ("243", "243", "243", "243", "243", "243", "243", "244", ".4.")})], name),
    )],
    *legs(3, 3, IRON, BRASS, 2),
]

MARKSMAN = [
    part("head", (0, 0, 0), [
        cube((-3.5, -7, -3.5), (7, 7, 7), IRON, {"north": ("3333333", "3444443", "34kkk43", "34kkk43", "34kkk43", ".3kkk3.", "..222..")}),
        cube((-1.5, -5, -5.5), (3, 3, 2), BRASS, {"north": ("bcb", "cdc", "bcb")}),
        cube((3.5, -6, -1), (1, 4, 3), BRASS),
    ]),
    part("body", (0, 0, 0), [
        cube((-4, 0, -2), (8, 12, 4), IRON, {"north": ("33444433", "3......3", "3.kkkk.3", "3.kbck.3", "3.kcbk.3", "3.kkkk.3", "3......3", "qrrssrrq", "2......2", "2.2222.2", "2......2", "22111122")}),
    ]),
    part("coils", (0, 1, 2), [
        cube((-3, 0, 0), (6, 9, 3), DARK, {"south": ("qrrrrq", "abccba", "qrrrrq", "abccba", "qrrrrq", "abccba", "qrrrrq", "abccba", "qrrrrq")}),
        cube((-2.5, -5, 1), (1, 5, 1), BRASS), cube((1.5, -5, 1), (1, 5, 1), BRASS),
    ], "body"),
    part("winding_key", (0, 5.5, 5), [cube((-0.5, -0.5, 0), (1, 1, 1), BRASS), cube((-3, -1.5, 1), (6, 3, 1), BRASS, {"south": ("243342", "3k33k3", "233432")})], "body"),
    part("right_arm", (-5, 2, 0), [cube((-3, -2, -2), (4, 7, 4), IRON), cube((-3.5, -2.5, -2.5), (5, 3, 5), BRASS)]),
    part("bolt_barrel", (-1, 5, 0), [cube((-1.5, 0, -1.5), (3, 4, 3), DARK, {side: ("qrq", "kck", "kck", "qrq") for side in ("north", "south", "east", "west")}), cube((-1, 4, -1), (2, 8, 2), IRON, {"up": ("bd", "db")})], "right_arm"),
    part("left_arm", (5, 2, 0), [cube((-1, -2, -1.5), (3, 6, 3), IRON), cube((-0.5, 4, -1), (2, 2, 2), DARK), cube((-1, 6, -1.5), (3, 4, 3), IRON)]),
    *legs(4, 4, IRON, DARK, 2),
]

BOMBARD = [
    part("head", (0, 0, 0), [cube((-3, -5, -4), (6, 5, 6), RUST, {"north": ("333333", "3kkkk3", "kfhhfk", "3kkkk3", "223322")})]),
    part("body", (0, 0, 0), [
        cube((-6, -1, -4), (12, 11, 8), RUST, {"north": ("333344443333", "3..........3", "3.qrrrrrrq.3", "3.rkkkkkkr.3", "3.rkfggfkr.3", "3.rkghhgkr.3", "3.rkfggfkr.3", "3.rkkkkkkr.3", "3.qrrrrrrq.3", "2..........2", "222222222222")}),
        cube((-5, 10, -3), (10, 2, 6), DARK),
    ]),
    part("mortar", (0, 1, 4.25, 0.35), [cube((-3, -13, 0), (6, 14, 6), DARK, {"down": ("mmmmmm", "mkkkkm", "mkkkkm", "mkkkkm", "mkkkkm", "mmmmmm")}), cube((-3.5, -13.5, -0.5), (7, 2, 7), BRASS, {"down": ("rrrrrrr", "rkkkkkr", "rkkkkkr", "rkkkkkr", "rkkkkkr", "rkkkkkr", "rrrrrrr")}), cube((-3.5, -5, -0.5), (7, 2, 7), BRASS)], "body"),
    part("winding_key", (0, 7, 4), [cube((-0.5, -0.5, 0), (1, 1, 2), BRASS), cube((-3, -1.5, 2), (6, 3, 1), BRASS, {"south": ("243342", "3k33k3", "233432")})], "body"),
    *[part(name, (x, 2, 0), [cube((inner, -3, -2.5), (4, 6, 5), RUST), cube((inner + 0.5, 3, -1.5), (3, 2, 3), DARK), cube((inner, 5, -2.5), (4, 5, 5), RUST)]) for name, x, inner in (("right_arm", -7, -3), ("left_arm", 7, -1))],
    *legs(5, 5, RUST, DARK, 3),
]

DREADNOUGHT = [
    part("head", (0, 0, 0), [cube((-4, -5, -6), (8, 6, 7), DARK, {"north": ("44444444", "43333334", "4kkkkkk4", "kfhkkhfk", "4kkkkkk4", "33222233")}), cube((-4.5, -6, -6.5), (9, 2, 8), BRASS)]),
    part("body", (0, 0, 0), [
        cube((-8, -2, -4), (16, 9, 9), IRON, {"north": ("3333333333333333", "3..............3", "3.qrrrrrrrrrrq.3", "3.rkkkkkkkkkkr.3", "3.rfkgkhhkgkfr.3", "3.rgkhkhhkhkgr.3", "3.rekfkggkfker.3", "3.qrrrrrrrrrrq.3", "2222222222222222")}),
        cube((-6, 7, -3), (12, 5, 7), DARK),
    ]),
    part("right_stack", (-5, -2, 3), [cube((-1.5, -6, -1.5), (3, 6, 3), DARK), cube((-2, -7, -2), (4, 2, 4), BRASS, {"down": ("rrrr", "rkkr", "rkkr", "rrrr")})], "body"),
    part("left_stack", (5, -2, 3), [cube((-1.5, -6, -1.5), (3, 6, 3), DARK), cube((-2, -7, -2), (4, 2, 4), BRASS, {"down": ("rrrr", "rkkr", "rkkr", "rrrr")})], "body"),
    winding_key(2.5, 5),
    *[part(name, (x, 1, 0), [cube((inner - 0.5, -4, -4), (7, 5, 8), BRASS), cube((inner + 0.5, 1, -2.5), (5, 5, 5), DARK), cube((inner - 0.5, 6, -3.5), (7, 7, 7), IRON, {"north": ("3333333", "3qrrrq3", "3......", "k.k.k.k", "2.2.2.2", "k.k.k.k", "2222222")})]) for name, x, inner in (("right_arm", -9, -5), ("left_arm", 9, -1))],
    *legs(6, 6, IRON, BRASS, 3.5),
]

CONSTRUCTS = {"blade_stalker": BLADE, "arc_marksman": MARKSMAN, "siege_bombard": BOMBARD, "dreadnought_golem": DREADNOUGHT}


def plate(w, h, ramp, rng):
    """A riveted plate: flat tone, a lit top edge, a dark bottom one and a few worn patches."""
    image = Image.new("RGBA", (w, h), (*ramp[2], 255))
    for _ in range(max(1, w * h // 14)):
        x, y, step = rng.randrange(w), rng.randrange(h), rng.choice((1, 1, 3))
        for px in range(x, min(w, x + rng.randint(1, 3))):
            for py in range(y, min(h, y + rng.randint(1, 2))):
                image.putpixel((px, py), (*ramp[step], 255))
    if w > 2 and h > 2:
        for x in range(w):
            image.putpixel((x, 0), (*ramp[3], 255))
            image.putpixel((x, h - 1), (*ramp[1], 255))
        for y in range(1, h - 1):
            image.putpixel((w - 1, y), (*ramp[1], 255))
    if w > 4 and h > 4:
        for spot in ((1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2)):
            image.putpixel(spot, (*ramp[4], 255))
    return image


def draw(image, rows, ramp):
    for y, row in enumerate(rows):
        for x, key in enumerate(row):
            if key != "." and x < image.width and y < image.height:
                image.putpixel((x, y), (*(ramp[int(key)] if key.isdigit() else INKS[key]), 255))


def rects(u, v, size):
    """Where a box's faces lie in the texture, as `ModelPart.Cube` lays them out."""
    w, h, d = (int(math.ceil(s)) for s in size)
    return {"down": (u + d, v, w, d), "up": (u + d + w, v, w, d), "north": (u + d, v + d, w, h), "south": (u + 2 * d + w, v + d, w, h), "west": (u, v + d, d, h), "east": (u + d + w, v + d, d, h)}


def build(name, parts):
    """The model's entry for `raider_models.json` and its texture."""
    rng = random.Random(name)
    sheet = Image.new("RGBA", SHEET)
    boxes = [(c, *(int(math.ceil(s)) for s in c["size"])) for p in parts for c in p["cubes"]]
    x = y = row = 0
    for box, w, h, d in sorted(boxes, key=lambda b: -(b[2] + b[3])):
        width, height = 2 * (w + d), h + d
        if x + width > SHEET[0]:
            x, y, row = 0, y + row, 0
        assert y + height <= SHEET[1], f"{name}: the sheet is full"
        box["uv"] = [x, y]
        for side, (u, v, fw, fh) in rects(x, y, box["size"]).items():
            face = plate(fw, fh, box["ramp"], rng)
            draw(face, box["art"].get(side, ()), box["ramp"])
            sheet.paste(face, (u, v))
        x, row = x + width, max(row, height)
    names = [p["name"] for p in parts]
    model = {
        "texture": list(SHEET),
        "parts": [
            {
                "name": p["name"], "parent": -1 if p["parent"] is None else names.index(p["parent"]), "pose": [float(v) for v in p["pose"]],
                "cubes": [{"uv": c["uv"], "origin": [float(v) for v in c["origin"]], "size": [float(v) for v in c["size"]], "grow": [c["grow"]] * 3, "mirror": False} for c in p["cubes"]],
            }
            for p in parts
        ],
    }
    return model, sheet


def husk(parts, sheet):
    """The icon of a fallen construct: its head and torn-off chest as the texture has them, the light gone out."""
    image = Image.new("RGBA", (16, 16))
    lit = {INKS[k]: INKS["l"] for k in "abcdefgh"}

    def front(name, top, left, rows):
        box = next(p for p in parts if p["name"] == name)["cubes"][0]
        u, v, w, h = rects(*box["uv"], box["size"])["north"]
        face = sheet.crop((u, v, u + w, v + min(h, rows)))
        for y in range(face.height):
            for x in range(w):
                spot = (left(w) + x, top + y)
                # The chest broke off along a jagged line.
                if not (0 <= spot[0] < 16 and spot[1] < 15) or name == "body" and y >= face.height - (x * 5 % 3):
                    continue
                pixel = face.getpixel((x, y))
                image.putpixel(spot, (*lit.get(pixel[:3], pixel[:3]), 255))

    middle = lambda w: (16 - w) // 2
    front("body", 8, middle, 7)
    front("right_arm", 9, lambda w: 1 if next(p for p in parts if p["name"] == "body")["cubes"][0]["size"][0] < 11 else -1, 4)
    front("head", 2, middle, 7)
    solid = np.array(image)[..., 3] > 0
    grown = np.pad(solid, 1)
    rim = (grown[:-2, 1:-1] | grown[2:, 1:-1] | grown[1:-1, :-2] | grown[1:-1, 2:]) & ~solid
    for y, x in zip(*np.nonzero(rim)):
        image.putpixel((int(x), int(y)), (*DARK[0], 255))
    return image


ICONS = {
    "clockwork_component": (
        "................",
        "......0000......",
        "..00.013310.00..",
        ".01300233200310.",
        ".03423333332430.",
        "..023333333320..",
        ".00233311333200.",
        "0132331kk1332310",
        "013233kbck332310",
        "0132331cb1332310",
        ".00233311333200.",
        "..023333333320..",
        ".03423333332430.",
        ".01300233200310.",
        "..00.012210.00..",
        "......0000......",
    ),
    "shock_charge": (
        "................",
        ".....kkkk.......",
        "....krsskk......",
        "....kqkkrsk.....",
        "....kqrkkqk.....",
        "...kkkkkkkk.....",
        "..kqrrssrrqk....",
        ".kmmmbccbmmmk...",
        ".kmmbcddcbmmk...",
        "kqrkcddddckrqk..",
        "kqrkcddddckrqk..",
        ".kmmbcddcbmmk...",
        ".kmmmbccbmmmk...",
        "..kpqrrrrqpk....",
        "...kkkkkkkk.....",
        "................",
    ),
}


def icon(rows, ramp):
    image = Image.new("RGBA", (16, 16))
    draw(image, rows, ramp)
    return image


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8", newline="\n")


def item(name, texture):
    texture.save(ASSETS / "textures" / "item" / f"{name}.png")
    write(ASSETS / "models" / "item" / f"{name}.json", {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{name}"}})
    write(ASSETS / "items" / f"{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{name}"}})
    write(DATA / "sunrise" / "item" / f"{name}.json", {"template": "minecraft:paper", "max_stack_size": 16 if name == "shock_charge" else 64})


def main():
    # One model to a line, as `import_raiders.py` leaves the file.
    kept = json.loads(MODELS.read_text(encoding="utf-8"))
    for name, parts in CONSTRUCTS.items():
        model, sheet = build(name, parts)
        kept["models"][name] = model
        sheet.save(ASSETS / "textures" / "entity" / "raiders" / f"{name}.png")
        item(f"{name}_husk", husk(parts, sheet))
    MODELS.write_text(json.dumps(kept, separators=(",", ":")), encoding="utf-8", newline="\n")
    for name, rows in ICONS.items():
        item(name, icon(rows, BRASS))


if __name__ == "__main__":
    main()
