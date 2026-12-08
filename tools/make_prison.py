"""Writes the prison (RC1), Foundry's own building (MineColonies has none) in MineColonies' medieval oak
look: a cobblestone base, oak log corners, timber-frame walls and an oak-stair gable roof.

Each level is a guard room at the front and a row of cells behind a wall of iron bars:
- the warden's desk (`foundry_settlements:hut_warden`, the hut block, at the anchor) faces the entrance,
  the warden's chair behind it;
- a guard post in a front corner: a chair looking at the cells, a barrel and a chest;
- each cell: a prisoner's cot against the back wall, a food trough, an iron door in the bars and a
  barred window; one prisoner per cot (src/core/prison.rs reads the cells back).

Levels: 1 = two cells, 2 = three cells and the guard post, 3 = four larger cells, a stone brick base,
glass windows in the guard room and a second guard chair.

Output: `data/foundry_settlements/foundry_blueprints/medievaloak/prison<level>.json` (the format in
tools/import_blueprints.py's docstring) and the `prison` entry of `styles.json`. Other styles use
medievaloak's (src/engine/buildings.rs falls back to it). tools/import_blueprints.py rewrites the
folder: run this after it.

Usage: python tools/make_prison.py
"""

import base64
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import blueprint_cells  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "data", "foundry_settlements", "foundry_blueprints")
STYLE = "medievaloak"
NS = "foundry_settlements"

# Blocks the builder puts in after the walls (they hang on others), as import_blueprints.py's LATE.
LATE = ("door", "lantern", "torch", "chair", "cot", "trough", "carpet")


class Plan:
    def __init__(self):
        self.blocks = {}

    def put(self, x, y, z, block, props=None, item=None):
        self.blocks[(x, y, z)] = (block, props or {}, item or block)

    def fill(self, x0, y0, z0, x1, y1, z1, block, props=None):
        for x in range(min(x0, x1), max(x0, x1) + 1):
            for y in range(min(y0, y1), max(y0, y1) + 1):
                for z in range(min(z0, z1), max(z0, z1) + 1):
                    self.put(x, y, z, block, props)

    def write(self, anchor, path):
        xs, ys, zs = zip(*self.blocks)
        lo = (min(xs), min(ys), min(zs))
        size = [max(xs) - lo[0] + 1, max(ys) - lo[1] + 1, max(zs) - lo[2] + 1]
        palette, index, early, later = [], {}, [], []
        for (x, y, z), (block, props, item) in sorted(self.blocks.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
            key = (block, json.dumps(props, sort_keys=True), item)
            if key not in index:
                index[key] = len(palette)
                palette.append([block, props, item])
            entry = (x - lo[0], y - lo[1], z - lo[2], index[key])
            late = block != f"{NS}:hut_warden" and any(k in block.split(":")[1] for k in LATE)
            (later if late else early).append(entry)
        raw = bytearray()
        for x, y, z, i in early + later:
            raw += bytes([x, y, z]) + i.to_bytes(2, "little")
        a = [anchor[0] - lo[0], anchor[1] - lo[1], anchor[2] - lo[2]]
        out = {"size": size, "anchor": a, "palette": palette, "parts": base64.b64encode(bytes(raw)).decode()}
        out["cells"] = blueprint_cells.encode([blueprint_cells.AIR if y >= a[1] and (x + lo[0], y + lo[1], z + lo[2]) not in self.blocks else blueprint_cells.KEEP
                                               for y in range(size[1]) for z in range(size[2]) for x in range(size[0])])
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(out, separators=(",", ":")))
        return len(self.blocks)


def bars(east_west):
    return {"east": str(east_west).lower(), "west": str(east_west).lower(),
            "north": str(not east_west).lower(), "south": str(not east_west).lower()}


def stairs(facing):
    return {"facing": facing, "half": "bottom", "shape": "straight"}


LEVELS = {
    1: {"cells": 2, "depth": 3, "base": "minecraft:cobblestone", "post": False, "glass": False},
    2: {"cells": 3, "depth": 3, "base": "minecraft:cobblestone", "post": True, "glass": False},
    3: {"cells": 4, "depth": 4, "base": "minecraft:stone_bricks", "post": True, "glass": True},
}


