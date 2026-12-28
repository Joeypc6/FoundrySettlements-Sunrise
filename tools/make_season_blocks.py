"""#917, #918: rich loam, hydroponic basin and sun lamp: models, block data, recipes and loot from existing textures; the loam draws its own."""
import json
import os
import random

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
LAMP = {"frame": f"{NS}:block/lamp_steel", "brass": f"{NS}:block/foundry_brass", "dark": f"{NS}:block/battery_buffer_dark"}
SOIL = ((46, 30, 20), (58, 38, 25), (72, 48, 31), (88, 60, 39), (104, 74, 49))
BONE = ((168, 156, 132), (214, 205, 184))


def put(relative, value, newline="\n"):
    path = os.path.join(ROOT, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline=newline) as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def box(lo, hi, side, top=None, bottom=None):
    faces = {f: {"texture": f"#{side}"} for f in ("north", "east", "south", "west")}
    faces["up"] = {"texture": f"#{top or side}"}
    faces["down"] = {"texture": f"#{bottom or side}"}
    return {"from": lo, "to": hi, "faces": faces}


def recipe(name, pattern, key, count, category):
    put(f"data/{NS}/recipe/{name}.json", {
        "type": "minecraft:crafting_shaped", "category": category, "pattern": pattern, "key": key,
        "result": {"id": f"{NS}:{name}", "count": count},
    })


def common(name, variants, item_model, block):
    put(f"assets/{NS}/blockstates/{name}.json", {"variants": {k: {"model": f"{NS}:block/{v}"} for k, v in variants.items()}})
    put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{item_model}"}})
    put(f"data/{NS}/sunrise/block/{name}.json", block)
    put(f"data/{NS}/loot_table/blocks/{name}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{name}",
    })


def loam_texture(name):
    rng = random.Random(name)
    image = Image.new("RGBA", (16, 16), (*SOIL[1], 255))

    def dot(x, y, color):
        image.putpixel((x % 16, y % 16), (*color, 255))

    for _ in range(46):
        x, y, color = rng.randrange(16), rng.randrange(16), SOIL[rng.choice((0, 0, 2, 2, 2, 3))]
        for i in range(rng.randint(1, 3)):
            dot(x + i, y, color)
        if rng.random() < 0.35:
            dot(x, y + 1, color)
    for _ in range(9):
        dot(rng.randrange(16), rng.randrange(16), SOIL[4])
    for _ in range(7):
        x, y = rng.randrange(16), rng.randrange(16)
        dot(x, y, BONE[1])
        dot(*((x + 1, y) if rng.random() < 0.6 else (x, y + 1)), BONE[0])
    image.save(os.path.join(ROOT, f"assets/{NS}/textures/block/{name}.png"))


def rich_loam():
    loam_texture("rich_loam_top")
    loam_texture("rich_loam_side")
    put(f"assets/{NS}/models/block/rich_loam.json", {
        "parent": "minecraft:block/cube_bottom_top",
        "textures": {"top": f"{NS}:block/rich_loam_top", "side": f"{NS}:block/rich_loam_side", "bottom": f"{NS}:block/rich_loam_side"},
    })
    common("rich_loam", {"": "rich_loam"}, "rich_loam", {
        "template": "minecraft:dirt",
        "properties": {"hardness": 0.6, "explosion_resistance": 0.6, "sounds": "minecraft:gravel"},
    })
    recipe("rich_loam", ["BDB", "DDD", "BDB"], {"B": "minecraft:bone_meal", "D": "minecraft:dirt"}, 4, "building")


def hydroponic_basin():
    walls = [box([0, 0, 0], [16, 16, 1], "frame"), box([0, 0, 15], [16, 16, 16], "frame"),
             box([0, 0, 1], [1, 16, 15], "frame"), box([15, 0, 1], [16, 16, 15], "frame")]
    put(f"assets/{NS}/models/block/hydroponic_basin.json", {
        "parent": "minecraft:block/block",
        "textures": LAMP | {"particle": LAMP["frame"], "bed": "minecraft:block/moss_block"},
        "elements": [*walls, box([1, 0, 1], [15, 14, 15], "dark", top="bed"), box([5, 6, -0.02], [11, 9, 0], "brass")],
    })
    shape = [[0, 0, 0, 1, 1, 1]]
    common("hydroponic_basin", {"": "hydroponic_basin"}, "hydroponic_basin", {
        "template": "minecraft:iron_block",
        "properties": {"hardness": 2.5, "explosion_resistance": 4.0, "sounds": "minecraft:iron_block", "occludes": False},
        "shapes": {"default": shape},
        "collision_shapes": {"default": shape},
    })
    recipe("hydroponic_basin", ["IGI", "GBG", "IWI"], {
        "I": "minecraft:iron_ingot", "G": "minecraft:glass", "B": "minecraft:barrel", "W": f"{NS}:copper_cable_1x"}, 2, "redstone")


def sun_lamp():
    parts = [box([4, 0, 4], [12, 2, 12], "frame"), box([7, 2, 7], [9, 9, 9], "brass"),
             box([1, 9, 1], [15, 15, 15], "lens", top="frame"), box([3, 15, 3], [13, 16, 13], "frame")]
    for state, lens in (("off", "lamp_glass_dark"), ("on", "lamp_glass_warm")):
        put(f"assets/{NS}/models/block/sun_lamp_{state}.json", {
            "parent": "minecraft:block/block",
            "textures": LAMP | {"particle": LAMP["frame"], "lens": f"{NS}:block/{lens}"},
            "elements": parts,
        })
    shape = [[4 / 16, 0, 4 / 16, 12 / 16, 9 / 16, 12 / 16], [1 / 16, 9 / 16, 1 / 16, 15 / 16, 1, 15 / 16]]
    common("sun_lamp", {"lit=false": "sun_lamp_off", "lit=true": "sun_lamp_on"}, "sun_lamp_on", {
        "template": "minecraft:iron_block",
        "properties": {"hardness": 2.0, "explosion_resistance": 4.0, "sounds": "minecraft:glass", "occludes": False},
        "state_properties": {"lit": {"type": "boolean"}},
        "default_state": {"lit": "false"},
        "state_light": {"property": "lit", "values": {"true": 15}, "default": 0},
        "shapes": {"default": shape},
        "collision_shapes": {"default": shape},
    })
    recipe("sun_lamp", ["SGS", "LRL", "SWS"], {
        "S": f"{NS}:steel", "G": "minecraft:glowstone_dust", "L": "minecraft:glass", "R": "minecraft:redstone_block",
        "W": f"{NS}:copper_cable_1x"}, 1, "redstone")


def tags():
    put("data/minecraft/tags/block/supports_crops.json", {"replace": False, "values": [f"{NS}:rich_loam", f"{NS}:hydroponic_basin"]})
    for tool, blocks in (("pickaxe", ["hydroponic_basin", "sun_lamp"]), ("shovel", ["rich_loam"])):
        relative = f"data/minecraft/tags/block/mineable/{tool}.json"
        with open(os.path.join(ROOT, relative), encoding="utf-8", newline="") as stream:
            text = stream.read()
        tag = json.loads(text)
        tag["values"] += [f"{NS}:{b}" for b in blocks if f"{NS}:{b}" not in tag["values"]]
        put(relative, tag, "\r\n" if "\r\n" in text else "\n")


if __name__ == "__main__":
    rich_loam()
    hydroponic_basin()
    sun_lamp()
    tags()
