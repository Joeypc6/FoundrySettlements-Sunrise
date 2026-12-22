"""Generate the dormant field fortress templates, one per permanent-enemy faction.

Usage: python tools/make_fortresses.py
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nbt  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_DIR = os.path.join(ROOT, "data", "foundry_settlements", "structure", "fortress")
DATA_VERSION = 5023

# Part blocks must match `PARTS` in src/core/fortress.rs; no style may use them as decoration.
TURRET, CORE, SPAWNER_SLOT = "minecraft:dispenser", "minecraft:lodestone", "minecraft:crying_obsidian"

# style: (floor, wall, pillar, trim)
STYLES = {
    "pirates": ("spruce_planks", "dark_oak_planks", "dark_oak_log", "spruce_fence"),
    "barbarians": ("coarse_dirt", "spruce_log", "stripped_spruce_log", "spruce_fence"),
    "desert_raiders": ("smooth_sandstone", "sandstone", "chiseled_sandstone", "sandstone_wall"),
    "norsemen": ("cobblestone", "stone_bricks", "stripped_oak_log", "cobblestone_wall"),
    "illagers": ("cobbled_deepslate", "deepslate_bricks", "dark_oak_log", "dark_oak_fence"),
}

SIZE, HEIGHT = 13, 7
LAST = SIZE - 1
MID = SIZE // 2


def build(floor, wall, pillar, trim):
    floor, wall, pillar, trim = (f"minecraft:{b}" for b in (floor, wall, pillar, trim))
    cells = {(x, 0, z): floor for x in range(SIZE) for z in range(SIZE)}
    # Curtain wall with crenels and a three-wide gate on the south side.
    for i in range(SIZE):
        for x, z in ((i, 0), (i, LAST), (0, i), (LAST, i)):
            if z == LAST and abs(x - MID) <= 1:
                continue
            for y in (1, 2, 3):
                cells[(x, y, z)] = wall
            if i % 2 == 0:
                cells[(x, 4, z)] = trim
    # Corner towers, each topped with a turret.
    for cx in (1, LAST - 1):
        for cz in (1, LAST - 1):
            for y in range(1, 5):
                cells[(cx, y, cz)] = pillar
            facing = "north" if cz < MID else "south"
            cells[(cx, 5, cz)] = f"{TURRET}[facing={facing}]"
    # Power core on a plinth in the middle, under a canopy.
    for x in (MID - 2, MID + 2):
        for z in (MID - 2, MID + 2):
            for y in (1, 2, 3):
                cells[(x, y, z)] = pillar
    for x in range(MID - 2, MID + 3):
        for z in range(MID - 2, MID + 3):
            cells[(x, 4, z)] = wall
    cells[(MID, 1, MID)] = pillar
    cells[(MID, 2, MID)] = CORE
    # Dormant spawner housings along the side walls.
    for x in (2, LAST - 2):
        cells[(x, 1, MID)] = SPAWNER_SLOT
    return cells


def entry(spec):
    name, _, rest = spec.partition("[")
    if not rest:
        return {"id": name}
    return {"id": name, "properties": dict(p.split("=") for p in rest.rstrip("]").split(","))}


def main():
    os.makedirs(OUT_DIR, exist_ok=True)
    for style, blocks in STYLES.items():
        cells = build(*blocks)
        palette = sorted(set(cells.values()))
        nbt.write(
            os.path.join(OUT_DIR, f"{style}.nbt"),
            {
                "size": [SIZE, HEIGHT, SIZE],
                "entities": [],
                "blocks": [{"pos": list(p), "state": palette.index(s)} for p, s in sorted(cells.items())],
                "palette": [entry(s) for s in palette],
                "DataVersion": DATA_VERSION,
            },
        )
        print(style, len(cells))


if __name__ == "__main__":
    main()
