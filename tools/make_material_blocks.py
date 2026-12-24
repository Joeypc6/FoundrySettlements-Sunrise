"""#235/#229: walls, floors, fences, chairs and dining tables of each material, and silver furniture.

Every material row (data/foundry_settlements/foundry_materials) gets the five blocks: textures
recoloured from the item art, models, shapes, loot, recipes, tags and its row's `blocks` list.
Block hardness and blast resistance scale by the row's max_hp_factor. Silver gets the two pieces
of furniture, made at the fabrication bench. It also writes foundry_goods: what every item made
of a material is made of (price, weight, anvil repair). Run after the armour and weapon scripts.

Usage: python tools/make_material_blocks.py [--root DIR] [--lang FILE] [--sheet]
"""
import argparse
import json
import random
import re
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
NS = "foundry_settlements"
SILVER = f"{NS}:silver"
PIECES = ("wall", "floor", "fence", "chair", "dining_table")
FURNITURE = ("chair", "dining_table")
# Vanilla gold has no ore row or item art in this repository.
GOLD_PALETTE = [(150, 96, 16), (222, 166, 30), (250, 214, 74), (255, 244, 160)]
ACCENTS = {"jade": "veins", "plasteel": "sheen", "uranium": "specks"}
SOUNDS = {"jade": "minecraft:stone", "gold": "minecraft:gold_block"}
HARDNESS = {"wall": (3.0, 6.0), "floor": (2.0, 6.0), "fence": (3.0, 6.0), "chair": (2.0, 3.0), "dining_table": (2.0, 3.0)}
RECIPES = {
    "wall": (["MM", "MM"], 2, "building"),
    "floor": (["MMM"], 2, "building"),
    "fence": (["MSM", "MSM"], 3, "building"),
    "chair": (["M  ", "MMM", "S S"], 1, "decorations"),
    "dining_table": (["MMM", "S S"], 1, "decorations"),
}
# Silver is a small-volume material: ten times what a piece of another material takes.
SILVER_UNITS = {"chair": 40, "dining_table": 30}
# Units of the vanilla golden gear, which keeps its vanilla recipes.
GOLDEN = {"helmet": 5, "chestplate": 8, "leggings": 7, "boots": 4, "sword": 2, "pickaxe": 3, "axe": 3, "shovel": 1, "hoe": 2}
NAMES = {
    "en_us": ({"steel": "Steel", "plasteel": "Plasteel", "uranium": "Uranium", "jade": "Jade", "gold": "Gold", "silver": "Silver"},
              {"wall": "{} Wall", "floor": "{} Floor", "fence": "{} Fence", "chair": "{} Chair", "dining_table": "{} Dining Table"}),
    "de_de": ({"steel": "Stahl", "plasteel": "Plaststahl", "uranium": "Uran", "jade": "Jade", "gold": "Gold", "silver": "Silber"},
              {"wall": "{}wand", "floor": "{}boden", "fence": "{}zaun", "chair": "{}stuhl", "dining_table": "{}-Esstisch"}),
    "ar_sa": ({"steel": "فولاذي", "plasteel": "من الفولاذ اللدن", "uranium": "من اليورانيوم", "jade": "من اليشم", "gold": "ذهبي", "silver": "فضي"},
              {"wall": "جدار {}", "floor": "أرضية {}", "fence": "سياج {}", "chair": "كرسي {}", "dining_table": "طاولة طعام {}"}),
    "tr_tr": ({"steel": "Çelik", "plasteel": "Plasçelik", "uranium": "Uranyum", "jade": "Yeşim", "gold": "Altın", "silver": "Gümüş"},
              {"wall": "{} Duvar", "floor": "{} Zemin", "fence": "{} Çit", "chair": "{} Sandalye", "dining_table": "{} Yemek Masası"}),
}
ARABIC_FEMININE = {"wall": False, "floor": True, "fence": False, "chair": False, "dining_table": True}


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_text(path, text):
    newline = "\r\n" if path.is_file() and b"\r\n" in path.read_bytes() else "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline=newline)


