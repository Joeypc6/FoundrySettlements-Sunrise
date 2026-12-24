"""Contact sheet for #496 and #237: every weapon sprite, and each weapon and bow in the hand.

`--vanilla <assets/minecraft> <out.png>` instead sets them beside vanilla's own items. That picture stays out of the repository.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

import model_render as render
from make_weapon_sprites import MATERIALS, WEAPONS

ROOT = render.ROOT
ITEMS = "assets/foundry_settlements/textures/item"
SHEET = ROOT / "docs/art/weapons-496.png"
NAMES = [weapon.__name__ for weapon in WEAPONS]
BOWS = ["short_bow", "recurve_bow", "greatbow"]
PULLS = ["", "_pulling_0", "_pulling_1", "_pulling_2"]
PEERS = ["chief_sword", "scimitar", "command_baton", "steel", "plasteel", "uranium", "jade"]
LIGHT, DARK, INK, PALE = (139, 139, 139, 255), (43, 44, 47, 255), (20, 20, 20, 255), (225, 225, 225, 255)
CELL, LEFT = 136, 76
WIDTH = LEFT + CELL * len(NAMES)


def sprite(name):
    return Image.open(ROOT / ITEMS / f"{name}.png").convert("RGBA")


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


def guard_model():
    models = json.loads((ROOT / "src/engine/citizen_models.json").read_text(encoding="utf-8"))["models"]
    return models["guard_male"], render.texture("entity/citizen/guard_male1_a")


def hands():
    """Each weapon as a guard holds it and as the player sees it, a different material in each."""
    guard, skin = guard_model()
    wide, high = WIDTH // 5, 250
    out = Image.new("RGBA", (WIDTH, high * 2), LIGHT)
    draw = ImageDraw.Draw(out)
    for index, name in enumerate(NAMES):
        name = f"{list(MATERIALS)[index % len(MATERIALS)]}_{name}"
        image = np.asarray(sprite(name))
        scene = render.Scene()
        scene.citizen(guard, skin, {"right_arm": -18}, image)
        x, y = index % 5 * wide, index // 5 * high
        out.alpha_composite(scene.render((150, high - 20), render.orbit(-62, 12, (-4, -11, 6)), 6.5), (x, y + 20))
        view = render.first_person(image, (430, 190))
        out.alpha_composite(view.crop((296, 0, 430, 190)), (x + 150, y + 40))
        draw.text((x + 6, y + 4), name, fill=INK)
    return out


def bows(rows):
    """Each bow at rest and at its three pulls, in a guard's hand."""
    guard, skin = guard_model()
    wide, high = WIDTH // 8, 190
    out = Image.new("RGBA", (WIDTH, high * ((len(rows) + 1) // 2)), LIGHT)
    draw = ImageDraw.Draw(out)
    for index, (name, frames) in enumerate(rows):
        for pull, image in enumerate(frames):
            scene = render.Scene()
            arms = {"right_arm": -90, "left_arm": -90} if pull else {"right_arm": -18}
            scene.citizen(guard, skin, arms, np.asarray(image), grip="bow")
            x, y = (index % 2 * 4 + pull) * wide, index // 2 * high
            out.alpha_composite(scene.render((wide, high - 20), render.orbit(-62, 12, (0, -11, 6)), 5.2), (x, y + 20))
            draw.text((x + 6, y + 4), f"{name}, {'at rest' if not pull else f'pull {pull}'}", fill=INK)
    return out


def main():
    if sys.argv[1:2] == ["--vanilla"]:
        compare(Path(sys.argv[2]), Path(sys.argv[3]))
        return
    parts = [
        strip([(material, [sprite(f"{material}_{name}") for name in NAMES]) for material in MATERIALS], LIGHT, INK),
        strip([(material, [sprite(f"{material}_{name}") for name in NAMES]) for material in MATERIALS], DARK, PALE),
        strip([("Foundry", [sprite(name) for name in PEERS])], LIGHT, INK, heads=PEERS),
        strip([("16x16", [sprite(f"steel_{name}") for name in NAMES])], LIGHT, INK, scale=1),
        hands(),
        bows([(name, [sprite(name + pull) for pull in PULLS]) for name in BOWS]),
    ]
    save(parts, SHEET)


def compare(vanilla, out):
    """The owner's picture: vanilla's items above ours, at one size and in the same hands."""
    item = lambda name: Image.open(vanilla / "textures/item" / f"{name}.png").convert("RGBA")
    theirs = ["iron_sword", "diamond_sword", "golden_sword", "iron_axe", "diamond_axe", "iron_spear", "trident", "mace"]
    ours = [(material, [sprite(f"{material}_{name}") for name in NAMES]) for material in MATERIALS]
    frames = [f"{name}{pull}" for name in ("bow", "short_bow") for pull in PULLS]
    more = [f"{name}{pull}" for name in ("recurve_bow", "greatbow") for pull in PULLS]
    load = lambda name: item(name) if name.startswith("bow") else sprite(name)
    small = [*(item(name) for name in (*theirs[:2], "iron_axe", "mace")), *(sprite(f"steel_{name}") for name in NAMES[2:8])]
    parts = []
    for ground, ink in ((LIGHT, INK), (DARK, PALE)):
        parts.append(strip([("vanilla", [item(name) for name in theirs])], ground, ink, heads=theirs))
        parts.append(strip(ours if ground == LIGHT else ours[:1], ground, ink))
        parts.append(strip([("bows", [load(name) for name in frames])], ground, ink, heads=frames))
        parts.append(strip([("bows", [load(name) for name in more])], ground, ink, heads=more))
    parts.append(strip([("16x16", small)], LIGHT, INK, scale=1, heads=[*theirs[:2], "iron_axe", "mace", *(f"steel {name}" for name in NAMES[2:8])]))
    parts.append(bows([(name, [load(name + pull) for pull in PULLS]) for name in ("bow", *BOWS)]))
    save(parts, out)


def save(parts, path):
    canvas = Image.new("RGBA", (WIDTH, sum(part.height + 6 for part in parts)), PALE)
    y = 0
    for part in parts:
        canvas.alpha_composite(part, (0, y))
        y += part.height + 6
    canvas.convert("RGB").save(path, optimize=True)
    print(f"Wrote {path}")


if __name__ == "__main__":
    main()
