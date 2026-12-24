"""Stone and metal frames for the single, double and royal beds (#503): the wood beds with another frame texture."""
import importlib.util
import json
import os
import random

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
ASSETS = os.path.join(ROOT, "assets", NS)
DATA = os.path.join(ROOT, "data", NS)
SHEET = os.path.join(ROOT, "docs", "art", "bed-materials-503.png")

# material: (sound, hardness, mining tag ingredient, recipe key letter)
MATERIALS = {"stone": ("minecraft:stone", 1.5, "minecraft:stone", "S"),
             "metal": ("minecraft:iron_block", 2.0, "minecraft:iron_ingot", "I")}
# bed: (block suffixes, model suffixes per block)
KINDS = {"single_bed": {"": ("_head", "_foot")},
         "double_bed": {"_left": ("_lefthead", "_leftfoot"), "_right": ("_righthead", "_rightfoot")},
         "royal_bed": {"_left": ("_lefthead", "_leftfoot"), "_right": ("_righthead", "_rightfoot")}}


def load(path):
    with open(path, encoding="utf-8") as stream:
        return json.load(stream)


def save(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(data, stream, indent=2)
        stream.write("\n")


def pixel(colour, factor):
    return tuple(max(0, min(255, round(channel * factor))) for channel in colour)


def stone_texture():
    """Two courses of dressed stone with a light top edge and dark joints."""
    rng = random.Random(503)
    image = Image.new("RGB", (16, 16))
    for y in range(16):
        for x in range(16):
            row = y // 8
            joint = y % 8 == 7 or (x + row * 5) % 11 == 10
            if joint:
                colour, factor = (88, 87, 84), 1.0
            else:
                colour, factor = (134, 132, 127), 1.12 if y % 8 == 0 else 1.0
            image.putpixel((x, y), pixel(colour, factor * rng.uniform(0.94, 1.06)))
    return image


def metal_texture():
    """Brushed steel plates with a seam and four rivets."""
    rng = random.Random(504)
    image = Image.new("RGB", (16, 16))
    for y in range(16):
        streak = rng.uniform(0.95, 1.05)
        for x in range(16):
            factor = streak * rng.uniform(0.98, 1.02)
            if y in (0, 8):
                factor *= 1.2
            elif y in (7, 15):
                factor *= 0.72
            if (x, y) in ((2, 3), (13, 3), (2, 11), (13, 11)):
                factor = 1.35
            elif (x, y) in ((2, 4), (13, 4), (2, 12), (13, 12)):
                factor = 0.65
            image.putpixel((x, y), pixel((146, 155, 166), factor))
    return image


def frame_override(material):
    texture = f"{NS}:block/bed_{material}"
    return {"wood": texture, "particle": texture}


def write_bed(material, kind, sides):
    sound, hardness, ingredient, letter = MATERIALS[material]
    name = f"{material}_{kind}"
    for side, parts in sides.items():
        for model in parts:
            save(os.path.join(ASSETS, "models", "block", f"{name}{model}.json"),
                 {"parent": f"{NS}:block/{kind}{model}", "textures": frame_override(material)})
        states = json.dumps(load(os.path.join(ASSETS, "blockstates", f"{kind}{side}.json")))
        save(os.path.join(ASSETS, "blockstates", f"{name}{side}.json"),
             json.loads(states.replace(f"{NS}:block/{kind}", f"{NS}:block/{name}")))
        block = load(os.path.join(DATA, "sunrise", "block", f"{kind}{side}.json"))
        block["properties"].pop("ignited_by_lava", None)
        block["properties"].update(hardness=hardness, explosion_resistance=6.0, sounds=sound)
        save(os.path.join(DATA, "sunrise", "block", f"{name}{side}.json"), block)
        loot = load(os.path.join(DATA, "loot_table", "blocks", f"{kind}{side}.json"))
        save(os.path.join(DATA, "loot_table", "blocks", f"{name}{side}.json"),
             json.loads(json.dumps(loot).replace(kind, name)))
    save(os.path.join(ASSETS, "models", "item", f"{name}.json"),
         {"parent": f"{NS}:item/{kind}", "textures": frame_override(material)})
    save(os.path.join(ASSETS, "items", f"{name}.json"),
         {"model": {"type": "minecraft:model", "model": f"{NS}:item/{name}"}})
    if "" not in sides:
        save(os.path.join(DATA, "sunrise", "item", f"{name}.json"),
             {"template": "minecraft:paper", "max_stack_size": 16, "block": f"{NS}:{name}_left"})
    pattern, key = {
        "single_bed": (["WG", letter * 2], {"W": "minecraft:white_wool", "G": "minecraft:green_wool"}),
        "double_bed": (["WGW", letter * 3], {"W": "minecraft:white_wool", "G": "minecraft:green_wool"}),
        "royal_bed": (["RRR", f"{letter}G{letter}", letter * 3],
                      {"R": "minecraft:red_wool", "G": "minecraft:gold_ingot"}),
    }[kind]
    save(os.path.join(DATA, "recipe", f"{name}.json"),
         {"type": "minecraft:crafting_shaped", "category": "decorations", "pattern": pattern,
          "key": {**key, letter: ingredient}, "result": {"id": f"{NS}:{name}", "count": 1}})


def contact_sheet():
    spec = importlib.util.spec_from_file_location("cot", os.path.join(ROOT, "tools", "make_prisoner_cot.py"))
    cot = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cot)
    sheet = Image.new("RGB", (1110, 1000), (139, 139, 139))
    draw = ImageDraw.Draw(sheet)
    for row, kind in enumerate(KINDS):
        model = load(os.path.join(ASSETS, "models", "item", f"{kind}.json"))
        for column, material in enumerate(("wood", *MATERIALS)):
            textures = dict(model["textures"])
            if material != "wood":
                textures.update(frame_override(material))
            maps = {key: Image.open(os.path.join(ASSETS, "textures", value.split(":")[1] + ".png")).convert("RGBA")
                    for key, value in textures.items()}
            wide = kind != "single_bed"
            image = cot.render_iso(model["elements"], maps, size=320, scale=5.6 if wide else 7.0,
                                   center=(16 if wide else 8, 8, 16))
            position = (20 + column * 340, 20 + row * 330)
            sheet.paste(image, position, image)
            draw.text(position, f"{material} {kind.replace('_', ' ')}", fill=(20, 20, 20))
    for column, material in enumerate(MATERIALS):
        texture = Image.open(os.path.join(ASSETS, "textures", "block", f"bed_{material}.png")).convert("RGB")
        sheet.paste(texture.resize((64, 64), Image.NEAREST), (1036, 40 + column * 90))
    os.makedirs(os.path.dirname(SHEET), exist_ok=True)
    sheet.save(SHEET, optimize=True)


def main():
    stone_texture().save(os.path.join(ASSETS, "textures", "block", "bed_stone.png"), optimize=True)
    metal_texture().save(os.path.join(ASSETS, "textures", "block", "bed_metal.png"), optimize=True)
    for material in MATERIALS:
        for kind, sides in KINDS.items():
            write_bed(material, kind, sides)
    contact_sheet()


if __name__ == "__main__":
    main()
