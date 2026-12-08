"""ANIMALS H4: hand-shaded 16x16 textures and block model for animal_bed.

Usage: python tools/make_animal_bed.py
"""
import json
import os
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEX_DIR = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "block")
MODEL_DIR = os.path.join(ROOT, "assets", "foundry_settlements", "models", "block")

PALETTE = {
    # Warm oak wood frame (highlight, light, base, shade, dark, outline)
    "H": (184, 142, 90),
    "L": (160, 120, 72),
    "W": (136, 98, 56),
    "S": (108, 76, 42),
    "D": (80, 54, 30),
    "O": (52, 34, 18),
    # Soft cream/ivory woven wool cushion (bright, light, base, warm shade, crease, deep edge)
    "C": (246, 240, 224),
    "F": (232, 222, 200),
    "M": (214, 200, 174),
    "T": (190, 174, 146),
    "K": (160, 144, 118),
    "E": (128, 112, 88),
}

TEXTURES = {
    # Low wooden bed frame side: top-lit oak rim with corner joints and plank seam.
    "animal_bed_side": """
        OHHHHHHHHHHHHHHO
        OHLLLLLLLLLLLLHO
        OLWWWWLLWWWWWWLO
        OLWWSSWWLLWWWWLO
        OSSSSSSSSSSSSSSO
        ODDDDDDDDDDDDDDO
        OHLLLLLLLLLLLLLO
        OLWWLLWWWWLLWWLO
        OLWWWWWWSSWWWWLO
        OSSSSSSSSSSSSSSO
        ODDDDDDDDDDDDDDO
        OLLLLLLLLLLLLLLO
        OLWWWWLLWWWWWWLO
        OSSSSSSSSSSSSSSO
        ODDDDDDDDDDDDDDO
        OOOOOOOOOOOOOOOO
    """,
    # Quilted cream wool bedding: plush pillowed centre, stitched dimples and shaded rim.
    "animal_bed_cushion": """
        EEEEEEEEEEEEEEEE
        EKKTTTTTTTTTTKKE
        EKTFMMMMMMFFTTKE
        ETFMCCFFCCMMFTTE
        ETFMFCFFFCFMFTTE
        ETMMFFTKFFMMFTTE
        ETMFFMKKMFFMFTTE
        ETMFFCFFCFMMFTTE
        ETMFFMKKMFFMFTTE
        ETMMFFTKFFMMFTTE
        ETFMFCFFFCFMFTTE
        ETFMCCFFCCMMFTTE
        EKTFMMMMMMFFTTKE
        EKTTMMMMMMMMTTKE
        EKKTTTTTTTTTTKKE
        EEEEEEEEEEEEEEEE
    """,
    # Plank underside of the animal bed.
    "animal_bed_bottom": """
        OOOOOOOOOOOOOOOO
        ODDDDDDDDDDDDDDO
        ODSSWWWWWWSSSDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODSSWWSSSSWWSDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODSSWWWWSSSSDDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODSSWWSSSSWWSDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODDDDDDDDDDDDDDO
        OOOOOOOOOOOOOOOO
    """,
}


def write_png(name: str, grid: str) -> None:
    rows = [line.strip() for line in grid.strip().splitlines() if line.strip()]
    assert len(rows) == 16, f"{name}: expected 16 rows, got {len(rows)}"
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for y, row in enumerate(rows):
        assert len(row) == 16, f"{name} row {y}: expected 16 cols, got {len(row)}"
        for x, ch in enumerate(row):
            r, g, b = PALETTE[ch]
            px[x, y] = (r, g, b, 255)
    os.makedirs(TEX_DIR, exist_ok=True)
    img.save(os.path.join(TEX_DIR, f"{name}.png"))


def box(f, t, tex, faces=None):
    all_faces = ("down", "up", "north", "south", "west", "east")
    face_map = {}
    for face in all_faces:
        face_map[face] = {"texture": faces[face] if faces and face in faces else tex}
    return {"from": f, "to": t, "faces": face_map}


def write_model() -> None:
    model = {
        "parent": "minecraft:block/block",
        "textures": {
            "particle": "foundry_settlements:block/animal_bed_cushion",
            "side": "foundry_settlements:block/animal_bed_side",
            "cushion": "foundry_settlements:block/animal_bed_cushion",
            "bottom": "foundry_settlements:block/animal_bed_bottom",
        },
        "elements": [
            # Solid wooden base board
            box([0, 0, 0], [16, 1.5, 16], "#side", {"down": "#bottom", "up": "#bottom"}),
            # Raised wooden side rails (leaving front/south edge slightly lower for stepping in)
            box([0, 1.5, 0], [16, 5, 2], "#side"),
            box([0, 1.5, 14], [16, 3.5, 16], "#side"),
            box([0, 1.5, 2], [2, 5, 14], "#side"),
            box([14, 1.5, 2], [16, 5, 14], "#side"),
            # Plush wool cushion nestled inside the wooden frame
            box([2, 1.5, 2], [14, 4.5, 14], "#cushion", {"down": "#bottom"}),
        ],
    }
    os.makedirs(MODEL_DIR, exist_ok=True)
    with open(os.path.join(MODEL_DIR, "animal_bed.json"), "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(model, fh, indent=2)
        fh.write("\n")


def main() -> None:
    for name, grid in TEXTURES.items():
        write_png(name, grid)
    write_model()
    print("Wrote animal_bed textures and model.")


if __name__ == "__main__":
    main()
