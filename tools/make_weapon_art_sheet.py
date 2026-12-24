"""Contact sheet for #496: every weapon sprite, the old set beside the new one, and each weapon in the hand."""
import io
import json
import subprocess

import numpy as np
from PIL import Image, ImageDraw

import model_render as render
from make_weapon_sprites import MATERIALS, WEAPONS

ROOT = render.ROOT
ITEMS = "assets/foundry_settlements/textures/item"
SHEET = ROOT / "docs/art/weapons-496.png"
# The last commit with the sprites that these replaced.
OLD = "18c94693"
NAMES = [weapon.__name__ for weapon in WEAPONS]
PEERS = ["chief_sword", "scimitar", "command_baton", "short_bow", "greatbow", "steel", "plasteel", "uranium", "jade"]
LIGHT, DARK, INK, PALE = (139, 139, 139, 255), (43, 44, 47, 255), (20, 20, 20, 255), (225, 225, 225, 255)
CELL, LEFT = 136, 76
WIDTH = LEFT + CELL * len(NAMES)


def sprite(name):
    return Image.open(ROOT / ITEMS / f"{name}.png").convert("RGBA")


def old_sprite(name):
    data = subprocess.run(["git", "show", f"{OLD}:{ITEMS}/{name}.png"], cwd=ROOT, check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(data)).convert("RGBA")


def strip(rows, ground, ink, scale=8, heads=NAMES):
    """Rows of (label, sprites) on one ground, with the names over them."""
    step = 16 * scale + 8
    out = Image.new("RGBA", (WIDTH, 20 + step * len(rows)), ground)
    draw = ImageDraw.Draw(out)
    for column, head in enumerate(heads):
        draw.text((LEFT + column * CELL + 4, 4), head, fill=ink)
    for row, (label, images) in enumerate(rows):
        draw.text((6, 20 + row * step + step // 2 - 6), label, fill=ink)
        for column, image in enumerate(images):
            out.alpha_composite(image.resize((16 * scale, 16 * scale), Image.Resampling.NEAREST), (LEFT + column * CELL + 4, 20 + row * step + 4))
    return out


def hands():
    """Each weapon as a guard holds it and as the player sees it, a different material in each."""
    models = json.loads((ROOT / "src/engine/citizen_models.json").read_text(encoding="utf-8"))["models"]
    guard = render.texture("entity/citizen/guard_male1_a")
    wide, high = WIDTH // 5, 250
    out = Image.new("RGBA", (WIDTH, high * 2), LIGHT)
    draw = ImageDraw.Draw(out)
    for index, name in enumerate(NAMES):
        name = f"{list(MATERIALS)[index % len(MATERIALS)]}_{name}"
        image = np.asarray(sprite(name))
        scene = render.Scene()
        scene.citizen(models["guard_male"], guard, {"right_arm": -18}, image)
        x, y = index % 5 * wide, index // 5 * high
        out.alpha_composite(scene.render((150, high - 20), render.orbit(-62, 12, (-4, -11, 6)), 6.5), (x, y + 20))
        view = render.first_person(image, (430, 190))
        out.alpha_composite(view.crop((296, 0, 430, 190)), (x + 150, y + 40))
        draw.text((x + 6, y + 4), name, fill=INK)
    return out


def main():
    parts = [
        strip([(material, [sprite(f"{material}_{name}") for name in NAMES]) for material in MATERIALS], LIGHT, INK),
        strip([(material, [sprite(f"{material}_{name}") for name in NAMES]) for material in MATERIALS], DARK, PALE),
        strip([(f"{age} {material}", [load(f"{material}_{name}") for name in NAMES]) for material in ("steel", "jade") for age, load in (("old", old_sprite), ("new", sprite))], LIGHT, INK),
        strip([("Foundry", [sprite(name) for name in PEERS])], LIGHT, INK, heads=PEERS),
        strip([("16x16", [sprite(f"steel_{name}") for name in NAMES])], LIGHT, INK, scale=1),
        hands(),
    ]
    canvas = Image.new("RGBA", (WIDTH, sum(part.height + 6 for part in parts)), PALE)
    y = 0
    for part in parts:
        canvas.alpha_composite(part, (0, y))
        y += part.height + 6
    canvas.convert("RGB").save(SHEET, optimize=True)
    print(f"Wrote {SHEET}")


if __name__ == "__main__":
    main()
