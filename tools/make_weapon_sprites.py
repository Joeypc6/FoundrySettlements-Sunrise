"""Draw the ten melee weapons in every material (#496) and the three bows with their pulls (#237).

The shapes are the hand-placed pixel maps in `weapon_shapes.py`; the colours are the ramps below. Nothing is read from
the game or from another mod. `palette_from` makes the ramp of a material that has only an ingot.
"""
from pathlib import Path

from PIL import Image

try:
    from tools.generate_material_weapons import item_definition, write
    from tools.weapon_shapes import BOWS, WEAPONS
except ImportError:
    from generate_material_weapons import item_definition, write
    from weapon_shapes import BOWS, WEAPONS

ASSETS = Path(__file__).resolve().parents[1] / "assets/foundry_settlements"
OUT = ASSETS / "textures/item"
METAL, WOOD, GRIP = "Kk123456", "DdwW", "QqrR"


def ramp(text):
    return tuple(tuple(int(colour[i:i + 2], 16) for i in (0, 2, 4)) for colour in text.split())


# Outline in the shade and in the light, then the fill from dark to shine.
MATERIALS = {
    "steel": ramp("161a22 364051 4a576c 5a6a81 6b7c93 8596ad a9b8ca e4ebf3"),
    "plasteel": ramp("16222f 36506a 4c6c88 6990ac 80aac4 a2cbde cfeaf4 ffffff"),
    "uranium": ramp("1a1f13 3a4427 4a5630 5f6d39 6d7b3f 85944a a7bb55 dff67c"),
    "jade": ramp("0c2a20 1c5039 286848 36855f 4faf83 6cc59a a2e0bf e6faec"),
    "gold": ramp("48240a 86500f b4690c d5880f e3a21a f5c731 ffe45e fffcd2"),
}
WOODEN = ramp("2a1c0d 4c3517 6d4f22 91692e")
# What a material's grips and lashings are wound with; a new material takes leather.
LEATHER = ramp("2c150e 53291b 7a4029 a05c3a")
GRIPS = {
    "plasteel": ramp("14171f 2a303d 414a5c 5f6b80"),
    "uranium": ramp("16150f 2e2c21 47442f 635f42"),
    "jade": ramp("2b0d10 571a1e 82292b ab4440"),
    "gold": ramp("270d1c 4e1a33 762a48 9c4460"),
}
ARROW = dict(zip("abczyx", ramp("4c3517 6d4f22 91692e 4b4845 cfcfcf f6f6f6")))
# Each bow's wood, dark to light, and the winding of its grip.
BOW_COLOURS = {
    "short_bow": (ramp("33200f 573a19 87602c b38945"), LEATHER),
    "recurve_bow": (ramp("2a1410 522b1d 804b30 ad7048"), ramp("14251f 23443a 38695a 55907c")),
    "greatbow": (ramp("1b130e 3a281c 573d2a 775639"), ramp("41291a 6d482e 9c7046 c89a66")),
}
# Shapes with a longer picture for the hand, as vanilla's spears have, and the steps of shaft it adds to the inventory's.
LONG = {"spear": 12}
# Where the hand sits when vanilla's own pose is wrong: a spear and an ikwa are held along the shaft, not by its end, with the
# whole head in the player's own view, and the greatbow is larger than a bow: (view, rotation, translation, scale), right hand.
POSES = {
    "spear": (("thirdperson", (0, -90, 55), (0, 2, 0.5), 1.2), ("firstperson", (0, -90, 30), (1.5, 2.9, -3), 0.85)),
    "spear_in_hand": (("thirdperson", (0, -90, 42), (0, 3.2, 0.5), 1.7), ("firstperson", (-10, -90, 40), (2, 2, -1), 1.36)),
    "ikwa": (("thirdperson", (0, -90, 55), (0, 3.2, 0.5), 1), ("firstperson", (0, -90, 30), (1.5, 2.8, -2.5), 0.8)),
    "greatbow": (("thirdperson", (-80, 260, -40), (-1, -2, 2.5), 1.1), ("firstperson", (0, -90, 25), (1.13, 3.2, 1.13), 0.8)),
}
HORN_AND_STRING = dict(zip("hHs", ramp("c2ad84 efe3c4 4b4845")))


