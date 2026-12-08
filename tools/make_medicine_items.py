"""MED1: procedural 16x16 icons, item models, client item definitions and Sunrise item data
for the three dedicated medicine tiers:
  - herbal_medicine: bound bundle of green healing herbs with a brown twine tie
  - medicine: industrial white-and-red medical kit
  - advanced_medicine: sleek teal-and-gold sealed medkit

Run from the repository root.
"""
import json
import os
import sys

from PIL import Image

ROOT = os.path.join("assets", "foundry_settlements")

HERBAL_SHAPE = [
    "................",
    ".......oo.......",
    "......ollo......",
    ".....ol##lo.....",
    "....ol####so....",
    "...ool####soo...",
    "..oll######sso..",
    "..ol########so..",
    "...ooccccccso...",
    "....occcccco....",
    "....ol####so....",
    "...ol######so...",
    "...ol#####sso...",
    "....osssssso....",
    ".....oooooo.....",
    "................",
]

KIT_SHAPE = [
    "................",
    ".....oooooo.....",
    "....o######o....",
    "..oooooooooooo..",
    ".ol##########so.",
    ".ol###cccc###so.",
    ".ol###cccc###so.",
    ".ol#cccccccc#so.",
    ".ol#cccccccc#so.",
    ".ol###cccc###so.",
    ".ol###cccc###so.",
    ".ol##########so.",
    ".osssssssssssso.",
    "..oooooooooooo..",
    "................",
    "................",
]

ITEMS = {
    "herbal_medicine": {
        "shape": HERBAL_SHAPE,
        "palette": {
            "#": (66, 148, 68),
            "l": (110, 190, 96),
            "s": (42, 102, 46),
            "c": (166, 124, 72),
            "o": (28, 56, 30),
        },
    },
    "medicine": {
        "shape": KIT_SHAPE,
        "palette": {
            "#": (232, 232, 228),
            "l": (250, 250, 248),
            "s": (182, 184, 186),
            "c": (196, 38, 42),
            "o": (62, 66, 72),
        },
    },
    "advanced_medicine": {
        "shape": KIT_SHAPE,
        "palette": {
            "#": (48, 174, 186),
            "l": (122, 226, 232),
            "s": (26, 118, 134),
            "c": (240, 200, 68),
            "o": (18, 56, 68),
        },
    },
}


def draw(shape, palette):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for y, row in enumerate(shape):
        for x, ch in enumerate(row):
            if ch in palette:
                img.putpixel((x, y), palette[ch] + (255,))
    return img


def main():
    for name, spec in ITEMS.items():
        tex = os.path.join(ROOT, "textures", "item", f"{name}.png")
        os.makedirs(os.path.dirname(tex), exist_ok=True)
        draw(spec["shape"], spec["palette"]).save(tex)

        model = os.path.join(ROOT, "models", "item", f"{name}.json")
        os.makedirs(os.path.dirname(model), exist_ok=True)
        with open(model, "w", encoding="utf-8", newline="\n") as f:
            json.dump(
                {"parent": "minecraft:item/generated", "textures": {"layer0": f"foundry_settlements:item/{name}"}},
                f,
                indent=2,
            )
            f.write("\n")

        item = os.path.join(ROOT, "items", f"{name}.json")
        os.makedirs(os.path.dirname(item), exist_ok=True)
        with open(item, "w", encoding="utf-8", newline="\n") as f:
            json.dump(
                {"model": {"type": "minecraft:model", "model": f"foundry_settlements:item/{name}"}},
                f,
                indent=2,
            )
            f.write("\n")

        data = os.path.join("data", "foundry_settlements", "sunrise", "item", f"{name}.json")
        os.makedirs(os.path.dirname(data), exist_ok=True)
        with open(data, "w", encoding="utf-8", newline="\n") as f:
            json.dump({"template": "minecraft:paper", "max_stack_size": 64}, f, indent=2)
            f.write("\n")
    print("wrote", ", ".join(ITEMS))
    return 0


if __name__ == "__main__":
    sys.exit(main())