def write(path, value):
    write_text(path, json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def add_values(path, key, values, fresh):
    document = read(path) if path.is_file() else fresh
    missing = [value for value in values if value not in document[key]]
    if missing or not path.is_file():
        document[key].extend(missing)
        write(path, document)


def set_blocks(path, ids):
    """Adds ids to a material row's `blocks`, keeping the rest of the file as it is written."""
    text = path.read_text(encoding="utf-8")
    old = read(path).get("blocks", [])
    blocks = old + [i for i in ids if i not in old]
    line = '"blocks":  [' + ", ".join(json.dumps(i) for i in blocks) + "]"
    if "blocks" in read(path):
        text = re.sub(r'"blocks":\s*\[[^\]]*\]', lambda _: line, text)
    else:
        end = text.rstrip().rfind("}")
        text = text[:end].rstrip() + ",\n    " + line + "\n}\n"
    write_text(path, text)


def lum(rgb):
    return 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2]


def palette_of(root, material):
    """Four colours, dark to light, from the material's item art."""
    if material == "gold":
        return GOLD_PALETTE
    image = Image.open(root / "assets" / NS / "textures/item" / f"{material}.png").convert("RGBA")
    colours = sorted({p[:3] for p in (image.getpixel((x, y)) for y in range(image.height) for x in range(image.width)) if p[3] == 255}, key=lum)
    # The darkest entries are the outline.
    return [colours[int(f * (len(colours) - 1))] for f in (0.25, 0.55, 0.8, 1.0)]


def ramp(palette, t):
    t = max(0.0, min(1.0, t)) * (len(palette) - 1)
    k = min(int(t), len(palette) - 2)
    f = t - k
    return tuple(int(round(a + (b - a) * f)) for a, b in zip(palette[k], palette[k + 1]))


def surface(palette, seed, level):
    """A 16x16 tile whose tone per pixel is `level(x, y)` in 0..1, with a little grain."""
    rnd = random.Random(seed)
    image = Image.new("RGBA", (16, 16))
    for y in range(16):
        for x in range(16):
            image.putpixel((x, y), ramp(palette, level(x, y) + rnd.uniform(-0.04, 0.04)) + (255,))
    return image


def accent(image, palette, kind):
    light, dark = palette[-1], palette[0]
    if kind == "veins":
        for x, y in ((2, 3), (3, 4), (4, 4), (5, 5), (10, 2), (11, 3), (11, 4), (6, 11), (7, 12), (8, 12), (13, 10), (14, 11)):
            image.putpixel((x, y), light + (255,))
    elif kind == "sheen":
        for x, y in ((3, 2), (4, 1), (2, 3), (11, 10), (12, 9), (10, 11)):
            image.putpixel((x, y), light + (255,))
    elif kind == "specks":
        for x, y in ((3, 2), (12, 5), (6, 10), (10, 13), (14, 2)):
            image.putpixel((x, y), light + (255,))
            image.putpixel((x, min(15, y + 1)), dark + (255,))
    return image


def wall_texture(palette, material):
    """Staggered blocks in courses of four rows, lit from the top left."""
    def level(x, y):
        row, inner = y // 4, y % 4
        column = (x + (4 if row % 2 else 0)) % 8
        if inner == 3 or column == 7:
            return 0.08
        if inner == 0 or column == 0:
            return 0.72
        return 0.46
    return accent(surface(palette, material + "wall", level), palette, ACCENTS.get(material))


