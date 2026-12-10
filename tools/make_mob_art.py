"""MOBS ART1: original material textures and multipart models for the three boss remains."""
import json
import os
import random

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
BONE = (
    "DDDDDDDDDDDDDDDD", "DMMMMMMMMMMMMMMD", "DMMLLLMMMMMLLLMD", "DMMMMMMMMMMMMMMD",
    "DMMLLLMMMMMLLLMD", "DMMMMMMMMMMMMMMD", "DDDDDDDDDDDDDDDD", "DDDDDDDDDDDDDDDD",
    "DMMMMMMMMMMMMMMD", "DMMLLLMMMMMLLLMD", "DMMMMMMMMMMMMMMD", "DMMLLLMMMMMLLLMD",
    "DMMMMMMMMMMMMMMD", "DDDDDDDDDDDDDDDD", "DDDDDDDDDDDDDDDD", "DDDDDDDDDDDDDDDD",
)
SCULK = (
    "DDDDDDDDDDDDDDDD", "DGGGGGGGGGGGGGDD", "DGGMMMMMMGGGGGDD", "DGGGGGGGGGGGGGDD",
    "DGGGKKKKGGGGGGDD", "DGGGKKKKGGGGGGDD", "DGGGGGGGMMMMGGDD", "DGGGGGGGGGGGGGDD",
    "DMMMMGGGGGGGGGDD", "DGGGGGGGGGKKGGDD", "DGGGGGGGGGKKGGDD", "DGGGGGGGGGGGGGDD",
    "DGGGGMMMMGGGGGDD", "DGGGGGGGGGGGGGDD", "DDDDDDDDDDDDDDDD", "DDDDDDDDDDDDDDDD",
)
PALETTE = {
    "D": (96, 88, 75), "M": (160, 151, 132), "L": (190, 182, 163),
    "G": (58, 83, 77), "K": (35, 54, 51),
}


def box(lo, hi, tex):
    faces = {face: {"texture": tex} for face in ("north", "south", "east", "west", "up", "down")}
    return {"from": lo, "to": hi, "faces": faces}


def texture(rows, seed):
    if len(rows) != 16 or any(len(row) != 16 for row in rows):
        raise ValueError("boss material texture must be 16x16")
    rng = random.Random(seed)
    image = Image.new("RGBA", (16, 16))
    px = image.load()
    for y, row in enumerate(rows):
        for x, key in enumerate(row):
            gain = 1.0 + rng.uniform(-0.04, 0.04) if (x // 4 + y // 4) % 2 == 0 else 1.0
            px[x, y] = tuple(round(channel * gain) for channel in PALETTE[key]) + (255,)
    return image


def models():
    bone = "#bone"
    shadow = "#shadow"
    sculk = "#sculk"
    return {
        "dragon": [
            box([3, 1, 3], [13, 9, 13], bone), box([5, 2, 0], [11, 6, 7], bone),
            box([5, 0, 1], [11, 2, 10], bone), box([1, 4, 6], [4, 10, 9], bone),
            box([12, 4, 6], [15, 10, 9], bone), box([0, 9, 6], [2, 13, 8], bone),
            box([14, 9, 6], [16, 13, 8], bone), box([4, 5, 2.6], [6, 7, 3.2], shadow),
            box([10, 5, 2.6], [12, 7, 3.2], shadow), box([7, 3, 0], [9, 4, 0.7], shadow),
        ],
        "wither": [
            box([3, 1, 3], [13, 10, 13], bone), box([1, 3, 5], [5, 8, 10], bone),
            box([11, 3, 5], [15, 8, 10], bone), box([5, 0, 5], [11, 2, 13], bone),
            box([4, 3, 12], [6, 5, 16], bone), box([10, 3, 12], [12, 5, 16], bone),
            box([4, 5, 2.6], [6, 7, 3.2], shadow), box([10, 5, 2.6], [12, 7, 3.2], shadow),
            box([7, 3, 2.6], [9, 5, 3.2], shadow),
        ],
        "warden": [
            box([2, 0, 3], [14, 4, 13], sculk), box([4, 3, 4], [12, 8, 12], sculk),
            box([6, 7, 5], [10, 11, 11], sculk), box([3, 4, 5], [5, 10, 7], sculk),
            box([11, 4, 9], [13, 10, 11], sculk), box([7, 10, 4], [9, 13, 7], sculk),
            box([6, 3, 3], [10, 6, 4], shadow), box([5, 8, 11], [11, 10, 12], shadow),
        ],
    }


def main():
    assets = os.path.join(ROOT, "assets", NS)
    texture(BONE, 388).save(os.path.join(assets, "textures", "block", "boss_bone.png"))
    texture(SCULK, 400).save(os.path.join(assets, "textures", "block", "boss_sculk.png"))
    material_map = {
        "bone": f"{NS}:block/boss_bone",
        "sculk": f"{NS}:block/boss_sculk",
        "shadow": f"{NS}:block/prison_iron",
        "particle": f"{NS}:block/boss_bone",
    }
    for kind, elements in models().items():
        path = os.path.join(assets, "models", "block", f"boss_remains_{kind}.json")
        model = {"parent": "minecraft:block/block", "textures": material_map, "elements": elements}
        with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
            json.dump(model, fh, indent=2)
            fh.write("\n")
    print("Wrote shared bone/sculk materials and multipart remains models.")


if __name__ == "__main__":
    main()
