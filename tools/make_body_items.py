"""BP2: the two body items' flat sack icons, drawn procedurally (no AI credits, no gore).

colonist_body: a linen shroud-sack tied with a red cord (someone the colony knew);
stranger_body: a grey sack tied with a dark cord.
Writes the texture, the item model and the item definition; run from foundry-settlements/.
"""
import json
import os
import sys

from PIL import Image

ROOT = os.path.join("assets", "foundry_settlements")

SACKS = {
    "colonist_body": {"body": (196, 178, 140), "shade": (164, 144, 108), "light": (222, 208, 176), "cord": (150, 40, 36)},
    "stranger_body": {"body": (138, 138, 142), "shade": (108, 108, 114), "light": (166, 166, 170), "cord": (52, 44, 40)},
}

# 16x16 silhouette rows: '#' sack body, 'o' outline, 'c' cord, '.' empty, 'l' light edge, 's' shade
SHAPE = [
    "................",
    "......oooo......",
    ".....occcco.....",
    "......occo......",
    ".....olllso.....",
    "....oll###so....",
    "...ol#####sso...",
    "..ol#######sso..",
    "..ol########so..",
    "..ol########so..",
    "..ol########so..",
    "..ol#######sso..",
    "..ol#######sso..",
    "...ol#####sso...",
    "....ossssssoo...",
    ".....oooooo.....",
]


def draw(palette):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    outline = tuple(max(0, c - 70) for c in palette["shade"])
    colours = {"#": palette["body"], "l": palette["light"], "s": palette["shade"], "c": palette["cord"], "o": outline}
    for y, row in enumerate(SHAPE):
        for x, ch in enumerate(row):
            if ch in colours:
                img.putpixel((x, y), colours[ch] + (255,))
    return img


def main():
    for name, palette in SACKS.items():
        tex = os.path.join(ROOT, "textures", "item", f"{name}.png")
        os.makedirs(os.path.dirname(tex), exist_ok=True)
        draw(palette).save(tex)
        model = os.path.join(ROOT, "models", "item", f"{name}.json")
        with open(model, "w", encoding="utf-8", newline="\n") as f:
            json.dump({"parent": "minecraft:item/generated", "textures": {"layer0": f"foundry_settlements:item/{name}"}}, f, indent=2)
            f.write("\n")
        item = os.path.join(ROOT, "items", f"{name}.json")
        with open(item, "w", encoding="utf-8", newline="\n") as f:
            json.dump({"model": {"type": "minecraft:model", "model": f"foundry_settlements:item/{name}"}}, f, indent=2)
            f.write("\n")
        data = os.path.join("data", "foundry_settlements", "sunrise", "item", f"{name}.json")
        with open(data, "w", encoding="utf-8", newline="\n") as f:
            json.dump({"template": "minecraft:paper", "max_stack_size": 1}, f, indent=2)
            f.write("\n")
    print("wrote", ", ".join(SACKS))


if __name__ == "__main__":
    sys.exit(main())
