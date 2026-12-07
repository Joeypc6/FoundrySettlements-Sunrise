"""FILTH (FL1): the one filth block, foundry_settlements:filth[kind, level] (specs/FILTH.md 2.2).
Writes 13 kinds x 5 thickness textures (16x16, drawn here, no outside art; a thicker level only adds pixels, so
cleaning thins the same stain), their models, the blockstate, the block declaration, the empty loot table and the
en/de names. Liquids and dust are blobs; rubble and trash are chunks. The old blood and vomit blocks keep their
committed files (they stay registered for old saves). Safe to run again. Usage: python tools/make_filth.py"""
import json
import os
import random

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
COVER = (0.20, 0.36, 0.52, 0.68, 0.85)  # share of the face by level

# Gore-tinted kinds use greyscale textures + tintindex 0 (FILTH FL5).
GORE_TINTED = {"blood", "insect_blood", "bile"}

# key -> (colours, chunky, en, de); the order is the block's `kind` order, dirt first (old `filth` blocks load as dirt).
KINDS = {
    "dirt": ([(104, 78, 52), (88, 64, 42), (122, 94, 64)], False, "Dirt", "Erdschmutz"),
    "sand": ([(214, 196, 142), (196, 176, 122), (228, 212, 164)], False, "Sand", "Sand"),
    "blood": ([(218, 218, 218), (186, 186, 186), (242, 242, 242)], False, "Blood", "Blut"),
    "insect_blood": ([(222, 222, 222), (190, 190, 190), (246, 246, 246)], False, "Insect blood", "Insektenblut"),
    "vomit": ([(128, 134, 66), (150, 140, 78), (104, 112, 54)], False, "Vomit", "Erbrochenes"),
    "ash": ([(72, 72, 74), (48, 48, 50), (112, 110, 108)], False, "Ash", "Asche"),
    "rubble": ([(150, 106, 82), (128, 128, 126), (172, 142, 110)], True, "Building rubble", "Bauschutt"),
    "rock_rubble": ([(122, 122, 122), (96, 96, 98), (148, 148, 146)], True, "Rock rubble", "Gesteinsschutt"),
    "slime": ([(108, 190, 92), (86, 164, 74), (148, 214, 128)], False, "Slime", "Schleim"),
    "animal_filth": ([(92, 70, 34), (70, 54, 26), (156, 132, 70)], False, "Animal filth", "Tierdreck"),
    "bile": ([(210, 210, 210), (174, 174, 174), (238, 238, 238)], False, "Corpse bile", "Leichensäfte"),
    "fuel": ([(168, 116, 40), (136, 92, 32), (206, 160, 76)], False, "Fuel puddle", "Brennstofflache"),
    "trash": ([(188, 184, 170), (124, 90, 56), (86, 118, 132), (150, 150, 74)], True, "Trash", "Abfall"),
}


def put(path, value):
    out = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def shade(rgb, k):
    return tuple(max(0, min(255, int(c * k))) for c in rgb)


def blob_order(rnd, colours):
    """All 256 pixels, the stain's heart first: distance to the nearest of a few blobs, ragged by noise."""
    blobs = [(rnd.uniform(3, 13), rnd.uniform(3, 13), rnd.uniform(1.8, 3.6)) for _ in range(5)]
    scored = []
    for y in range(16):
        for x in range(16):
            d = min((((x + 0.5 - cx) ** 2 + (y + 0.5 - cy) ** 2) ** 0.5) / r for cx, cy, r in blobs)
            scored.append((d + rnd.uniform(-0.25, 0.25), d, x, y))
    scored.sort()
    order = []
    for _, d, x, y in scored:
        base = colours[0] if rnd.random() < 0.6 else rnd.choice(colours[1:])
        colour = shade(base, 0.9 + 0.1 * min(d, 2.0) + rnd.uniform(-0.05, 0.05))
        order.append((x, y, colour + (rnd.choice((225, 235, 245)),)))
    return order


def chunk_order(rnd, colours):
    """Pieces of 2x2 to 3x2 pixels, lit from the top left, until the face is covered."""
    order, taken = [], set()
    while len(taken) < 256 * COVER[-1]:
        w, h = rnd.choice(((2, 2), (3, 2), (2, 3), (2, 1)))
        x0, y0 = rnd.randrange(0, 17 - w), rnd.randrange(0, 17 - h)
        cells = [(x, y) for y in range(y0, y0 + h) for x in range(x0, x0 + w)]
        if sum(c in taken for c in cells) > 1:
            if rnd.random() < 0.97:
                continue
        base = rnd.choice(colours)
        for x, y in cells:
            if (x, y) not in taken:
                k = 1.18 if (x, y) == (x0, y0) else 0.72 if y == y0 + h - 1 else 1.0
                order.append((x, y, shade(base, k + rnd.uniform(-0.04, 0.04)) + (255,)))
                taken.add((x, y))
    return order


def texture(order, level):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for x, y, colour in order[: round(256 * COVER[level - 1])]:
        img.putpixel((x, y), colour)
    return img


def main():
    variants = {}
    for seed, (kind, (colours, chunky, _, _)) in enumerate(KINDS.items()):
        order = (chunk_order if chunky else blob_order)(random.Random(900 + seed), colours)
        for level in range(1, 6):
            name = f"filth_{kind}_{level}"
            tex = os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")
            os.makedirs(os.path.dirname(tex), exist_ok=True)
            texture(order, level).save(tex)
            up = {"texture": "#decal", "uv": [0, 0, 16, 16]}
            down = {"texture": "#decal", "uv": [0, 0, 16, 16], "cullface": "down"}
            if kind in GORE_TINTED:
                up["tintindex"] = 0
                down["tintindex"] = 0
            put(f"assets/{NS}/models/block/{name}.json", {
                "render_type": "minecraft:cutout",
                "textures": {"decal": f"{NS}:block/{name}", "particle": f"{NS}:block/{name}"},
                "elements": [{"from": [0, 0, 0], "to": [16, 1, 16], "faces": {"up": up, "down": down}}],
            })
            # `layers` (the snow template's) is left out: every value shows the same model.
            variants[f"kind={kind},level={level}"] = [{"model": f"{NS}:block/{name}", "y": y} for y in (0, 90, 180, 270)]
    put(f"assets/{NS}/blockstates/filth.json", {"variants": variants})
    put(f"data/{NS}/sunrise/block/filth.json", {
        "template": "minecraft:snow",
        "item": False,
        "properties": {"hardness": 0.0, "explosion_resistance": 0.0, "sounds": "minecraft:gravel", "occludes": False,
                       "random_ticks": True, "replaceable": True},
        "state_properties": {"kind": {"type": "enum", "values": list(KINDS)},
                             "level": {"type": "enum", "values": ["1", "2", "3", "4", "5"]}},
        "default_state": {"kind": "dirt", "level": "1"},
        "shapes": {"default": [[0, 0, 0, 1, 0.0625, 1]]},
        "collision_shapes": {"default": []},
    })
    put(f"data/{NS}/loot_table/blocks/filth.json", {
        "type": "minecraft:block", "pools": [], "random_sequence": f"{NS}:blocks/filth"})
    for lang, column, block in (("en_us", 2, "Filth"), ("de_de", 3, "Schmutz")):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            words = json.load(f)
        words.setdefault(f"block.{NS}.filth", block)
        for kind, row in KINDS.items():
            words[f"filth.{NS}.{kind}"] = row[column]
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(words, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
