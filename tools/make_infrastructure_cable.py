"""NET6 (#484): the infrastructure cable's 16x16 texture and its 8x contact sheet, recombined from repo art.

A stone casing (silver_tile's shading, stone-grey) with the insulated sleeve of copper_cable_1x run from edge to
edge both ways, so neighbouring blocks line up on every face; the copper core is recoloured fluix violet.
Safe to run again."""
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BLOCKS = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "block")
NAME = "infrastructure_cable"


def load(name):
    return Image.open(os.path.join(BLOCKS, f"{name}.png")).convert("RGBA")


def casing():
    """silver_tile's grooves and grain, mapped to vanilla stone's greys."""
    src = load("silver_tile")
    out = Image.new("RGBA", (16, 16))
    for y in range(16):
        for x in range(16):
            r, g, b, _ = src.getpixel((x, y))
            v = max(0, min(255, int((r + g + b) / 3 * 0.56)))
            out.putpixel((x, y), (v, v, v + 2 if v < 253 else v, 255))
    return out


def violet(rgb):
    """Copper to fluix: the same brightness, a violet hue."""
    lum = (rgb[0] * 3 + rgb[1] * 6 + rgb[2]) / 10
    return (min(255, int(lum * 1.05)), min(255, int(lum * 0.70)), min(255, int(lum * 1.65)), 255)


def texture():
    cable = load("copper_cable_1x")
    sleeve = cable.getpixel((4, 8))
    rim = cable.getpixel((2, 8))
    core = violet(cable.getpixel((8, 8)))
    core_dim = tuple(int(c * 0.72) for c in core[:3]) + (255,)
    out = casing()
    for i in range(16):
        for offset, colour in ((5, rim), (6, sleeve), (7, core), (8, core_dim), (9, sleeve), (10, rim)):
            out.putpixel((i, offset), colour)
    for i in range(16):
        for offset, colour in ((5, rim), (6, sleeve), (7, core), (8, core_dim), (9, sleeve), (10, rim)):
            if i in (5, 10) and offset not in (5, 10):
                continue
            out.putpixel((offset, i), colour)
    for y in range(6, 10):
        for x in range(6, 10):
            out.putpixel((x, y), core if x + y < 16 else core_dim)
    return out


def sheet(tex):
    """The texture at 8x beside a 3x3 tiling and the two textures it is made from."""
    out = Image.new("RGBA", (128 + 8 + 384 + 8 + 128, 384), (40, 40, 40, 255))
    out.paste(tex.resize((128, 128), Image.NEAREST), (0, 0))
    big = tex.resize((128, 128), Image.NEAREST)
    for y in range(3):
        for x in range(3):
            out.paste(big, (136 + x * 128, y * 128))
    for i, name in enumerate(("copper_cable_1x", "silver_tile")):
        out.paste(load(name).resize((128, 128), Image.NEAREST), (528, i * 136))
    return out


def main():
    tex = texture()
    tex.save(os.path.join(BLOCKS, f"{NAME}.png"))
    art = os.path.join(ROOT, "docs", "art")
    os.makedirs(art, exist_ok=True)
    sheet(tex).save(os.path.join(art, "infrastructure-cable-484.png"))


if __name__ == "__main__":
    main()
