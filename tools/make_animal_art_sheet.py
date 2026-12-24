"""Contact sheets for #360 (volatile oil, trough, feeding spot, animal beds) and #388 (boss remains, guano, page icons)."""
import json

from PIL import Image, ImageDraw

import model_render as render

SHEETS = render.ROOT / "docs/art"
LIGHT, DARK, INK, PALE = (139, 139, 139, 255), (43, 44, 47, 255), (20, 20, 20, 255), (225, 225, 225, 255)
WIDTH, SPRITE = 1200, 128


def beds(name, cells):
    """The cells of one bed laid side by side, as a north-facing bed stands."""
    return [(f"{name}_{column}_{row}", (column * 16, 0, row * 16)) for column in range(cells) for row in range(cells)]


def view(parts, size, yaw=205, pitch=30, zoom=9.0, target=(8, 5, 8)):
    scene = render.Scene()
    for name, at in parts:
        scene.block(render.load("models/block", name), render.shift(*at))
    return scene.render(size, render.orbit(yaw, pitch, target), zoom)


def outlined(name, facing, size=(290, 220), zoom=11.0):
    """The placed block from straight above, with the selection boxes the player sees drawn over it."""
    data = json.loads((render.ROOT / "data/foundry_settlements/sunrise/block" / f"{name}.json").read_text(encoding="utf-8"))["shapes"]
    quarters = ("north", "east", "south", "west").index(facing)
    scene = render.Scene()
    scene.block(render.load("models/block", name), render.shift(8, 0, 8) @ render.turn("y", -90 * quarters) @ render.shift(-8, 0, -8))
    image = scene.render(size, render.orbit(0, 90, (8, 0, 8)), zoom)
    draw = ImageDraw.Draw(image)
    spot = lambda x, z: (size[0] / 2 + (x * 16 - 8) * zoom, size[1] / 2 + (z * 16 - 8) * zoom)
    for x0, _, z0, x1, _, z1 in data["default"] if "default" in data else data["values"][facing]:
        draw.rectangle((*spot(x0, z0), *spot(x1, z1)), outline=(255, 40, 40, 255), width=2)
    return image


def row(cells, height, ground, ink):
    """Labelled pictures in equal columns on one ground."""
    out = Image.new("RGBA", (WIDTH, height + 24), ground)
    draw = ImageDraw.Draw(out)
    wide = WIDTH // len(cells)
    for column, (label, image) in enumerate(cells):
        draw.text((column * wide + 8, 6), label, fill=ink)
        out.alpha_composite(image, (column * wide + (wide - image.width) // 2, 24 + (height - image.height) // 2))
    return out


def sprite(ref):
    image = Image.fromarray(render.texture(ref), "RGBA")
    return image.resize((image.width * 8, image.height * 8), Image.Resampling.NEAREST)


def sprites(refs, ground, ink):
    cells = [(ref.rsplit("/", 1)[1], sprite(ref)) for ref in refs]
    return row(cells, max(image.height for _, image in cells) + 8, ground, ink)


def true_size(refs):
    """The same sprites at the size a slot shows them at GUI scale 2, in one light and one dark strip."""
    out = Image.new("RGBA", (WIDTH, 92), LIGHT)
    ImageDraw.Draw(out).rectangle((0, 46, WIDTH, 92), fill=DARK)
    for column, ref in enumerate(refs):
        image = Image.fromarray(render.texture(ref), "RGBA")
        image = image.resize((image.width * 2, image.height * 2), Image.Resampling.NEAREST)
        for top in (3, 49):
            out.alpha_composite(image, (8 + column * 48, top))
    return out


def textures(names):
    """Every texture the block models use, eight to a row."""
    used = sorted({ref for name in names for ref in render.load("models/block", name)["textures"].values() if ":" in ref})
    out = []
    for start in range(0, len(used), 8):
        cells = [(ref.rsplit("/", 1)[1], sprite(ref)) for ref in used[start:start + 8]]
        cells += [("", Image.new("RGBA", (1, 1)))] * (8 - len(cells))
        out.append(row(cells, SPRITE + 8, LIGHT, INK))
    return out


def save(name, strips):
    out = Image.new("RGBA", (WIDTH, sum(strip.height for strip in strips)), LIGHT)
    top = 0
    for strip in strips:
        out.alpha_composite(strip, (0, top))
        top += strip.height
    out.convert("RGB").save(SHEETS / name, optimize=True)
    print(f"Wrote {SHEETS / name} {out.size}")


def animals():
    small = ["feed_trough", "feeding_spot", "animal_sleeping_spot", "food_trough"]
    items = [f"item/{name}" for name in ("volatile_oil", "guano", "hive_jelly", "medicine", "herbal_medicine", "healing_herb_seeds")]
    strips = []
    for ground, ink in ((LIGHT, INK), (DARK, PALE)):
        strips.append(row([(name, view([(name, (0, 0, 0))], (290, 240), zoom=11.0)) for name in small], 240, ground, ink))
        strips.append(row([(name, view(parts, (390, 260), zoom=zoom, target=(centre, 4, centre))) for name, parts, zoom, centre in (
            ("animal_bed", [("animal_bed", (0, 0, 0))], 11.0, 8), ("medium_animal_bed", beds("medium_animal_bed", 2), 7.5, 16),
            ("large_animal_bed", beds("large_animal_bed", 3), 5.2, 24))], 260, ground, ink))
        strips.append(sprites(items, ground, ink))
    top = [(f"{name}, facing {facing}, outline", outlined(name, facing)) for name in small[:2] for facing in ("north", "east")]
    save("animal-art-360.png", [*strips, true_size(items), row(top, 220, LIGHT, INK), *textures([*small, "animal_bed", "medium_animal_bed_0_0", "large_animal_bed_1_1"])])


def mobs():
    bosses = [f"boss_remains_{boss}" for boss in ("dragon", "wither", "warden")]
    items = [f"item/{name}" for name in ("guano", "volatile_oil", "hive_jelly", "page_iron_golem", "page_snow_golem", "medicine", "steel")]
    icons = [f"gui/window/{name}" for name in ("animals", "family", "workers", "requests")]
    strips = []
    for ground, ink, yaw in ((LIGHT, INK, 205), (DARK, PALE, 150), (LIGHT, INK, 25)):
        strips.append(row([(f"{name}, from {yaw}", view([(name, (0, 0, 0))], (390, 330), yaw=yaw, pitch=24, zoom=14.0, target=(8, 6, 8))) for name in bosses], 330, ground, ink))
    for ground, ink in ((LIGHT, INK), (DARK, PALE)):
        strips.append(sprites(items, ground, ink))
    strips += [sprites(icons, (222, 205, 170, 255), INK), true_size([*items, *icons]), *textures(bosses)]
    save("mob-art-388.png", strips)


if __name__ == "__main__":
    animals()
    mobs()
