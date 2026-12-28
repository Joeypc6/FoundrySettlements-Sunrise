"""Contact sheet for #496 and #237: every weapon and bow beside the closest vanilla items, at 8x, at true size and in the hand.

    python tools/make_weapon_art_sheet.py [26.3 resources]

The vanilla rows are read from a prepared game (default: `SUNRISE_TEST_RESOURCES`); no vanilla file goes into the repository.
"""
import io
import json
import os
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

import model_render as render
from make_weapon_sprites import BOWS as FRAMES, MATERIALS, WEAPONS

ROOT = render.ROOT
ITEMS = "assets/foundry_settlements/textures/item"
SHEET = ROOT / "docs/art/weapons-496.png"
NAMES = list(WEAPONS)
BEFORE = "7b3a6a3a"  # the last commit with the weapons the owner rejected
BOWS = ["short_bow", "recurve_bow", "greatbow"]
PULLS = ["", "_pulling_0", "_pulling_1", "_pulling_2"]
VANILLA = ["iron_sword", "golden_sword", "diamond_sword", "copper_sword", "iron_spear", "iron_axe", "golden_axe", "netherite_axe", "mace", "trident"]
IRON = ["iron_sword", "iron_axe", "iron_spear", "iron_pickaxe", "iron_hoe", "iron_shovel", "iron_ingot", "iron_chestplate", "bucket", "shears"]
LIGHT, DARK, INK, PALE = (139, 139, 139, 255), (43, 44, 47, 255), (20, 20, 20, 255), (225, 225, 225, 255)
CELL, LEFT = 136, 76
WIDTH = LEFT + CELL * len(NAMES)
GAME = None


def sprite(name):
    return Image.open(ROOT / ITEMS / f"{name}.png").convert("RGBA")


def vanilla(name):
    return Image.open(GAME / "textures/item" / f"{name}.png").convert("RGBA")


def before(name):
    """The rejected sprite, out of the history, so that no copy of it stays in the repository."""
    shown = subprocess.run(["git", "show", f"{BEFORE}:{ITEMS}/{name}.png"], cwd=ROOT, check=True, capture_output=True)
    return Image.open(io.BytesIO(shown.stdout)).convert("RGBA")


def strip(rows, ground, ink, heads=NAMES, scale=8):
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


def before_and_now():
    """Each shape in steel, over it the sprite it replaces."""
    title = Image.new("RGBA", (WIDTH, 18), LIGHT)
    ImageDraw.Draw(title).text((6, 5), "Steel: before (rejected by the owner), and now", fill=INK)
    names = [f"steel_{name}" for name in NAMES]
    return stack([title, strip([("before", [before(name) for name in names]), ("now", [sprite(name) for name in names])], LIGHT, INK)], 0)


def melee(ground, ink):
    theirs = strip([("vanilla", [vanilla(name) for name in VANILLA])], ground, ink, heads=VANILLA)
    ours = strip([(material, [sprite(f"{material}_{name}") for name in NAMES]) for material in MATERIALS], ground, ink)
    return stack([theirs, ours], 0)


def bow_rows(ground, ink):
    """Rest and the three pulls, two bows to a row, vanilla's first."""
    heads = ["at rest", "pull 0", "pull 1", "pull 2"]
    frames = [[vanilla(f"bow{pull}") for pull in PULLS], *([sprite(name + pull) for pull in PULLS] for name in BOWS)]
    out = Image.new("RGBA", (WIDTH, 2 * 156), ground)
    draw = ImageDraw.Draw(out)
    for index, (name, images) in enumerate(zip(["vanilla bow", *BOWS], frames)):
        x, y = LEFT + index % 2 * 5 * CELL, index // 2 * 156
        for column, image in enumerate(images):
            draw.text((x + column * CELL + 4, y + 4), f"{name}, {heads[column]}", fill=ink)
            out.alpha_composite(image.resize((128, 128), Image.Resampling.NEAREST), (x + column * CELL + 4, y + 22))
    return out


def true_size():
    """Everything at 1x and 2x on both grounds, as an inventory shows it; steel stands between iron and plasteel."""
    rows = [[vanilla(name) for name in names] for names in ([*VANILLA, "bow"], IRON)]
    rows += [[sprite(f"{material}_{name}") for name in NAMES] for material in MATERIALS]
    rows += [[sprite(name + pull) for name in BOWS for pull in PULLS]]
    out = Image.new("RGBA", (WIDTH, 20 + 36 * len(rows)), LIGHT)
    draw = ImageDraw.Draw(out)
    half = WIDTH // 2
    draw.rectangle((half, 0, WIDTH, out.height), fill=DARK)
    for left, ink in ((0, INK), (half, PALE)):
        for x, scale in ((left + 10, 1), (left + 260, 2)):
            draw.text((x, 4), f"true size, {scale}x (vanilla and its iron on top)", fill=ink)
            for row, images in enumerate(rows):
                for column, image in enumerate(images):
                    image = image.resize((16 * scale, 16 * scale), Image.Resampling.NEAREST)
                    out.alpha_composite(image, (x + column * (16 * scale + 2), 20 + row * (16 * scale + 2)))
    return out


