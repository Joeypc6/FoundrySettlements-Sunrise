"""Generates the EV24 siege camp template; offsets mirror `core/siege_camp.rs`."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nbt  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "data", "foundry_settlements", "structure", "faction_pieces", "camps", "siege_camp.nbt")
SIZE = [13, 6, 13]


def main():
    cells = {}
    last = SIZE[0] - 1
    log = ("minecraft:spruce_log", {"axis": "y"})
    for i in range(SIZE[0]):
        for x, z in ((i, 0), (i, last), (0, i), (last, i)):
            if z == last and 5 <= x <= 7:
                continue
            for y in range(3):
                cells[(x, y, z)] = (log, None)
    for cx in (0, last - 2):
        for cz in (0, last - 2):
            for x in range(cx, cx + 3):
                for z in range(cz, cz + 3):
                    cells[(x, 3, z)] = (("minecraft:spruce_planks", None), None)
                    if x in (0, last) or z in (0, last):
                        cells[(x, 4, z)] = (("minecraft:spruce_slab", {"type": "bottom"}), None)
            for x, z in ((cx, cz), (cx + 2, cz), (cx, cz + 2), (cx + 2, cz + 2)):
                for y in range(3):
                    cells[(x, y, z)] = (log, None)
    for x in (5, 7):
        for z in (5, 7):
            barrel = ("minecraft:barrel", {"facing": "up"})
            cells[(x, 0, z)] = (barrel, {"id": "minecraft:barrel", "LootTable": "minecraft:chests/pillager_outpost"})

    palette, blocks = [], []
    for pos, ((name, props), tag) in sorted(cells.items()):
        entry = {"id": name, "properties": props} if props else {"id": name}
        if entry not in palette:
            palette.append(entry)
        block = {"pos": list(pos), "state": palette.index(entry)}
        if tag:
            block["nbt"] = tag
        blocks.append(block)
    nbt.write(OUT, {"size": SIZE, "entities": [], "blocks": blocks, "palette": palette, "DataVersion": 5023})


if __name__ == "__main__":
    main()
