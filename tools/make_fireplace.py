"""TS1-temperature: the fireplace block (a stone hearth with a recessed 3D fire opening; a heater with a 21 C thermostat
that burns coal, charcoal, logs or planks fed by right click or a colonist's refill job). Writes its
textures (vanilla style, drawn here), 3D element models, blockstate, item, recipe (6 bricks + iron ingot +
flint and steel in a ring), loot table, tags, creative-tab entry and en/de names. Safe to run again.
Run after tools/make_blocks.py and tools/make_sculptures.py."""
import json
import os
import random
import sys

from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_blocks as mb  # noqa: E402
import make_sculptures as ms  # noqa: E402

NS, ROOT, put = mb.NS, mb.ROOT, mb.put
NAME = "fireplace"

STONE = (128, 126, 122)
MORTAR = (92, 90, 88)
DRESSED = (146, 142, 135)
SOOT = (30, 28, 28)


def bricks(seed):
    """Stone bricks: 8x4 courses, offset every other row, mortar lines between."""
    rnd = random.Random(seed)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            row = y // 4
            off = 4 if row % 2 else 0
            line = y % 4 == 3 or (x + off) % 8 == 7
            base = MORTAR if line else STONE
            px[x, y] = mb.shade(base, rnd.uniform(0.92, 1.06))
    return img


def side():
    return bricks(31)


def top():
    img = bricks(32)
    px = img.load()
    # The chimney hole: a dark square in the middle.
    for y in range(5, 11):
        for x in range(5, 11):
            edge = x in (5, 10) or y in (5, 10)
            px[x, y] = (46, 44, 44) if edge else (22, 21, 21)
    return img


def front():
    """Bricks around the opening: a dressed lintel with a keystone, jamb stones, a sill and soot above."""
    img = bricks(33)
    px = img.load()
    rnd = random.Random(34)
    for y in range(2, 4):
        for x in range(1, 15):
            base = MORTAR if x in (5, 10) else DRESSED
            px[x, y] = mb.shade(base, rnd.uniform(0.94, 1.05) * (1.08 if y == 2 else 0.9))
    for y in range(1, 4):
        for x in range(6, 10):
            px[x, y] = mb.shade(DRESSED, rnd.uniform(0.98, 1.06) * (1.16 if y == 1 else 1.0))
    for y in range(4, 14):
        for x in (2, 13):
            px[x, y] = mb.shade(MORTAR if y % 5 == 3 else DRESSED, rnd.uniform(0.92, 1.04))
    for y in range(14, 16):
        for x in range(16):
            px[x, y] = mb.shade(DRESSED, rnd.uniform(0.94, 1.05) * (1.12 if y == 14 else 0.82))
    for x, y in ((5, 1), (10, 1), (6, 0), (7, 0), (8, 0), (9, 0)):
        px[x, y] = mb.shade(px[x, y], 0.7)
    for y in range(4, 14):
        for x in range(3, 13):
            px[x, y] = mb.shade(SOOT, rnd.uniform(0.85, 1.15))
    for x in (3, 12):
        px[x, 4] = mb.shade(DRESSED, 0.88)
    return img


def soot():
    """The hearth's inner walls: the same courses, blackened."""
    rnd = random.Random(35)
    img = bricks(36)
    px = img.load()
    for y in range(16):
        for x in range(16):
            r, g, b = px[x, y]
            k = rnd.uniform(0.24, 0.32)
            px[x, y] = (int(r * k), int(g * k * 0.97), int(b * k * 0.95))
    return img


def ash_log():
    """The burnt-out logs, laid out as vanilla's campfire_log: bark rows 0-3, end grain 0-3 x 4-7, ash bed 8-15."""
    rnd = random.Random(37)
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y in range(4):
        for x in range(16):
            crack = (x * 3 + y * 5) % 11 == 0
            px[x, y] = mb.shade((52, 49, 47) if crack else (108, 103, 98), rnd.uniform(0.82, 1.14)) + (255,)
    for y in range(4, 8):
        for x in range(4):
            rim = x in (0, 3) or y in (4, 7)
            px[x, y] = mb.shade((86, 81, 77) if rim else (146, 140, 132), rnd.uniform(0.9, 1.08)) + (255,)
    for y in range(8, 16):
        for x in range(16):
            fleck = rnd.random() < 0.18
            px[x, y] = mb.shade((138, 134, 128) if fleck else (66, 63, 61), rnd.uniform(0.82, 1.12)) + (255,)
    return img


def box(lo, hi, **faces):
    """A cuboid; each face is a texture key, or (key, uv). Faces on the block's own boundary get their cullface."""
    edge = {"north": lo[2] == 0, "south": hi[2] == 16, "west": lo[0] == 0, "east": hi[0] == 16,
            "down": lo[1] == 0, "up": hi[1] == 16}
    out = {}
    for side_name, spec in faces.items():
        key, uv = spec if isinstance(spec, tuple) else (spec, None)
        face = {"texture": f"#{key}"}
        if uv:
            face["uv"] = uv
        if edge[side_name]:
            face["cullface"] = side_name
        out[side_name] = face
    return {"from": lo, "to": hi, "faces": out}


def frame():
    """The stone around a 10x10 hearth 5 deep; the front faces north."""
    corner = [box([x, 11, 0], [x + 1, 12, 5], north="front", down="soot", **{inner: "soot"})
              for x, inner in ((3, "east"), (12, "west"))]
    return [
        box([0, 0, 5], [16, 16, 16], west="side", east="side", south="side", up="top", down="top"),
        box([0, 0, 0], [16, 2, 5], north="front", west="side", east="side", down="top", up=("bed", [0, 8, 16, 13])),
        box([0, 12, 0], [16, 16, 5], north="front", west="side", east="side", up="top", down="soot"),
        box([0, 2, 0], [3, 12, 5], north="front", west="side", east="soot"),
        box([13, 2, 0], [16, 12, 5], north="front", east="side", west="soot"),
        box([3, 2, 5], [13, 12, 5], north="soot"),
    ] + corner


