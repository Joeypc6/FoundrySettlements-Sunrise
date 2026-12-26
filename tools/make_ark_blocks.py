"""ENDGAME (#863): the ark's blocks and the victory plaque: 16x16 textures, models, block data, recipes, loot. No ImageGen."""
import json
import os
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
STEEL = [(196, 204, 212), (150, 158, 168), (122, 130, 140), (92, 100, 110), (66, 72, 82)]
DARK = [(30, 34, 42), (42, 47, 56), (22, 25, 32)]
AETHER = [(226, 255, 252), (128, 236, 228), (58, 182, 190), (30, 110, 128)]
GOLD = [(252, 226, 122), (232, 184, 64), (176, 124, 38)]
STONE = [(118, 118, 124), (98, 98, 104), (80, 80, 88)]


def put(relative, value):
    path = os.path.join(ROOT, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def grain(x, y):
    return (x * 7 + y * 13 + x * y) % 11


def plate():
    image = Image.new("RGB", (16, 16))
    for y in range(16):
        for x in range(16):
            tone = STEEL[2] if grain(x, y) > 2 else STEEL[3] if grain(x, y) == 0 else STEEL[1]
            if x == 0 or y == 0:
                tone = STEEL[1]
            if x == 15 or y == 15:
                tone = STEEL[4]
            image.putpixel((x, y), tone)
    return image


def rect(image, x0, y0, x1, y1, color):
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            image.putpixel((x, y), color)


def recess(image, x0, y0, x1, y1):
    rect(image, x0 - 1, y0 - 1, x1 + 1, y1 + 1, STEEL[4])
    rect(image, x0, y1 + 1, x1 + 1, y1 + 1, STEEL[0])
    rect(image, x1 + 1, y0, x1 + 1, y1 + 1, STEEL[0])
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            image.putpixel((x, y), DARK[2] if y == y0 or x == x0 else DARK[1] if grain(x, y) == 3 else DARK[0])


def rows(image, x0, y0, art, colors):
    for y, row in enumerate(art):
        for x, c in enumerate(row):
            if c != ".":
                image.putpixel((x0 + x, y0 + y), colors[int(c)])


def rivets(image):
    for x, y in ((2, 2), (13, 2), (2, 13), (13, 13)):
        image.putpixel((x, y), STEEL[0])
        image.putpixel((x, y + 1), STEEL[4])


def keel():
    image = plate()
    recess(image, 4, 4, 11, 11)
    for i in range(8):
        for x in (4 + i, 11 - i):
            image.putpixel((x, 4 + i), STEEL[1])
            if x + 1 <= 11:
                image.putpixel((x + 1, 4 + i), STEEL[3])
    rect(image, 7, 7, 8, 8, STEEL[0])
    rivets(image)
    return image


def reactor_side():
    image = plate()
    recess(image, 3, 3, 12, 12)
    rows(image, 4, 4, ["...22...", "..2112..", ".210012.", "21000012", "21000012", ".210012.", "..2112..", "...22..."], AETHER)
    for x, y in ((3, 3), (12, 3), (3, 12), (12, 12)):
        image.putpixel((x, y), AETHER[3])
    return image


def reactor_top():
    image = plate()
    recess(image, 3, 3, 12, 12)
    for y in (4, 6, 9, 11):
        rect(image, 4, y, 11, y, STEEL[3])
    rect(image, 6, 6, 9, 9, AETHER[2])
    rect(image, 7, 7, 8, 8, AETHER[0])
    rivets(image)
    return image


def helm_side():
    image = plate()
    recess(image, 2, 3, 13, 9)
    rows(image, 3, 4, ["..........", ".1......0.", "1.1..1.1..", "...11.1...", ".........."], AETHER)
    for x, color in ((3, GOLD[0]), (5, GOLD[1]), (7, AETHER[1]), (10, STEEL[0]), (12, STEEL[0])):
        image.putpixel((x, 12), color)
        image.putpixel((x, 13), STEEL[4])
    return image


def helm_top():
    image = plate()
    recess(image, 3, 3, 12, 12)
    rows(image, 4, 4, ["..1111..", ".1.22.1.", "1..22..1", "12200221", "12200221", "1..22..1", ".1.22.1.", "..1111.."], [GOLD[0], GOLD[1], GOLD[2]])
    return image


def thruster_side():
    image = plate()
    for y in (4, 7, 10):
        rect(image, 1, y, 14, y, STEEL[4])
        rect(image, 1, y + 1, 14, y + 1, STEEL[0])
    rect(image, 1, 13, 14, 14, DARK[0])
    for x in range(1, 15):
        image.putpixel((x, 14), AETHER[1] if x % 3 else AETHER[2])
    return image


def thruster_bottom():
    image = plate()
    rows(image, 2, 2, ["...333333...", "..32222223..", ".3221111223.", "322110011223", "321100001123", "321000000123",
                       "321000000123", "321100001123", "322110011223", ".3221111223.", "..32222223..", "...333333..."], AETHER)
    return image


def berth_side():
    image = plate()
    recess(image, 4, 2, 11, 13)
    for y in range(3, 14):
        for x in range(5, 12):
            image.putpixel((x, y), AETHER[3] if grain(x, y) else AETHER[2])
    rows(image, 5, 3, ["..11..", ".1111.", ".1111.", "..11..", ".2222.", "222222", "222222", ".2222.", ".2222.", ".2..2."], [STEEL[0], (178, 206, 214), (104, 146, 164)])
    for i in range(3):
        image.putpixel((10 - i, 3 + i), AETHER[0])
    return image


def berth_top():
    image = plate()
    recess(image, 4, 4, 11, 11)
    rect(image, 5, 5, 10, 10, AETHER[3])
    rect(image, 5, 5, 8, 5, AETHER[1])
    rect(image, 5, 5, 5, 8, AETHER[1])
    rivets(image)
    return image


def plaque():
    image = Image.new("RGB", (16, 16))
    for y in range(16):
        for x in range(16):
            tone = STONE[1] if grain(x, y) > 3 else STONE[grain(x, y) % 3]
            if x == 0 or y == 0:
                tone = STONE[0]
            if x == 15 or y == 15:
                tone = (58, 58, 66)
            image.putpixel((x, y), tone)
    rect(image, 2, 2, 13, 13, GOLD[2])
    rect(image, 2, 2, 12, 12, GOLD[0])
    rect(image, 3, 3, 12, 12, GOLD[1])
    rows(image, 5, 4, ["..00..", "..00..", ".0000.", ".0000.", "000000", ".0..0."], [(110, 74, 26)])
    rect(image, 4, 11, 11, 11, (138, 96, 32))
    return image


TEXTURES = {
    "structural_keel": keel, "aether_reactor_side": reactor_side, "aether_reactor_top": reactor_top,
    "helm_console_side": helm_side, "helm_console_top": helm_top, "sky_thruster_side": thruster_side,
    "sky_thruster_bottom": thruster_bottom, "stasis_berth_side": berth_side, "stasis_berth_top": berth_top,
    "victory_plaque": plaque, "ark_plating": lambda: (lambda i: (rivets(i), i)[1])(plate()),
}
SIDED = {
    "aether_reactor": ("aether_reactor_top", "aether_reactor_top"),
    "helm_console": ("helm_console_top", "ark_plating"),
    "sky_thruster": ("ark_plating", "sky_thruster_bottom"),
    "stasis_berth": ("stasis_berth_top", "ark_plating"),
}
STEEL_ITEM, PLASTEEL = f"{NS}:steel", f"{NS}:plasteel"
RECIPES = {
    "structural_keel": (["SIS", "I I", "SIS"], {"S": STEEL_ITEM, "I": "minecraft:iron_ingot"}, 2),
    "aether_reactor": (["PDP", "DND", "PDP"], {"P": PLASTEEL, "D": "minecraft:diamond", "N": "minecraft:nether_star"}, 1),
    "helm_console": (["GCG", "PEP", "PRP"], {"G": "minecraft:glass", "C": "minecraft:compass", "P": PLASTEEL, "E": "minecraft:echo_shard", "R": "minecraft:redstone_block"}, 1),
    "sky_thruster": (["PBP", "PRP", "S S"], {"P": PLASTEEL, "B": "minecraft:blaze_rod", "R": "minecraft:redstone_block", "S": STEEL_ITEM}, 1),
    "stasis_berth": (["GAG", "PWP", "PSP"], {"G": "minecraft:glass", "A": "minecraft:amethyst_shard", "P": PLASTEEL, "W": "#minecraft:wool", "S": STEEL_ITEM}, 1),
}


def main():
    folder = os.path.join(ROOT, "assets", NS, "textures", "block")
    for name, draw in TEXTURES.items():
        draw().save(os.path.join(folder, f"{name}.png"))
    for name in [*RECIPES, "victory_plaque"]:
        full = f"{NS}:{name}"
        block = f"{NS}:block/"
        if name in SIDED:
            top, bottom = SIDED[name]
            model = {"parent": "minecraft:block/cube_bottom_top", "textures": {"top": block + top, "bottom": block + bottom, "side": f"{block}{name}_side"}}
        else:
            model = {"parent": "minecraft:block/cube_all", "textures": {"all": block + name}}
        put(f"assets/{NS}/models/block/{name}.json", model)
        put(f"assets/{NS}/blockstates/{name}.json", {"variants": {"": {"model": block + name}}})
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": block + name}})
        sounds = "minecraft:stone" if name == "victory_plaque" else "minecraft:iron_block"
        put(f"data/{NS}/sunrise/block/{name}.json", {
            "template": "minecraft:stone",
            "properties": {"hardness": 3.5, "explosion_resistance": 6.0, "sounds": sounds, "ignited_by_lava": False},
        })
        put(f"data/{NS}/loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": full}],
                       "condition": {"type": "minecraft:survives_explosion"}}],
            "random_sequence": f"{NS}:blocks/{name}",
        })
    for name, (pattern, key, count) in RECIPES.items():
        put(f"data/{NS}/recipe/{name}.json", {
            "type": "minecraft:crafting_shaped", "category": "misc", "pattern": pattern, "key": key,
            "result": {"id": f"{NS}:{name}", "count": count},
        })


if __name__ == "__main__":
    main()
