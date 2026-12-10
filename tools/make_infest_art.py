"""INFESTATION IART1: writes the layered hive model from the art spec."""
import json
import os
import random

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"


def box(frm, to, texture, faces=None):
    face_map = {}
    for face in ("north", "south", "east", "west", "up", "down"):
        face_map[face] = {"texture": (faces or {}).get(face, texture)}
    return {"from": frm, "to": to, "faces": face_map}


def main():
    assets = os.path.join(ROOT, "assets", NS)
    wax = Image.new("RGBA", (16, 16))
    px = wax.load()
    grid = (
        "DDDDDDDDDDDDDDDD", "DAAABBAAABBAAABD", "DAABCCBAABCCABD", "DABCCCBABCCCBAD",
        "DBCCCBADBCCCBABD", "DAABBAAABBAAABAD", "DAAABBAAABBAAABD", "DDDDDDDDDDDDDDDD",
        "DDDDDDDDDDDDDDDD", "DAAABBAAABBAAABD", "DAABCCBAABCCABD", "DABCCCBABCCCBAD",
        "DBCCCBADBCCCBABD", "DAABBAAABBAAABAD", "DAAABBAAABBAAABD", "DDDDDDDDDDDDDDDD",
    )
    palette = {"A": (120, 101, 65), "B": (144, 123, 78), "C": (166, 145, 95), "D": (92, 77, 51)}
    rng = random.Random(400)
    for y, row in enumerate(grid):
        for x, key in enumerate(row):
            gain = 1.0 + rng.uniform(-0.04, 0.04)
            px[x, y] = tuple(round(c * gain) for c in palette[key]) + (255,)
    wax.save(os.path.join(assets, "textures", "block", "hive_wax.png"))
    model = {
        "parent": "minecraft:block/block",
        "textures": {
            "particle": f"{NS}:block/hive_wax",
            "wax": f"{NS}:block/hive_wax",
            "crust": f"{NS}:block/prison_wood",
            "web": f"{NS}:block/prisoner_mattress",
            "shadow": f"{NS}:block/prison_iron",
        },
        "elements": [
            box([1, 0, 1], [15, 3, 15], "#crust"),
            box([2, 3, 2], [14, 8, 14], "#wax"),
            box([4, 7, 4], [12, 13, 12], "#wax"),
            box([5, 12, 5], [11, 15, 11], "#wax"),
            box([1, 4, 4], [4, 9, 12], "#wax"),
            box([12, 4, 4], [15, 9, 12], "#wax"),
            box([4, 4, 1], [12, 8, 4], "#wax"),
            box([4, 4, 12], [12, 8, 15], "#wax"),
            box([3, 8, 3], [13, 9, 3.5], "#shadow"),
            box([3, 8, 12.5], [13, 9, 13], "#shadow"),
            box([3, 9, 3], [13, 9.5, 13], "#web"),
            box([3, 5, 3], [3.5, 12, 13], "#web"),
            box([12.5, 5, 3], [13, 12, 13], "#web"),
        ],
    }
    path = os.path.join(ROOT, "assets", NS, "models", "block", "hive.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(model, fh, indent=2)
        fh.write("\n")
    print("Wrote layered insect hive model.")


if __name__ == "__main__":
    main()
