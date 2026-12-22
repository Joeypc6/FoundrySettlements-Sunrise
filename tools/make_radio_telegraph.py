"""#454: the radio telegraph's model, 16x16 shaded textures, block data, recipe and loot table. No ImageGen."""
import json
import os
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
ID = f"{NS}:radio_telegraph"
TEXTURES = os.path.join(ROOT, "assets", NS, "textures", "block")


def put(relative, value):
    path = os.path.join(ROOT, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def shade(base, factor):
    return tuple(max(0, min(255, round(c * factor))) for c in base)


def surface(base, grain):
    """A lit-from-top-left panel: bevel edges plus a per-material grain."""
    image = Image.new("RGB", (16, 16))
    pixels = image.load()
    for y in range(16):
        for x in range(16):
            factor = 1.06 - 0.008 * y + grain(x, y)
            if x == 0 or y == 0:
                factor += 0.16
            elif x == 15 or y == 15:
                factor -= 0.22
            pixels[x, y] = shade(base, factor)
    return image


def textures():
    wood = surface((112, 78, 48), lambda x, y: -0.14 if y % 5 == 4 else 0.04 * ((x * 3 + y) % 4 == 0))
    brass = surface((176, 138, 62), lambda x, y: 0.14 if (x + y) % 7 == 0 else 0.0)
    iron = surface((74, 78, 86), lambda x, y: 0.05 * ((x + 2 * y) % 5 == 0))
    face = surface((96, 66, 42), lambda x, y: 0.0)
    pixels = face.load()
    for cx in (4, 11):
        for y in range(2, 9):
            for x in range(cx - 3, cx + 4):
                distance = (x - cx) ** 2 + (y - 5) ** 2
                if distance <= 9:
                    pixels[x, y] = shade((176, 138, 62), 1.1 - 0.05 * (y - 2)) if distance > 4 else shade((220, 208, 172), 1.05 - 0.03 * (y - 2))
        pixels[cx, 5] = pixels[cx, 4] = (60, 40, 34)
    for x in range(3, 13):
        pixels[x, 11] = (52, 34, 24)
        pixels[x, 13] = (52, 34, 24)
    pixels[8, 9] = (214, 92, 52)
    os.makedirs(TEXTURES, exist_ok=True)
    for name, image in (("wood", wood), ("brass", brass), ("iron", iron), ("face", face)):
        image.save(os.path.join(TEXTURES, f"radio_telegraph_{name}.png"))


def box(lo, hi, material, front=None):
    size = [hi[i] - lo[i] for i in range(3)]
    dims = {"north": (0, 1), "south": (0, 1), "east": (2, 1), "west": (2, 1), "up": (0, 2), "down": (0, 2)}
    faces = {side: {"texture": f"#{front if front and side == 'north' else material}", "uv": [0, 0, size[u], size[v]]}
             for side, (u, v) in dims.items()}
    return {"from": lo, "to": hi, "faces": faces}


# Desk legs and top, receiver cabinet, key with knob, paper reel, antenna mast with two crossbars.
ELEMENTS = [
    box([1, 0, 2], [3, 6, 4], "wood"), box([13, 0, 2], [15, 6, 4], "wood"),
    box([1, 0, 12], [3, 6, 14], "wood"), box([13, 0, 12], [15, 6, 14], "wood"),
    box([0, 6, 1], [16, 8, 15], "wood"),
    box([2, 8, 8], [12, 14, 14], "wood", front="face"),
    box([2.5, 14, 8.5], [11.5, 14.5, 13.5], "brass"),
    box([3, 8, 2.5], [9, 8.5, 6], "iron"),
    box([4, 8.5, 4], [8, 9, 4.5], "brass"),
    box([4, 9, 3.5], [5, 10, 5], "iron"),
    box([11, 8, 3], [14, 11, 5], "brass"),
    box([13, 8, 11], [14, 16, 12], "iron"),
    box([11, 15, 11], [16, 15.5, 12], "brass"),
    box([12, 13, 11], [15, 13.5, 12], "brass"),
]

SHAPES = [
    [1 / 16, 0, 2 / 16, 15 / 16, 6 / 16, 14 / 16],
    [0, 6 / 16, 1 / 16, 1, 8 / 16, 15 / 16],
    [2 / 16, 8 / 16, 8 / 16, 12 / 16, 14 / 16, 14 / 16],
    [13 / 16, 8 / 16, 11 / 16, 14 / 16, 1, 12 / 16],
]


def main():
    textures()
    names = ("wood", "brass", "iron", "face")
    put(f"assets/{NS}/models/block/radio_telegraph.json", {
        "parent": "minecraft:block/block",
        "textures": {n: f"{NS}:block/radio_telegraph_{n}" for n in names} | {"particle": f"{NS}:block/radio_telegraph_wood"},
        "elements": ELEMENTS,
    })
    put(f"assets/{NS}/blockstates/radio_telegraph.json", {"variants": {"": {"model": f"{NS}:block/radio_telegraph"}}})
    put(f"assets/{NS}/items/radio_telegraph.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/radio_telegraph"}})
    put(f"data/{NS}/sunrise/block/radio_telegraph.json", {
        "template": "minecraft:oak_planks",
        "properties": {"hardness": 2.5, "explosion_resistance": 3.0, "sounds": "minecraft:oak_planks", "occludes": False},
        "shapes": {"default": SHAPES},
        "collision_shapes": {"default": SHAPES},
    })
    put(f"data/{NS}/recipe/radio_telegraph.json", {
        "type": "minecraft:crafting_shaped",
        "category": "redstone",
        "pattern": [" C ", "IRI", "PWP"],
        "key": {"C": "minecraft:copper_ingot", "I": "minecraft:iron_ingot", "R": "minecraft:redstone",
                "P": "#minecraft:planks", "W": f"{NS}:copper_cable_1x"},
        "result": {"id": ID, "count": 1},
    })
    put(f"data/{NS}/loot_table/blocks/radio_telegraph.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": ID}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/radio_telegraph",
    })


if __name__ == "__main__":
    main()