def prison(level):
    """The level's plan and its anchor (the warden's desk). x runs along the front, z from the back
    wall (0) to the entrance wall; the floor is y 0."""
    lv = LEVELS[level]
    n, cd = lv["cells"], lv["depth"]
    width = n * 4 + 1  # three-wide cells, one-block walls between and round them
    bars_z = cd + 1  # the wall of bars between the cells and the guard room
    front = cd + 5  # the entrance wall (a three-deep guard room)
    mid = width // 2
    p = Plan()
    # Floor: cobblestone in the cells, oak planks in the guard room.
    p.fill(0, 0, 0, width - 1, 0, front, "minecraft:cobblestone")
    p.fill(1, 0, bars_z + 1, width - 2, 0, front - 1, "minecraft:oak_planks")
    # Outer walls: a stone base, timber frame above, oak log corners, then an oak plank ceiling.
    for x in range(width):
        for z in range(front + 1):
            if x in (0, width - 1) or z in (0, front):
                p.put(x, 1, z, lv["base"])
                p.fill(x, 2, z, x, 3, z, f"{NS}:timber_frame")
    for x in (0, width - 1):
        for z in (0, front):
            p.fill(x, 1, z, x, 4, z, "minecraft:oak_log", {"axis": "y"})
    for x in range(1, width - 1):
        p.put(x, 4, 0, "minecraft:oak_log", {"axis": "x"})
        p.put(x, 4, front, "minecraft:oak_log", {"axis": "x"})
    for z in range(1, front):
        p.put(0, 4, z, "minecraft:oak_log", {"axis": "z"})
        p.put(width - 1, 4, z, "minecraft:oak_log", {"axis": "z"})
    p.fill(1, 4, 1, width - 2, 4, front - 1, "minecraft:oak_planks")
    # The cells: stone walls between them, bars in front, an iron door in each, a barred window at the
    # back, a cot against the back wall and a trough beside it, a lantern under the ceiling.
    for k in range(n):
        x0 = 1 + k * 4  # the cell is x0..x0+2
        if k:
            p.fill(x0 - 1, 1, 1, x0 - 1, 3, cd, lv["base"])
            p.fill(x0 - 1, 1, bars_z, x0 - 1, 3, bars_z, "minecraft:oak_log", {"axis": "y"})
        door = x0 + 1 if x0 + 1 != mid else x0  # never behind the warden's chair
        for x in range(x0, x0 + 3):
            if x == door:
                p.put(x, 1, bars_z, "minecraft:iron_door", {"facing": "south", "half": "lower", "hinge": "left", "open": "false", "powered": "false"})
            else:
                p.fill(x, 1, bars_z, x, 2, bars_z, "minecraft:iron_bars", bars(True))
            p.put(x, 3, bars_z, "minecraft:oak_planks")
        p.put(x0 + 1, 2, 0, "minecraft:iron_bars", bars(True))
        p.put(x0, 1, 2, f"{NS}:prisoner_cot", {"facing": "north", "part": "foot"})  # foot extends into cell, head at z=1 against back wall
        p.put(x0 + 2, 1, 1, f"{NS}:food_trough", {"facing": "east"})
        p.put(x0 + 1, 3, cd if cd > 3 else 2, "minecraft:lantern", {"hanging": "true"})
        if cd > 3:
            p.put(x0 + 2, 1, cd, f"{NS}:chair", {"facing": "west"})  # larger cells: a stool to sit on
    for x in (0, width - 1):
        p.fill(x, 1, bars_z, x, 3, bars_z, "minecraft:oak_log", {"axis": "y"})
    # The guard room: the entrance, the warden's desk facing it with the warden's chair behind, lanterns.
    p.put(mid, 1, front, "minecraft:oak_door", {"facing": "north", "half": "lower", "hinge": "left", "open": "false", "powered": "false"})
    p.blocks.pop((mid, 2, front), None)  # the door's upper half
    desk = (mid, 1, front - 2)
    p.put(*desk, f"{NS}:hut_warden", {"facing": "south"})
    p.put(mid, 1, front - 3, f"{NS}:chair", {"facing": "south"})
    for x in (2, width - 3):
        p.put(x, 3, front - 2, "minecraft:lantern", {"hanging": "true"})
    window = "minecraft:glass_pane" if lv["glass"] else "minecraft:oak_trapdoor"
    for x in (2, width - 3):
        if lv["glass"]:
            p.put(x, 2, front, window, bars(True))
        else:
            p.put(x, 2, front, window, {"facing": "south", "half": "top", "open": "true", "powered": "false"})
    # The guard post: a chair looking at the cells, a barrel of arms and a chest for the keys and food.
    if lv["post"]:
        gx = width - 2
        p.put(gx, 1, front - 1, "minecraft:barrel", {"facing": "up", "open": "false"})
        p.put(gx - 1, 1, front - 1, "minecraft:chest", {"facing": "north", "type": "single"})
        p.put(gx, 1, bars_z + 1, f"{NS}:chair", {"facing": "north"})
        if level >= 3:
            p.put(1, 1, bars_z + 1, f"{NS}:chair", {"facing": "north"})
            p.put(1, 1, front - 1, "minecraft:barrel", {"facing": "up", "open": "false"})
    # The roof: an oak-stair gable over the ceiling, its ridge along x, one block of overhang all round,
    # the gable ends in timber frame.
    for k in range(front // 2 + 2):
        y = 5 + k
        zn, zs = -1 + k, front + 1 - k
        if zn > zs:
            break
        if zn == zs:
            p.fill(-1, y, zn, width, y, zn, "minecraft:oak_slab", {"type": "bottom"})
            break
        p.fill(-1, y, zn, width, y, zn, "minecraft:oak_stairs", stairs("south"))
        p.fill(-1, y, zs, width, y, zs, "minecraft:oak_stairs", stairs("north"))
        for x in (0, width - 1):
            if zs - zn > 1:
                p.fill(x, y, zn + 1, x, y, zs - 1, f"{NS}:timber_frame")
    return p, desk


def main():
    with open(os.path.join(OUT, "styles.json"), encoding="utf-8") as f:
        styles = json.load(f)
    for level in LEVELS:
        plan, desk = prison(level)
        n = plan.write(desk, os.path.join(OUT, STYLE, f"prison{level}.json"))
        print(f"prison{level}: {n} blocks")
    styles["styles"][STYLE]["prison"] = list(LEVELS)
    with open(os.path.join(OUT, "styles.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(styles, f, indent=1)


if __name__ == "__main__":
    main()
