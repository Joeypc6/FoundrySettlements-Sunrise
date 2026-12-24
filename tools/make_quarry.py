"""#688: the three quarries.

Small and medium are MineColonies' `simplequarry1` and `mediumquarry1` blueprints (GPL-3.0, ldtteam) in every
style that has them; MineColonies ships no large quarry, so it is drawn here: a fenced, torch-lit ground with a
shelter for the hut block and its chest. MineColonies' medieval oak has no quarry, so the fallback style takes
the `original` ones. The hut blocks are MineColonies' quarry blocks (their recipes too; the large one's is the
recipe MineColonies keeps commented out, and the build tool is a gold ingot here, as for the other huts).

Run after tools/import_blueprints.py rewrote the output folder:
    SUNRISE_RESOURCES=<26.3 resources> python tools/make_quarry.py MINECOLONIES_SRC
It writes no lang files: the three block names are `block.foundry_settlements.hut_<id>`.
"""

import base64
import collections
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
if len(sys.argv) < 2:
    sys.exit(__doc__)
SRC = sys.argv[1]

import blueprint_cells  # noqa: E402
import import_blueprints as imp  # noqa: E402

ROOT = os.path.dirname(HERE)
NS = "foundry_settlements"
MC = os.path.join(SRC, "src/main/resources/assets/minecolonies")
FALLBACK = imp.FALLBACK_STYLE
STAND_IN = "original"
# Foundry building id -> MineColonies' quarry, where it has a blueprint.
IMPORTED = {"quarry": "simplequarry", "mediumquarry": "mediumquarry"}
# Foundry building id -> (MineColonies block, pickaxe, frame) for the hut block and its recipe.
BLOCKS = {
    "quarry": ("simplequarry", "minecraft:iron_pickaxe", "#minecraft:planks"),
    "mediumquarry": ("mediumquarry", "minecraft:diamond_pickaxe", "#minecraft:planks"),
    "largequarry": ("largequarry", "minecraft:netherite_pickaxe", "#minecraft:planks"),
}


def write(path, text):
    # The repo keeps its data files with CRLF.
    path = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\r\n") as f:
        f.write(text)