def floor_texture(palette, material):
    """Four bevelled tiles."""
    def level(x, y):
        cx, cy = x % 8, y % 8
        if cx == 7 or cy == 7:
            return 0.12
        if cx == 0 or cy == 0:
            return 0.82
        return 0.55 + (0.08 if (x // 8 + y // 8) % 2 else 0.0)
    return accent(surface(palette, material + "floor", level), palette, ACCENTS.get(material))


def fence_texture(palette, material):
    """Brushed bars: long streaks with a lit top and a shadowed foot."""
    def level(x, y):
        band = y % 8
        if band == 0:
            return 0.78
        if band == 7:
            return 0.2
        return 0.5 + (0.12 if (y * 5 + x // 5) % 3 == 0 else 0.0)
    return accent(surface(palette, material + "fence", level), palette, ACCENTS.get(material))


def recolour(source, palette, tone):
    """The source's light and shade in the material's colours, around `tone` (0 dark, 1 light)."""
    image = Image.open(source).convert("RGBA")
    pixels = [image.getpixel((x, y)) for y in range(image.height) for x in range(image.width)]
    low = min(lum(p) for p in pixels if p[3])
    high = max(lum(p) for p in pixels if p[3])
    # Faint grain stays faint: a narrow source is not stretched over the whole palette.
    gain = 0.76 / max(high - low, 90)
    out = Image.new("RGBA", image.size)
    for i, p in enumerate(pixels):
        t = tone + (lum(p) - (low + high) / 2) * gain
        out.putpixel((i % image.width, i // image.width), ramp(palette, t) + (p[3],))
    return out


def save(root, name, image):
    path = root / "assets" / NS / "textures/block" / f"{name}.png"
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path)


def art(root, material):
    textures = root / "assets" / NS / "textures/block"
    palette = palette_of(root, material)
    if material != "silver":
        save(root, f"{material}_wall", wall_texture(palette, material))
        save(root, f"{material}_floor", floor_texture(palette, material))
        save(root, f"{material}_fence", fence_texture(palette, material))
    save(root, f"{material}_furniture", recolour(textures / "furniture_wood.png", palette, 0.5))
    save(root, f"{material}_seat", recolour(textures / "chair_seat.png", palette, 0.6))
    save(root, f"{material}_table_top", recolour(textures / "dining_table_top.png", palette, 0.62))
    save(root, f"{material}_table_leg", recolour(textures / "dining_table_leg.png", palette, 0.34))


def assets(root, material, piece):
    name = f"{material}_{piece}"
    base = root / "assets" / NS
    model = f"{NS}:block/{name}"
    texture = lambda t: f"{NS}:block/{t}"
    item_model = model
    if piece in ("wall", "floor"):
        write(base / "models/block" / f"{name}.json", {"parent": "minecraft:block/cube_all", "textures": {"all": texture(name)}})
        states = {"variants": {"": {"model": model}}}
    elif piece == "fence":
        for part in ("post", "side", "inventory"):
            write(base / "models/block" / f"{name}_{part}.json",
                  {"parent": f"minecraft:block/fence_{part}", "textures": {"texture": texture(name)}})
        item_model = f"{model}_inventory"
        states = {"multipart": [{"apply": {"model": f"{model}_post"}}]}
        for facing, turn in (("north", 0), ("east", 90), ("south", 180), ("west", 270)):
            apply = {"model": f"{model}_side", "uvlock": True}
            if turn:
                apply["y"] = turn
            states["multipart"].append({"when": {facing: "true"}, "apply": apply})
    else:
        shape = read(base / "models/block" / f"{piece}.json")
        if piece == "chair":
            shape["textures"] = {"wood": texture(f"{material}_furniture"), "seat": texture(f"{material}_seat"),
                                 "particle": texture(f"{material}_furniture")}
        else:
            shape["textures"] = {"top": texture(f"{material}_table_top"), "leg": texture(f"{material}_table_leg"),
                                 "particle": texture(f"{material}_table_top")}
        write(base / "models/block" / f"{name}.json", shape)
        states = json.loads((base / "blockstates" / f"{piece}.json").read_text(encoding="utf-8").replace(f"block/{piece}", f"block/{name}"))
    write(base / "blockstates" / f"{name}.json", states)
    write(base / "items" / f"{name}.json", {"model": {"type": "minecraft:model", "model": item_model}})


def block(root, material, piece, hp):
    data = root / "data" / NS
    name = f"{material}_{piece}"
    hardness, resistance = HARDNESS[piece]
    sounds = SOUNDS.get(material, "minecraft:iron_block")
    if piece in FURNITURE:
        declaration = read(data / "sunrise/block" / f"{piece}.json")
        properties = declaration["properties"]
    else:
        declaration = {"template": "minecraft:oak_fence" if piece == "fence" else "minecraft:stone", "properties": {}}
        properties = declaration["properties"]
    properties.update(hardness=round(hardness * hp, 2), explosion_resistance=round(resistance * hp, 2),
                      sounds=sounds, ignited_by_lava=False)
    write(data / "sunrise/block" / f"{name}.json", declaration)
    write(data / "loot_table/blocks" / f"{name}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{name}",
    })


def goods(root, materials):
    """item -> what it is made of, from the recipes of each material's own pieces."""
    data = root / "data" / NS
    families = [piece for piece in PIECES]
    for folder in ("foundry_armour_pieces", "foundry_weapons"):
        families += [path.stem for path in sorted((data / folder).glob("*.json"))]
    table = {}
    for material, row in materials.items():
        ingredient = (row.get("items") or [f"{NS}:{material}"])[0]
        for family in families:
            path = data / "recipe" / f"{material}_{family}.json"
            if not path.is_file():
                continue
            recipe = read(path)
            letters = [k for k, v in recipe["key"].items() if v == ingredient]
            cells = sum(line.count(letter) for line in recipe["pattern"] for letter in letters)
            if cells:
                units = cells / recipe["result"].get("count", 1)
                table[recipe["result"]["id"]] = {"material": f"{NS}:{material}", "units": round(units, 4)}
    for piece, units in SILVER_UNITS.items():
        table[f"{NS}:silver_{piece}"] = {"material": SILVER, "units": units}
    table[f"{NS}:silver_tile"] = {"material": SILVER, "units": 70}
    if "gold" in materials:
        for piece, units in GOLDEN.items():
            table[f"minecraft:golden_{piece}"] = {"material": f"{NS}:gold", "units": units}
    write(data / "foundry_goods/materials.json", table)


def lang(materials):
    out = {}
    for code, (words, forms) in NAMES.items():
        keys = out[code] = {}
        for material in list(materials) + ["silver"]:
            for piece in (FURNITURE if material == "silver" else PIECES):
                word = words.get(material, material.replace("_", " ").title())
                if code == "ar_sa" and ARABIC_FEMININE[piece] and word in ("فولاذي", "ذهبي", "فضي"):
                    word += "ة"
                text = forms[piece].format(word)
                keys[f"block.{NS}.{material}_{piece}"] = text
                # The fabrication bench window names its products as items.
                if material == "silver":
                    keys[f"item.{NS}.{material}_{piece}"] = text
    return out


def generate(root):
    data = root / "data" / NS
    materials = {path.stem: read(path) for path in sorted((data / "foundry_materials").glob("*.json"))}
    made, fences = [], []
    for material in list(materials) + ["silver"]:
        pieces = FURNITURE if material == "silver" else PIECES
        art(root, material)
        row = materials.get(material)
        for piece in pieces:
            item_id = f"{NS}:{material}_{piece}"
            assets(root, material, piece)
            block(root, material, piece, row["max_hp_factor"] if row else 1.0)
            made.append(item_id)
            if piece == "fence":
                fences.append(item_id)
            if row:
                pattern, count, category = RECIPES[piece]
                ingredient = (row.get("items") or [f"{NS}:{material}"])[0]
                key = {"M": ingredient}
                if any("S" in line for line in pattern):
                    key["S"] = "minecraft:stick"
                write(data / "recipe" / f"{material}_{piece}.json", {
                    "type": "minecraft:crafting_shaped", "category": category, "pattern": pattern, "key": key,
                    "result": {"id": item_id, "count": count}})
        if row:
            set_blocks(data / "foundry_materials" / f"{material}.json", [f"{NS}:{material}_{piece}" for piece in pieces])
    tags = root / "data/minecraft/tags/block"
    add_values(tags / "mineable/pickaxe.json", "values", made, {"replace": False, "values": []})
    add_values(tags / "fences.json", "values", fences, {"replace": False, "values": []})
    add_values(data / "sunrise/creative_tab/main.json", "items", made, {"items": []})
    goods(root, materials)
    return materials


def sheet(root, materials):
    """Every block texture at 8x, one material a row, the wooden originals on top."""
    textures = root / "assets" / NS / "textures/block"
    kinds = ("wall", "floor", "fence", "furniture", "seat", "table_top", "table_leg")
    originals = (None, None, None, "furniture_wood", "chair_seat", "dining_table_top", "dining_table_leg")
    rows = [list(originals)] + [[f"{m}_{k}" if (textures / f"{m}_{k}.png").is_file() else None for k in kinds]
                                for m in list(materials) + ["silver"]]
    cell = 16 * 8 + 8
    image = Image.new("RGB", (cell * len(kinds) + 8, cell * len(rows) + 8), (58, 58, 62))
    for y, row in enumerate(rows):
        for x, name in enumerate(row):
            if name:
                tile = Image.open(textures / f"{name}.png").convert("RGBA").crop((0, 0, 16, 16)).resize((128, 128), Image.NEAREST)
                image.paste(tile, (8 + x * cell, 8 + y * cell), tile)
    path = root / "docs/art/material-blocks-235.png"
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--lang", type=Path, help="write the block names as {locale: {key: text}}")
    parser.add_argument("--sheet", action="store_true", help="draw docs/art/material-blocks-235.png")
    args = parser.parse_args()
    materials = generate(args.root)
    if args.lang:
        write(args.lang, lang(materials))
    if args.sheet:
        sheet(args.root, materials)


if __name__ == "__main__":
    main()