def guard_model():
    models = json.loads((ROOT / "src/engine/citizen_models.json").read_text(encoding="utf-8"))["models"]
    return models["guard_male"], render.texture("entity/citizen/guard_male1_a")


def hands():
    """Vanilla's tools, then each weapon as a guard holds it and as the player sees it, a different material in each."""
    guard, skin = guard_model()
    shown = [("iron_sword", vanilla("iron_sword"), ""), ("iron_axe", vanilla("iron_axe"), ""), ("golden_axe", vanilla("golden_axe"), ""),
             ("iron_spear", vanilla("iron_spear_in_hand"), "spear_"), ("mace", vanilla("mace"), "mace_")]
    shown += [(f"{list(MATERIALS)[i % len(MATERIALS)]}_{name}", None, "") for i, name in enumerate(NAMES)]
    wide, high = WIDTH // 5, 250
    out = Image.new("RGBA", (WIDTH, high * 3), LIGHT)
    draw = ImageDraw.Draw(out)
    for index, (name, image, kind) in enumerate(shown):
        shape = None if image else render.held_model(name)
        grips = [kind + view if image else render.grip_of(shape, view) for view in ("third_person", "first_person")]
        pixels = np.asarray(image or sprite(shape))
        scene = render.Scene()
        scene.citizen(guard, skin, {"right_arm": -18}, pixels, grips[0])
        x, y = index % 5 * wide, index // 5 * high
        out.alpha_composite(scene.render((160, high - 20), render.orbit(-62, 12, (-2, -11, 6)), 5.2), (x, y + 20))
        view = render.first_person(pixels, (430, 190), grip=grips[1])
        out.alpha_composite(view.crop((296, 0, 430, 190)), (x + 150, y + 40))
        draw.text((x + 6, y + 4), f"vanilla {name}" if image else name, fill=INK)
    return out


def held_bows():
    """Vanilla's bow and ours, at rest and at the three pulls, in a guard's hand."""
    guard, skin = guard_model()
    wide, high = WIDTH // 8, 190
    out = Image.new("RGBA", (WIDTH, high * 2), LIGHT)
    draw = ImageDraw.Draw(out)
    for index, name in enumerate(["bow", *BOWS]):
        for pull, suffix in enumerate(PULLS):
            image = vanilla(name + suffix) if name == "bow" else sprite(name + suffix)
            scene = render.Scene()
            arms = {"right_arm": -90, "left_arm": -90} if pull else {"right_arm": -18}
            grip = "bow" if name == "bow" else render.grip_of(name + suffix, "third_person")
            scene.citizen(guard, skin, arms, np.asarray(image), grip=grip)
            x, y = (index % 2 * 4 + pull) * wide, index // 2 * high
            out.alpha_composite(scene.render((wide, high - 20), render.orbit(-62, 12, (0, -11, 6)), 5.2), (x, y + 20))
            draw.text((x + 6, y + 4), f"{'vanilla ' if name == 'bow' else ''}{name}, {'at rest' if not pull else f'pull {pull - 1}'}", fill=INK)
    return out


def stack(parts, gap=6):
    canvas = Image.new("RGBA", (WIDTH, sum(part.height + gap for part in parts) - gap), PALE)
    y = 0
    for part in parts:
        canvas.alpha_composite(part, (0, y))
        y += part.height + gap
    return canvas


def main():
    global GAME
    resources = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("SUNRISE_TEST_RESOURCES")
    if not resources or not (Path(resources) / "assets/minecraft/textures/item/iron_sword.png").is_file():
        raise SystemExit(__doc__)
    GAME = Path(resources) / "assets/minecraft"
    assert set(FRAMES) == {name + pull for name in BOWS for pull in PULLS}
    parts = [before_and_now(), melee(LIGHT, INK), melee(DARK, PALE), bow_rows(LIGHT, INK), bow_rows(DARK, PALE), true_size(), hands(), held_bows()]
    stack(parts).convert("RGB").save(SHEET, optimize=True)
    print(f"Wrote {SHEET}")


if __name__ == "__main__":
    main()