def put(path, value):
    write(path, json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return json.load(f)


def blueprint_path(style, name):
    return f"data/{NS}/foundry_blueprints/{style}/{name}.json"


def large(hut_props):
    """A 40x40 pit in a fence with torches, open towards the shelter that holds the hut block and its chest."""
    west, east, back, front = -21, 20, -43, -2
    parts = {(0, 0, 0): (f"{NS}:hut_largequarry", hut_props), (2, 0, 1): ("minecraft:chest", {"facing": "north"}),
             (-2, 0, 1): ("minecraft:chest", {"facing": "north"})}
    for x in range(-3, 4):
        for z in range(-1, 4):
            parts[(x, -1, z)] = ("minecraft:cobblestone", {})
            parts[(x, 2, z)] = ("minecraft:oak_slab", {"type": "bottom"})
    for x in (-3, 3):
        for z in (-1, 3):
            for y in (0, 1):
                parts[(x, y, z)] = ("minecraft:oak_fence", {})
    ring = [(x, z) for x in range(west, east + 1) for z in (back, front) if not (z == front and -1 <= x <= 1)]
    ring += [(x, z) for x in (west, east) for z in range(back + 1, front)]
    for x, z in ring:
        parts[(x, 0, z)] = ("minecraft:oak_fence", {})
        if (x + z) % 5 == 0:
            parts[(x, 1, z)] = ("minecraft:torch", {})

    lo, hi = (west, -1, back), (east, 2, 3)
    size = [hi[i] - lo[i] + 1 for i in range(3)]
    anchor = [-lo[0], -lo[1], -lo[2]]
    fenced = set(ring)
    kinds = []
    for y in range(lo[1], hi[1] + 1):
        for z in range(lo[2], hi[2] + 1):
            for x in range(lo[0], hi[0] + 1):
                if y == -1:
                    kinds.append(blueprint_cells.FILL if (x, z) in fenced else blueprint_cells.KEEP)
                else:
                    kinds.append(blueprint_cells.AIR)

    palette, index, early, later = [], {}, [], []
    # Build order: solid blocks bottom-up, then what hangs on others.
    for (x, y, z), (block, props) in sorted(parts.items(), key=lambda p: (p[0][1], p[0][2], p[0][0])):
        item = imp.item_of(block, props)
        key = (block, json.dumps(props, sort_keys=True), item)
        if key not in index:
            index[key] = len(palette)
            palette.append([block, props, item])
        (later if imp.late(block) else early).append((x - lo[0], y - lo[1], z - lo[2], index[key]))
    raw = bytearray()
    for x, y, z, i in early + later:
        raw += bytes([x, y, z]) + i.to_bytes(2, "little")
    return {"size": size, "anchor": anchor, "palette": palette, "parts": base64.b64encode(bytes(raw)).decode(),
            "cells": blueprint_cells.encode(kinds)}


def blueprints():
    styles_path = f"data/{NS}/foundry_blueprints/styles.json"
    doc = read(styles_path)
    stats = collections.Counter()
    written = {}

    def save(style, building, bp):
        write(blueprint_path(style, f"{building}1"), json.dumps(bp, separators=(",", ":")))
        doc["styles"][style][building] = [1]
        written[(style, building)] = bp

    for style in sorted(doc["styles"]):
        for building, hut in IMPORTED.items():
            source = os.path.join(imp.BLUEPRINTS, style, "infrastructure", "mineshafts", f"{hut}1.blueprint")
            if not os.path.exists(source):
                continue
            # MineColonies' sandstone medium quarry is an empty 1x1x1 file.
            if imp.read_blueprint(source)[1] == (1, 1, 1):
                print(f"empty source: {style}/{hut}1")
                continue
            save(style, building, imp.convert_blueprint(source, stats, building))
    for building in IMPORTED:
        save(FALLBACK, building, written[(STAND_IN, building)])
    medium = written[(STAND_IN, "mediumquarry")]
    hut_props = next(p[1] for p in medium["palette"] if p[0] == f"{NS}:hut_mediumquarry")
    save(FALLBACK, "largequarry", large(hut_props))
    write(styles_path, json.dumps(doc, indent=1))
    print(f"{len(written)} quarry blueprints")
    for k, v in stats.most_common(20):
        print(v, k)


def hut_blocks():
    model = os.path.join(MC, "models/block/digsite.json")
    with open(model, encoding="utf-8") as f:
        digsite = json.load(f)
    put(f"assets/{NS}/models/block/quarry_digsite.json", digsite)
    elements = digsite["elements"]
    lo = [min(e["from"][k] for e in elements) / 16 for k in range(3)]
    hi = [max(e["to"][k] for e in elements) / 16 for k in range(3)]
    box = [max(0.0, v) for v in lo] + [min(1.0, v) for v in hi]
    opposite = {"north": "south", "south": "north", "east": "west", "west": "east"}
    for building, (mine, pickaxe, frame) in BLOCKS.items():
        name = f"hut_{building}"
        with open(os.path.join(MC, "models/block", f"{mine}.json"), encoding="utf-8") as f:
            own = json.load(f)
        own["parent"] = f"{NS}:block/quarry_digsite"
        put(f"assets/{NS}/models/block/{name}.json", own)
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
        with open(os.path.join(MC, "blockstates", f"{mine}.json"), encoding="utf-8") as f:
            variants = json.load(f)["variants"]
        states, turn = {}, {}
        for facing in ("north", "east", "south", "west"):
            v = dict(variants[f"facing={opposite[facing]}"])
            v["model"] = f"{NS}:block/{name}"
            states[f"facing={facing}"] = v
            turn[facing] = v.get("y", 0) // 90
        put(f"assets/{NS}/blockstates/{name}.json", {"variants": states})
        put(f"data/{NS}/sunrise/block/{name}.json", {
            "template": "minecraft:white_glazed_terracotta",
            "properties": {"hardness": 10.0, "explosion_resistance": 1200.0, "sounds": "minecraft:oak_planks",
                           "ignited_by_lava": False, "occludes": False},
            "shapes": {"properties": ["facing"], "values": {f: [rotate_box(box, q)] for f, q in turn.items()}},
        })
        put(f"data/{NS}/recipe/{name}.json", {
            "type": "minecraft:crafting_shaped", "category": "misc", "pattern": ["XTX", "XDX", "XBX"],
            "key": {"B": "minecraft:barrel", "D": pickaxe, "T": "minecraft:gold_ingot", "X": frame},
            "result": {"id": f"{NS}:{name}", "count": 1},
        })
        put(f"data/{NS}/loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                       "condition": {"type": "minecraft:survives_explosion"}}],
            "random_sequence": f"{NS}:blocks/{name}",
        })
    names = [f"{NS}:hut_{b}" for b in BLOCKS]
    for path, key in (("data/minecraft/tags/block/mineable/axe.json", "values"), (f"data/{NS}/sunrise/creative_tab/main.json", "items")):
        doc = read(path)
        values = [v for v in doc[key] if v not in names]
        at = values.index(f"{NS}:hut_netherworker") + 1
        doc[key] = values[:at] + names + values[at:]
        put(path, doc)


def rotate_box(box, quarter):
    """A [x0,y0,z0,x1,y1,z1] box (0-1) turned `quarter` quarter turns clockwise seen from above."""
    x0, y0, z0, x1, y1, z1 = box
    for _ in range(quarter % 4):
        x0, z0, x1, z1 = 1 - z1, x0, 1 - z0, x1
    return [round(v, 4) for v in (x0, y0, z0, x1, y1, z1)]


if __name__ == "__main__":
    blueprints()
    hut_blocks()
