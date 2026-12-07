"""TS3-icebox: the ice box block (a barrel-like 27-slot container: planks, iron straps, a frost-blue lid).
Writes its three 16x16 textures (drawn here, no outside art), the block declaration (template
minecraft:barrel, so it should inherit the item inventory: SDK gate I0), model, blockstate, item
definition, recipe (planks ring around a barrel), loot table, axe tag, creative-tab entry, and the en/de
lang keys of the whole TS3 feature. Safe to run again. Run after tools/make_blocks.py and
tools/make_sculptures.py (it uses their helpers)."""
import json
import os
import random
import sys

from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_blocks as mb  # noqa: E402
import make_sculptures as ms  # noqa: E402

NS, ROOT, put = mb.NS, mb.ROOT, mb.put
NAME = "ice_box"

WOOD = (150, 112, 70)
WOOD_DARK = (112, 82, 50)
IRON = (96, 100, 108)
IRON_LIGHT = (140, 146, 156)
FROST = (190, 226, 242)
FROST_DEEP = (120, 176, 214)


def wood(seed):
    """Vertical planks with a dark seam every 4 pixels and a little grain."""
    rnd = random.Random(seed)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            seam = x % 4 == 3
            base = WOOD_DARK if seam else WOOD
            px[x, y] = mb.shade(base, rnd.uniform(0.93, 1.06))
    return img


def side():
    """Planks with two iron straps (rows 2-3 and 12-13) and a rivet at each strap's end."""
    img = wood(51)
    px = img.load()
    rnd = random.Random(52)
    for rows in ((2, 3), (12, 13)):
        for y in rows:
            for x in range(16):
                px[x, y] = mb.shade(IRON_LIGHT if y == rows[0] else IRON, rnd.uniform(0.95, 1.05))
        px[1, rows[0]] = (60, 62, 68)
        px[14, rows[0]] = (60, 62, 68)
    return img


def frost():
    """The lid: a frame of planks around a frosted blue-white panel with ice crystals."""
    img = wood(53)
    px = img.load()
    rnd = random.Random(54)
    for y in range(2, 14):
        for x in range(2, 14):
            edge = x in (2, 13) or y in (2, 13)
            px[x, y] = mb.shade(FROST_DEEP if edge else FROST, rnd.uniform(0.95, 1.04))
    # Crystals: a few bright diagonals.
    for x, y in ((4, 4), (5, 5), (6, 6), (9, 4), (10, 5), (7, 9), (8, 10), (9, 11), (11, 8), (5, 10)):
        px[x, y] = (244, 252, 255)
    # Iron corner plates.
    for cx, cy in ((0, 0), (14, 0), (0, 14), (14, 14)):
        for dx in (0, 1):
            for dy in (0, 1):
                px[cx + dx, cy + dy] = IRON_LIGHT if (dx + dy) % 2 == 0 else IRON
    return img


def metal():
    """The base: a riveted iron plate."""
    rnd = random.Random(55)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            px[x, y] = mb.shade(IRON, rnd.uniform(0.94, 1.05))
    for x in range(16):
        px[x, 0] = px[x, 15] = IRON_LIGHT
    for y in range(16):
        px[0, y] = px[15, y] = IRON_LIGHT
    for x, y in ((2, 2), (13, 2), (2, 13), (13, 13)):
        px[x, y] = (58, 60, 66)
    return img


# Vanilla barrel's blockstate turns the model by `facing` (up is the model as is).
ROT = {
    "up": {},
    "down": {"x": 180},
    "north": {"x": 90},
    "east": {"x": 90, "y": 90},
    "south": {"x": 90, "y": 180},
    "west": {"x": 90, "y": 270},
}

LANG = {
    "block.foundry_settlements.ice_box": ("Ice Box", "Eisschrank"),
    "message.foundry_settlements.icebox_dry": ("The ice box at (%s %s %s) has run out of ice.", "Der Eisschrank bei (%s %s %s) hat kein Eis mehr."),
    "message.foundry_settlements.no_freezer": ("No freezer for the remains of %s.", "Keine Kühlung für die Überreste von %s."),
    "message.foundry_settlements.jade_icebox": ("Cold: %s C, ice left %s days", "Kalt: %s C, Eis für %s Tage"),
    "message.foundry_settlements.jade_icebox_warm": ("Warm: needs ice", "Warm: braucht Eis"),
    "screen.foundry_settlements.req_from_station": ("Ice box at (%s %s %s)", "Eisschrank bei (%s %s %s)"),
    "job.foundry_settlements.supply_ice": ("Bring %s to the ice box", "%s zum Eisschrank bringen"),
    "job.foundry_settlements.chill": ("Move %s to a freezer", "%s in eine Kühlung bringen"),
    "thought.foundry_settlements.no_ice": ("No ice for the ice box", "Kein Eis für den Eisschrank"),
    "thought.foundry_settlements.remains_about": ("Remains lying about", "Überreste liegen herum"),
}


def main():
    for tex, draw in (("ice_box_wood", side), ("ice_box_frost", frost), ("ice_box_metal", metal)):
        path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{tex}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        draw().save(path)
    # A barrel-like container: it keeps the barrel's inventory and open/close behaviour (gate I0).
    put(f"data/{NS}/sunrise/block/{NAME}.json", {
        "template": "minecraft:barrel",
        "properties": {"hardness": 2.0, "explosion_resistance": 2.0, "sounds": "minecraft:oak_planks"},
    })
    put(f"assets/{NS}/models/block/{NAME}.json", {
        "parent": "minecraft:block/cube_bottom_top",
        "textures": {
            "top": f"{NS}:block/ice_box_frost", "side": f"{NS}:block/ice_box_wood",
            "bottom": f"{NS}:block/ice_box_metal", "particle": f"{NS}:block/ice_box_wood",
        },
    })
    put(f"assets/{NS}/blockstates/{NAME}.json", {"variants": {
        f"facing={f},open={o}": {"model": f"{NS}:block/{NAME}", **rot} for f, rot in ROT.items() for o in ("false", "true")
    }})
    put(f"assets/{NS}/items/{NAME}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{NAME}"}})
    put(f"data/{NS}/recipe/{NAME}.json", {
        "type": "minecraft:crafting_shaped", "category": "misc",
        "pattern": ["PPP", "PBP", "PPP"],
        "key": {"P": "#minecraft:planks", "B": "minecraft:barrel"},
        "result": {"id": f"{NS}:{NAME}", "count": 1},
    })
    put(f"data/{NS}/loot_table/blocks/{NAME}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{NAME}"}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{NAME}",
    })
    ms.merged("data/minecraft/tags/block/mineable/axe.json", "values", [f"{NS}:{NAME}"])
    ms.merged(f"data/{NS}/sunrise/creative_tab/main.json", "items", [f"{NS}:{NAME}"])
    for lang, col in (("en_us", 0), ("de_de", 1)):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        for key, values in LANG.items():
            text.setdefault(key, values[col])
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