def logs(lit):
    """Two logs lying along the hearth and a third across them; lit ones show embers toward the player."""
    end = ("log", [0, 4, 4, 8])

    def bark(w, h):
        return ("log", [0, 0, w, h])

    def glow(u, w, h):
        return ("lit_log", [u, 1, u + w, 1 + h]) if lit else bark(w, h)

    back = box([3.5, 2, 2.5], [12.5, 4.5, 4.9], north=glow(0, 9, 2.4), south=bark(9, 2.5), up=bark(9, 2.4), west=end, east=end)
    fore = box([4, 2, 0.25], [12, 4, 2.25], north=glow(8, 8, 2), south=glow(0, 8, 2), up=bark(8, 2), west=end, east=end)
    cross = box([4.5, 4.4, 1.5], [11.5, 6.4, 3.5], north=glow(4, 7, 2), south=bark(7, 2), up=bark(7, 2), down=glow(0, 7, 2), west=end, east=end)
    cross["rotation"] = {"origin": [8, 5.4, 2.5], "axis": "y", "angle": 22.5}
    return [back, fore, cross]


def flames():
    """Two crossed quads on the logs, flattened to fit the shallow hearth, full bright."""
    out = []
    for angle in (22.5, -22.5):
        quad = box([3, 3.5, 2.5], [13, 11.9, 2.5], north=("fire", [0, 0, 16, 16]), south=("fire", [0, 0, 16, 16]))
        quad["rotation"] = {"origin": [8, 8, 2.5], "axis": "y", "angle": angle}
        quad["shade_direction_override"] = "up"
        quad["light_emission"] = 15
        out.append(quad)
    return out


def block_model(lit):
    own = {"particle": "fireplace_side", "front": "fireplace_front", "side": "fireplace_side",
           "top": "fireplace_top", "soot": "fireplace_soot"}
    textures = {k: f"{NS}:block/{v}" for k, v in own.items()}
    if lit:
        textures.update(log="minecraft:block/campfire_log", lit_log="minecraft:block/campfire_log_lit",
                        bed="minecraft:block/campfire_log_lit", fire="minecraft:block/campfire_fire")
    else:
        textures.update(log=f"{NS}:block/fireplace_ash_log", bed=f"{NS}:block/fireplace_ash_log")
    return {"parent": "minecraft:block/block", "textures": textures,
            "elements": frame() + logs(lit) + (flames() if lit else [])}


def main():
    for tex, draw in (("fireplace_side", side), ("fireplace_top", top), ("fireplace_front", front), ("fireplace_soot", soot), ("fireplace_ash_log", ash_log)):
        path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{tex}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        draw().save(path)
    put(f"data/{NS}/sunrise/block/{NAME}.json", {
        "template": "minecraft:white_glazed_terracotta",
        # Not occluding: the recessed hearth is lit by the light at the block's own position.
        "properties": {"hardness": 3.0, "explosion_resistance": 6.0, "sounds": "minecraft:stone", "occludes": False},
        # Lit while it has fuel (the engine sets it), with a lit campfire's light.
        "state_properties": {"lit": {"type": "boolean"}},
        "default_state": {"lit": "false"},
        "state_light": {"property": "lit", "values": {"true": 15}, "default": 0},
    })
    put(f"assets/{NS}/models/block/{NAME}.json", block_model(True))
    put(f"assets/{NS}/models/block/{NAME}_off.json", block_model(False))
    variants = {}
    for f, q in mb.FACINGS.items():
        for lit, model in (("false", f"{NAME}_off"), ("true", NAME)):
            variants[f"facing={f},lit={lit}"] = {"model": f"{NS}:block/{model}", **({"y": 90 * q} if q else {})}
    put(f"assets/{NS}/blockstates/{NAME}.json", {"variants": variants})
    put(f"assets/{NS}/items/{NAME}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{NAME}"}})
    put(f"data/{NS}/recipe/{NAME}.json", {
        "type": "minecraft:crafting_shaped", "category": "misc",
        "pattern": ["BBB", "BFB", "BIB"],
        "key": {"B": "minecraft:bricks", "F": "minecraft:flint_and_steel", "I": "minecraft:iron_ingot"},
        "result": {"id": f"{NS}:{NAME}", "count": 1},
    })
    put(f"data/{NS}/loot_table/blocks/{NAME}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{NAME}"}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{NAME}",
    })
    ms.merged("data/minecraft/tags/block/mineable/pickaxe.json", "values", [f"{NS}:{NAME}"])
    ms.merged(f"data/{NS}/sunrise/creative_tab/main.json", "items", [f"{NS}:{NAME}"])
    for lang, name in (("en_us", "Fireplace"), ("de_de", "Kamin")):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        text.setdefault(f"block.{NS}.{NAME}", name)
        text.setdefault("message.foundry_settlements.fireplace_fuelled", "Fireplace: %s added." if lang == "en_us" else "Kamin: %s nachgelegt.")
        text.setdefault("message.foundry_settlements.fireplace_full", "The fireplace is full of fuel." if lang == "en_us" else "Der Kamin ist voll.")
        text.setdefault("message.foundry_settlements.fireplace_no_camp", "No colony keeps this fireplace." if lang == "en_us" else "Keine Kolonie unterhält diesen Kamin.")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
