"""Draw the original 16x16 Deconstruct tile and an optional paper comparison."""
import argparse
from pathlib import Path

from PIL import Image, ImageDraw


ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "assets/foundry_settlements/textures/gui/build_deconstruct.png"
IRON_EDGE = "#384048"
IRON_TOP = "#b4bdbe"
IRON = "#879293"
IRON_SHADE = "#626f71"
WOOD_EDGE = "#5a3a27"
WOOD = "#ab7347"
WOOD_LIGHT = "#cf9a61"
BRICK_EDGE = "#565450"
MORTAR = "#6a6963"
BRICK_TOP = "#aaaca5"
BRICK = "#84857d"


def tile(variant):
    icon = Image.new("RGBA", (16, 16))
    draw = ImageDraw.Draw(icon)

    # The brick block keeps a square outline and a straight top.
    draw.rectangle((1, 10, 7, 15), fill=BRICK, outline=BRICK_EDGE)
    draw.line((2, 11, 6, 11), fill=BRICK_TOP)
    draw.line((2, 13, 6, 13), fill=MORTAR)
    draw.point((3, 14), fill=MORTAR)
    draw.line([(4, 10), (4, 11), (5, 12), (4, 13), (5, 14)], fill=BRICK_EDGE)
    draw.point((0, 9), fill=BRICK_EDGE)
    draw.point((1, 8), fill=BRICK_TOP)
    draw.point((7, 8), fill=BRICK_TOP)
    draw.point((8, 9), fill=BRICK_EDGE)

    # Long diagonal shaft sits behind the boxed, blunt striking head.
    draw.polygon([(6, 4), (8, 4), (15, 12), (15, 14), (13, 15), (6, 7)], fill=WOOD, outline=WOOD_EDGE)
    draw.line([(8, 6), (14, 12), (14, 13)], fill=WOOD_LIGHT)
    if variant == "square":
        draw.rectangle((1, 2, 8, 7), fill=IRON, outline=IRON_EDGE)
        draw.line((2, 3, 7, 3), fill=IRON_TOP)
        draw.line((2, 4, 2, 6), fill=IRON_TOP)
        draw.line((3, 6, 7, 6), fill=IRON_SHADE)
    else:
        draw.polygon([(0, 3), (2, 1), (8, 1), (9, 2), (9, 6), (7, 8),
                      (0, 8)], fill=IRON, outline=IRON_EDGE)
        draw.line((2, 2, 7, 2), fill=IRON_TOP)
        draw.line((1, 3, 7, 3), fill=IRON_TOP)
        draw.line((2, 7, 6, 7), fill=IRON_SHADE)
        draw.line((7, 4, 7, 7), fill=IRON_SHADE)
        draw.line((8, 3, 8, 6), fill=IRON_SHADE)
    return icon


def comparison(output, cancel_path, pickaxe_path):
    paper = Image.new("RGB", (465, 150), "#e8d9ba")
    labels = ImageDraw.Draw(paper)
    columns = (
        ("A / square head", tile("square")),
        ("B / forged head", tile("forged")),
        ("Existing Cancel", Image.open(cancel_path).convert("RGBA")),
        ("Existing iron pickaxe", Image.open(pickaxe_path).convert("RGBA")),
    )
    for index, (label, icon) in enumerate(columns):
        x = 8 + index * 116
        labels.text((x, 9), label, fill="#422d20")
        for offset, size in ((0, 16), (22, 32), (62, 48)):
            sample = icon.resize((size, size), Image.Resampling.NEAREST)
            paper.paste(sample, (x + offset, 100 - size), sample)
            labels.text((x + offset, 108), str(size), fill="#422d20")
    paper.save(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--review", nargs=3, metavar=("SHEET", "CANCEL_PNG", "PICKAXE_PNG"))
    args = parser.parse_args()
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    tile("square").save(OUTPUT)
    if args.review:
        comparison(*args.review)


if __name__ == "__main__":
    main()
