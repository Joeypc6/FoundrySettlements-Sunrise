"""Write the block, blockstate, item and loot data for the double bedroll and the royal bed from their models."""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
FACINGS = (("north", 0), ("east", 90), ("south", 180), ("west", 270))


def read(path):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def write(path, data):
    target = ROOT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(data, indent=2), encoding="utf-8", newline="\n")


def shapes(name, side):
    values = {}
    for facing, angle in FACINGS:
        for part in ("head", "foot"):
            boxes = []
            for element in read(f"assets/{NS}/models/block/{name}_{side}{part}.json")["elements"]:
                x, y, z = element["from"]
                xx, yy, zz = element["to"]
                for _ in range(angle // 90):
                    x, z, xx, zz = 16 - zz, x, 16 - z, xx
                boxes.append([v / 16 for v in (x, y, z, xx, yy, zz)])
            values[f"{facing},{part}"] = boxes
    return values


def main():
    for name in sys.argv[1:] or ("double_bedroll", "royal_bed"):
        for side in ("left", "right"):
            block = read(f"data/{NS}/sunrise/block/double_bed_{side}.json")
            block["shapes"]["values"] = shapes(name, side)
            write(f"data/{NS}/sunrise/block/{name}_{side}.json", block)
            states = read(f"assets/{NS}/blockstates/double_bed_{side}.json")
            write(f"assets/{NS}/blockstates/{name}_{side}.json", json.loads(json.dumps(states).replace("double_bed_", name + "_")))
            write(f"data/{NS}/loot_table/blocks/{name}_{side}.json", {"type": "minecraft:block", "pools": [], "random_sequence": f"{NS}:blocks/{name}_{side}"})
        write(f"data/{NS}/sunrise/item/{name}.json", {"template": "minecraft:paper", "max_stack_size": 16, "block": f"{NS}:{name}_left"})
        write(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{name}"}})


main()
