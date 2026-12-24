"""Contact sheet for #496: every weapon sprite in every material, at 8x. No vanilla art is drawn on it."""
import os

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ITEMS = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "item")
SHEET = os.path.join(ROOT, "docs", "art", "weapons-496.png")

WEAPONS = ["knife", "gladius", "longsword", "ikwa", "spear", "axe", "breach_axe", "club", "mace", "warhammer"]
MATERIALS = ["steel", "plasteel", "uranium", "jade", "gold"]
# Foundry hand-held sprites already in the game, to compare style against.
PEERS = ["chief_sword", "scimitar", "command_baton"]
CELL = 144
LEFT = 72


def sprite(name):
    path = os.path.join(ITEMS, name + ".png")
    return Image.open(path).convert("RGBA").resize((128, 128), Image.Resampling.NEAREST)


def main():
    canvas = Image.new("RGBA", (LEFT + CELL * len(WEAPONS), 24 + CELL * (len(MATERIALS) + 1) + 24), (139, 139, 139, 255))
    draw = ImageDraw.Draw(canvas)
    dark = (20, 20, 20, 255)
    for col, weapon in enumerate(WEAPONS):
        draw.text((LEFT + col * CELL + 8, 8), weapon, fill=dark)
    for row, material in enumerate(MATERIALS):
        draw.text((8, 24 + row * CELL + 64), material, fill=dark)
        for col, weapon in enumerate(WEAPONS):
            canvas.alpha_composite(sprite(f"{material}_{weapon}"), (LEFT + col * CELL + 8, 24 + row * CELL + 8))
    top = 24 + CELL * len(MATERIALS)
    draw.text((8, top + 88), "peers", fill=dark)
    for col, name in enumerate(PEERS):
        draw.text((LEFT + col * CELL + 8, top + 8), name, fill=dark)
        canvas.alpha_composite(sprite(name), (LEFT + col * CELL + 8, top + 28))
    canvas.convert("RGB").save(SHEET, optimize=True)
    print(f"Wrote {SHEET}")


if __name__ == "__main__":
    main()