def paint(shape, colours):
    """The sprite of a pixel map; `colours` gives each sign its colour."""
    rows = shape.split()
    assert len(rows) == 16 and all(len(row) == 16 for row in rows), shape
    image = Image.new("RGBA", (16, 16))
    for y, row in enumerate(rows):
        for x, sign in enumerate(row):
            if sign != ".":
                image.putpixel((x, y), (*colours[sign], 255))
    return image


def weapon(name, metal, grip=LEATHER):
    return paint(WEAPONS[name], {**dict(zip(METAL, metal)), **dict(zip(WOOD, WOODEN)), **dict(zip(GRIP, grip))})


def material_weapon(material, name):
    return weapon(name, MATERIALS[material], GRIPS.get(material, LEATHER))


def in_hand(sprite, steps):
    """The sprite on a 32x32 canvas with a shaft `steps` pixels longer: the two rows above the butt go on, then the butt."""
    long = Image.new("RGBA", (32, 32))
    grain, butt = sprite.crop((1, 12, 5, 14)), sprite.crop((0, 14, 3, 16))
    long.paste(sprite.crop((0, 0, 16, 14)), (16, 0))
    for step in range(2, steps + 1, 2):
        long.paste(grain, (17 - step, 12 + step))
    long.paste(butt, (16 - steps, 14 + steps))
    return long


def bow(frame):
    wood, grip = BOW_COLOURS[frame.split("_pulling_")[0]]
    return paint(BOWS[frame], {**dict(zip(WOOD, wood)), **dict(zip(GRIP, grip)), **ARROW, **HORN_AND_STRING})


def palette_from(ingot):
    """The ramp of a material without one: its item's own shades, with the outline deeper and the shine nearer white."""
    light = lambda c: 299 * c[0] + 587 * c[1] + 114 * c[2]
    raw = ingot.convert("RGBA").tobytes()
    shades = sorted({tuple(raw[i:i + 3]) for i in range(0, len(raw), 4) if raw[i + 3]}, key=light)
    pick = lambda part: shades[round(part * (len(shades) - 1))]
    mix = lambda colour, other, part: tuple(round(a + (b - a) * part) for a, b in zip(colour, other))
    fill = [pick(part) for part in (0.2, 0.4, 0.6, 0.8, 1)]
    return (mix(shades[0], (0, 0, 0), 0.4), pick(0), *fill, mix(shades[-1], (255, 255, 255), 0.6))


def display(name):
    """The model's `display`, for a shape with a pose of its own. The left hand mirrors the right, as in vanilla's models."""
    shown = {}
    # A 32x32 picture has half the texel, so its model is scaled up, but not in depth.
    depth = 0.5 if name and name.endswith("_in_hand") else 1
    for view, (x, y, z), offset, size in POSES.get(name, ()):
        for hand, turn in (("right", [x, y, z]), ("left", [x, -y if view == "firstperson" or x == 0 else y - 540, -z])):
            shown[f"{view}_{hand}hand"] = {"rotation": turn, "translation": list(offset), "scale": [size, size, size * depth]}
    return {"display": shown} if shown else {}


def write_model(name, parent, shape=None):
    write(ASSETS / "models/item" / f"{name}.json", {"parent": parent, "textures": {"layer0": f"foundry_settlements:item/{name}"}, **display(shape)})


def main():
    for material in MATERIALS:
        for shape in WEAPONS:
            name = f"{material}_{shape}"
            sprite = material_weapon(material, shape)
            sprite.save(OUT / f"{name}.png")
            write_model(name, "minecraft:item/handheld", shape)
            if shape in LONG:
                in_hand(sprite, LONG[shape]).save(OUT / f"{name}_in_hand.png")
                write_model(f"{name}_in_hand", "minecraft:item/handheld", f"{shape}_in_hand")
            write(ASSETS / "items" / f"{name}.json", item_definition(name, shape in LONG))
    for frame in BOWS:
        bow(frame).save(OUT / f"{frame}.png")
        base = frame.split("_pulling_")[0]
        # A pull takes the pose of its bow at rest.
        write_model(frame, *(("minecraft:item/bow", base) if frame == base else (f"foundry_settlements:item/{base}",)))
    print(f"Wrote {len(MATERIALS) * len(WEAPONS)} weapon and {len(BOWS)} bow sprites with their models")


if __name__ == "__main__":
    main()
