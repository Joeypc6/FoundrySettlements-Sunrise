"""ANIMALS N1: multipart feeder models using the prisoner's cot wood, iron and hemp textures."""
import json
import os
import random

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
PALETTE = {
    "A": (143, 130, 103),
    "B": (163, 150, 121),
    "C": (183, 171, 142),
    "D": (126, 115, 92),
}
HAY = (
    "AABBAABBAABBAABB", "ABBBABBBABBBABBB", "BBCCBBCCBBCCBBCC", "BCCC BCCC BCCC BCCC".replace(" ", ""),
    "AABBAABBAABBAABB", "BBABBBABBBABBBAB", "CCBBCCBBCCBBCCBB", "CCCB CCCB CCCB CCCB".replace(" ", ""),
    "AABBAABBAABBAABB", "ABBBABBBABBBABBB", "BBCCBBCCBBCCBBCC", "BCCC BCCC BCCC BCCC".replace(" ", ""),
    "AABBAABBAABBAABB", "BBABBBABBBABBBAB", "CCBBCCBBCCBBCCBB", "CCCB CCCB CCCB CCCB".replace(" ", ""),
)
MATERIALS = {
    "wood": f"{NS}:block/prison_wood",
    "iron": f"{NS}:block/prison_iron",
    "hemp": f"{NS}:block/prisoner_mattress",
    "hay": f"{NS}:block/feeding_hay",
}


def box(lo, hi, tex, face_tex=None):
    faces = {face: {"texture": (face_tex or {}).get(face, tex)} for face in ("north", "south", "east", "west", "up", "down")}
    return {"from": list(lo), "to": list(hi), "faces": faces}


def draw_hay():
    if len(HAY) != 16 or any(len(row) != 16 for row in HAY):
        raise ValueError("feeding_hay must be a 16x16 grid")
    rng = random.Random(601)
    image = Image.new("RGBA", (16, 16))
    px = image.load()
    for y, row in enumerate(HAY):
        for x, key in enumerate(row):
            tone = 1.0 + rng.uniform(-0.05, 0.05)
            px[x, y] = tuple(round(channel * tone) for channel in PALETTE[key]) + (255,)
    return image


def trough_model():
    parts = []
    for x in (1, 13):
        for z in (2, 12):
            parts.append(box((x, 0, z), (x + 2, 4, z + 2), "#wood"))
    parts.append(box((2, 3, 3), (14, 4, 13), "#wood", {"up": "#hemp"}))
    parts.extend([
        box((2, 4, 2), (14, 8, 3), "#wood"),
        box((2, 4, 13), (14, 8, 14), "#wood"),
        box((1, 4, 3), (2, 8, 13), "#wood"),
        box((14, 4, 3), (15, 8, 13), "#wood"),
        box((3, 4.1, 3.5), (13, 6.5, 12.5), "#hay"),
        box((2, 7.2, 2), (14, 8, 2.6), "#iron"),
        box((2, 7.2, 13.4), (14, 8, 14), "#iron"),
        box((1, 7.2, 3), (1.6, 8, 13), "#iron"),
        box((14.4, 7.2, 3), (15, 8, 13), "#iron"),
    ])
    return {"parent": "minecraft:block/block", "textures": {"particle": MATERIALS["wood"], "wood": MATERIALS["wood"], "iron": MATERIALS["iron"], "hemp": MATERIALS["hemp"], "hay": MATERIALS["hay"]}, "elements": parts}


def spot_model():
    parts = [
        box((2, 0, 3), (14, 1, 4), "#wood"),
        box((2, 0, 12), (14, 1, 13), "#wood"),
        box((1, 1, 2), (15, 3, 14), "#hemp", {"up": "#hay"}),
    ]
    for x in (1, 13):
        for z in (2, 12):
            parts.append(box((x, 0, z), (x + 2, 3.5, z + 2), "#wood"))
            parts.append(box((x + 0.4, 2.8, z + 0.4), (x + 1.6, 3.1, z + 1.6), "#iron"))
    return {"parent": "minecraft:block/block", "textures": {"particle": MATERIALS["hay"], "wood": MATERIALS["wood"], "iron": MATERIALS["iron"], "hemp": MATERIALS["hemp"], "hay": MATERIALS["hay"]}, "elements": parts}


def main():
    assets = os.path.join(ROOT, "assets", NS)
    Image.open(os.path.join(assets, "textures", "block", "prison_wood.png")).verify()
    Image.open(os.path.join(assets, "textures", "block", "prison_iron.png")).verify()
    Image.open(os.path.join(assets, "textures", "block", "prisoner_mattress.png")).verify()
    draw_hay().save(os.path.join(assets, "textures", "block", "feeding_hay.png"))
    models = {"feed_trough": trough_model(), "feeding_spot": spot_model()}
    for name, data in models.items():
        path = os.path.join(assets, "models", "block", f"{name}.json")
        with open(path, "w", encoding="utf-8", newline="\r\n") as f:
            json.dump(data, f, indent=2)
            f.write("\n")
    print("Wrote multipart trough and feeding spot models with cot-family materials.")


if __name__ == "__main__":
    main()
