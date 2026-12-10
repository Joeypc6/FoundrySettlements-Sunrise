"""Convert the original ImageGen healing herb atlas into native 16x16 assets.

Run with python tools/make_healing_herb_art.py.
Source: built-in ImageGen, no Higgsfield credits used.

Prompt:

Original 2D pixel-art texture atlas for a voxel colony game's healing herb crop. EXACT 3 columns × 2 rows on a square transparent RGBA canvas, equal sized cells, generous transparent gutters, no grid and no labels. Each sprite fits entirely in its own quadrant cell. Row 1 left to right: STAGE 0 a wide, low young broadleaf sprout with 3 asymmetrical pale-green rounded leaves and visible stalk rooted at bottom; STAGE 1 a low rosette of about 5 staggered oval leaves with broad horizontal footprint and different silhouette, rich sage green; STAGE 2 a fuller mid-height plant with arching stems, layered pointed leaves spreading out at both sides and a small closed pale cream bud. Row 2 left to right: STAGE 3 mature broad, tall, dense, leafy medicinal plant with two or three distinct airy cream flower heads above deep greens, varied silhouettes and visible stems at bottom; SEED ICON three clearly separated tapered almond-like amber-tan seeds, angled differently with pale ridge highlight and a dark pointed tip, clear at very small size; LAST CELL COMPLETELY EMPTY. Side-on orthographic crop silhouettes, no ground, no pot, no perspective. Each sprite hand-pixelled as if on a true 16×16 tile, clean continuous one-pixel edges, 4 to 5 visible stepped shades per hue, dark green or deep umber outline, bright upper-left accents, readable on mid-grey. Solid shading clusters, no antialiasing, no outside shadow, no gradients, no loose pixels, and no art copied from any game.
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "art" / "imagegen" / "healing-herb.png"
TEXTURES = ROOT / "assets" / "foundry_settlements" / "textures"

# Each stage widens and rises from the bottom edge of the crop model.
SPRITES = (
    ("block/healing_herb_stage0.png", (10, 6), 16),
    ("block/healing_herb_stage1.png", (13, 8), 16),
    ("block/healing_herb_stage2.png", (15, 12), 16),
    ("block/healing_herb_stage3.png", (16, 16), 16),
    ("item/healing_herb_seeds.png", (13, 12), 14),
)


def cut_sprite(cell, size, bottom):
    alpha = cell.getchannel("A").point(lambda value: 255 if value >= 128 else 0)
    bounds = alpha.getbbox()
    if bounds is None:
        raise ValueError("Healing herb source cell is empty")

    reduced = cell.crop(bounds).resize(size, Image.Resampling.BOX)
    mask = reduced.getchannel("A").point(lambda value: 255 if value >= 115 else 0)
    # Quantize only visible pixels so edge pixels and hidden RGB do not spend colors.
    colors = [color[:3] for color, opacity in zip(reduced.getdata(), mask.getdata()) if opacity]
    strip = Image.new("RGB", (len(colors), 1))
    strip.putdata(colors)
    indexed = strip.quantize(12, dither=Image.Dither.NONE).convert("RGB")
    opaque = iter(indexed.getdata())
    indexed_sprite = Image.new("RGBA", size)
    indexed_sprite.putdata([
        (*next(opaque), 255) if opacity else (0, 0, 0, 0)
        for opacity in mask.tobytes()
    ])
    sprite = Image.new("RGBA", (16, 16))
    sprite.paste(indexed_sprite, ((16 - size[0]) // 2, bottom - size[1]))
    return sprite


def main():
    atlas = Image.open(SOURCE).convert("RGBA")
    width, height = atlas.size
    for index, (path, size, bottom) in enumerate(SPRITES):
        row, column = divmod(index, 3)
        cell = atlas.crop((column * width // 3, row * height // 2,
                           (column + 1) * width // 3, (row + 1) * height // 2))
        cut_sprite(cell, size, bottom).save(TEXTURES / path)


if __name__ == "__main__":
    main()
