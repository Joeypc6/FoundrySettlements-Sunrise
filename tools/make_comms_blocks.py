"""#910, #911: the Trade Beacon, the Launch Tube and the Cargo Pod: models, 16x16 shaded textures, data. No ImageGen."""
import os
from PIL import Image

from make_radio_telegraph import NS, ROOT, TEXTURES, box, put, shade, surface

STEEL, DARK, BRASS = (122, 128, 138), (66, 70, 78), (176, 138, 62)


def rivets(image, base):
    pixels = image.load()
    for x, y in ((2, 2), (13, 2), (2, 13), (13, 13)):
        pixels[x, y] = shade(base, 1.35)
        pixels[x + 1 if x < 8 else x, y + 1] = shade(base, 0.65)
    return image


def textures():
    steel = rivets(surface(STEEL, lambda x, y: 0.04 * ((x + 2 * y) % 5 == 0)), STEEL)
    dark = surface(DARK, lambda x, y: 0.05 * ((x * 3 + y) % 7 == 0))
    brass = surface(BRASS, lambda x, y: 0.14 if (x + y) % 7 == 0 else 0.0)
    lamp = surface((206, 92, 48), lambda x, y: 0.22 if 4 <= x <= 9 and 3 <= y <= 8 else 0.0)
    stripe = surface(STEEL, lambda x, y: 0.0)
    pixels = stripe.load()
    for y in range(5, 11):
        for x in range(16):
            pixels[x, y] = shade((214, 164, 52) if (x + y) % 8 < 4 else (48, 46, 44), 1.08 - 0.03 * (y - 5))
    os.makedirs(TEXTURES, exist_ok=True)
    for name, image in (("trade_beacon_steel", steel), ("trade_beacon_brass", brass), ("trade_beacon_lamp", lamp),
                        ("launch_tube_steel", steel), ("launch_tube_dark", dark), ("launch_tube_stripe", stripe)):
        image.save(os.path.join(TEXTURES, f"{name}.png"))
    pod().save(os.path.join(ROOT, "assets", NS, "textures", "item", "cargo_pod.png"))


def pod():
    """A steel capsule with a brass band, a hatch and two fins, lit from the top left."""
    image = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    pixels = image.load()
    spans = {1: (7, 8), 2: (6, 9), 3: (5, 10), **{y: (4, 11) for y in range(4, 13)}, 13: (5, 10)}
    for y, (left, right) in spans.items():
        for x in range(left, right + 1):
            base = BRASS if y in (4, 11) else STEEL
            factor = 1.25 - 0.09 * (x - left) - 0.012 * y
            edge = x in (left, right) or y in (1, 13)
            pixels[x, y] = shade(base, factor * (0.55 if edge else 1.0)) + (255,)
    for y in range(6, 10):
        for x in range(6, 10):
            pixels[x, y] = shade(DARK, 1.15 if x == 6 or y == 6 else 0.85) + (255,)
    for y, spread in ((11, 1), (12, 1), (13, 2), (14, 2)):
        for step in range(1, spread + 1):
            pixels[4 - step, y] = shade((206, 92, 48), 1.05) + (255,)
            pixels[11 + step, y] = shade((206, 92, 48), 0.7) + (255,)
    return image


# A plated foot, a mast with a ring of dishes, a warning lamp on top.
BEACON = [
    box([2, 0, 2], [14, 3, 14], "steel"), box([4, 3, 4], [12, 5, 12], "steel"),
    box([7, 5, 7], [9, 13, 9], "steel"), box([4, 8, 7], [12, 9, 9], "brass"), box([7, 8, 4], [9, 9, 12], "brass"),
    box([3, 7, 6], [4, 10, 10], "brass"), box([12, 7, 6], [13, 10, 10], "brass"),
    box([6, 7, 3], [10, 10, 4], "brass"), box([6, 7, 12], [10, 10, 13], "brass"),
    box([6, 13, 6], [10, 16, 10], "lamp"),
]
# A square barrel on a plated foot with a dark bore and striped collar.
TUBE = [
    box([0, 0, 0], [16, 3, 16], "steel"), box([4, 3, 4], [12, 4, 12], "dark"),
    box([2, 3, 2], [14, 16, 4], "stripe"), box([2, 3, 12], [14, 16, 14], "stripe"),
    box([2, 3, 4], [4, 16, 12], "stripe"), box([12, 3, 4], [14, 16, 12], "stripe"),
    box([1, 14, 1], [15, 15, 2], "steel"), box([1, 14, 14], [15, 15, 15], "steel"),
    box([1, 14, 2], [2, 15, 14], "steel"), box([14, 14, 2], [15, 15, 14], "steel"),
]


def shapes(boxes):
    return [[v / 16 for v in b] for b in boxes]


def block(name, elements, materials, bounds, pattern, key):
    ident = f"{NS}:{name}"
    put(f"assets/{NS}/models/block/{name}.json", {
        "parent": "minecraft:block/block",
        "textures": {m: f"{NS}:block/{name}_{m}" for m in materials} | {"particle": f"{NS}:block/{name}_steel"},
        "elements": elements,
    })
    put(f"assets/{NS}/blockstates/{name}.json", {"variants": {"": {"model": f"{NS}:block/{name}"}}})
    put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
    properties = {"hardness": 3.5, "explosion_resistance": 6.0, "sounds": "minecraft:iron_block", "occludes": False}
    put(f"data/{NS}/sunrise/block/{name}.json", {
        "template": "minecraft:white_glazed_terracotta",
        "properties": properties,
        "shapes": {"default": shapes(bounds)},
        "collision_shapes": {"default": shapes(bounds)},
    })
    recipe(name, 1, pattern, key)
    put(f"data/{NS}/loot_table/blocks/{name}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": ident}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{name}",
    })


def recipe(name, count, pattern, key):
    put(f"data/{NS}/recipe/{name}.json", {
        "type": "minecraft:crafting_shaped", "category": "redstone", "pattern": pattern, "key": key,
        "result": {"id": f"{NS}:{name}", "count": count},
    })


def main():
    textures()
    steel, copper, redstone, iron = f"{NS}:steel", "minecraft:copper_ingot", "minecraft:redstone", "minecraft:iron_ingot"
    block("trade_beacon", BEACON, ("steel", "brass", "lamp"),
          [[2, 0, 2, 14, 3, 14], [4, 3, 4, 12, 5, 12], [7, 5, 7, 9, 13, 9], [3, 7, 3, 13, 10, 13], [6, 13, 6, 10, 16, 10]],
          [" R ", "CIC", "SWS"], {"R": redstone, "C": copper, "I": iron, "S": steel, "W": f"{NS}:copper_cable_1x"})
    block("launch_tube", TUBE, ("steel", "dark", "stripe"),
          [[0, 0, 0, 16, 3, 16], [2, 3, 2, 14, 16, 4], [2, 3, 12, 14, 16, 14], [2, 3, 4, 4, 16, 12], [12, 3, 4, 14, 16, 12]],
          ["S S", "SIS", "SRS"], {"S": steel, "I": iron, "R": redstone})
    recipe("cargo_pod", 1, [" I ", "ISI", "IRI"], {"I": iron, "S": steel, "R": redstone})
    put(f"assets/{NS}/items/cargo_pod.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/cargo_pod"}})
    put(f"assets/{NS}/models/item/cargo_pod.json", {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/cargo_pod"}})
    put(f"data/{NS}/sunrise/item/cargo_pod.json", {"template": "minecraft:paper"})


if __name__ == "__main__":
    main()
