"""Generate the boss remains models and their textures (#388). The shapes and pixels are ours."""
import json
from pathlib import Path

from PIL import Image

import model_render as render

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
ASSETS = ROOT / "assets" / NS
SIDES = ("north", "south", "east", "west", "up", "down")

# Four steps, dark to light.
DRAGON = ((112, 100, 79), (143, 130, 104), (164, 153, 130), (192, 182, 156))
WITHER = ((58, 55, 53), (80, 76, 72), (101, 96, 91), (133, 125, 113))
WARDEN = ((13, 31, 37), (20, 44, 51), (29, 60, 66), (43, 82, 86))
SOUL = ((29, 60, 66), (31, 116, 120), (64, 178, 172), (158, 238, 220))
TOOTH = ((143, 130, 104), (192, 182, 156), (214, 206, 184), (232, 226, 208))
HOLLOW = ((20, 19, 20), (27, 26, 26), (35, 33, 32), (44, 41, 39))

# Worn patches as (x, y, width, height, step); they tile at the edges.
PATCHES = (
    (0, 0, 5, 2, 1), (9, 1, 6, 2, -1), (4, 4, 4, 3, 1), (12, 5, 4, 2, 1), (0, 7, 3, 2, -1),
    (7, 8, 5, 2, 1), (13, 10, 3, 3, -1), (2, 11, 4, 2, 1), (8, 13, 4, 2, -1), (0, 14, 3, 2, 1),
)
CRACKS = ((2, 4), (3, 5), (3, 6), (4, 7), (10, 10), (11, 11), (11, 12), (13, 3), (14, 4))


def surface(ramp, middle, cracks=True):
    """A flat tone with worn patches one step off it, and a few cracks."""
    image = Image.new("RGB", (16, 16), ramp[middle])
    for x, y, w, h, step in PATCHES:
        for px in range(x, x + w):
            for py in range(y, y + h):
                image.putpixel((px % 16, py % 16), ramp[max(0, min(3, middle + step))] if (px + py) % 5 else ramp[middle])
    for spot in CRACKS if cracks else ():
        image.putpixel(spot, ramp[max(0, middle - 2)])
    return image


# Drawn one texel to a model unit: the middle skull's 8x8 face, and a side skull's 6x6 one.
FACES = {
    (0, 0): ("........", "........", ".##..##.", ".##..##.", "...oo...", "........", ".#+##+#.", "........"),
    (8, 0): ("......", "##..##", "##..##", "..oo..", ".#++#.", "......"),
}


def face():
    """The wither's faces: hollow sockets, a nose and bared teeth."""
    image = surface(WITHER, 2, cracks=False)
    for (left, top), rows in FACES.items():
        for y, row in enumerate(rows):
            for x, key in enumerate(row):
                if key != ".":
                    image.putpixel((left + x, top + y), {"#": HOLLOW[0], "o": HOLLOW[3], "+": WITHER[3]}[key])
    return image


def souls():
    """Soul light behind the warden's ribs: a bright core with a darker rim."""
    image = Image.new("RGB", (16, 16), SOUL[0])
    for y in range(16):
        for x in range(16):
            ring = max(abs(x - 7.5), abs(y - 7.5)) + (((x * 3 + y * 5) % 7) < 2)
            image.putpixel((x, y), SOUL[3 if ring < 2.5 else 2 if ring < 5 else 1 if ring < 7.5 else 0])
    return image


def sculk():
    """The warden's skin, with a few points of soul light."""
    image = surface(WARDEN, 1, cracks=False)
    for spot, step in (((3, 3), 2), ((4, 3), 1), ((11, 6), 2), ((11, 7), 1), ((6, 12), 2), ((14, 13), 1), ((13, 1), 1)):
        image.putpixel(spot, SOUL[step])
    return image


TEXTURES = {
    "dragon_bone": lambda: surface(DRAGON, 2),
    "dragon_bone_top": lambda: surface(DRAGON, 3),
    "dragon_shadow": lambda: surface(HOLLOW, 1, cracks=False),
    "dragon_tooth": lambda: surface(TOOTH, 2, cracks=False),
    "wither_bone": lambda: surface(WITHER, 2),
    "wither_bone_top": lambda: surface(WITHER, 3),
    "wither_face": face,
    "warden_shell": sculk,
    "warden_shell_top": lambda: surface(WARDEN, 2, cracks=False),
    "warden_accent": souls,
}


def box(low, high, side="#bone", top="#top", turn=None, **faces):
    """A cuboid whose upper face is the lighter texture; `faces` overrides single sides."""
    part = {"from": list(low), "to": list(high), "faces": {}}
    if turn:
        axis, angle, origin = turn
        part["rotation"] = {"origin": list(origin), "axis": axis, "angle": angle}
    for name in SIDES:
        given = faces.get(name, top if name == "up" else side)
        part["faces"][name] = {"texture": given} if isinstance(given, str) else given
    return part


def mirrored(parts):
    """The parts and their mirror images across the middle of the block."""
    out = list(parts)
    for part in parts:
        twin = json.loads(json.dumps(part))
        twin["from"][0], twin["to"][0] = 16 - part["to"][0], 16 - part["from"][0]
        faces = twin["faces"]
        faces["east"], faces["west"] = faces["west"], faces["east"]
        if "rotation" in twin:
            twin["rotation"]["origin"][0] = 16 - part["rotation"]["origin"][0]
            if twin["rotation"]["axis"] != "x":
                twin["rotation"]["angle"] = -part["rotation"]["angle"]
        out.append(twin)
    return out


def dragon():
    """A horned skull with its jaw on the ground, facing north."""
    tooth = lambda x, z: box((x, 1.6, z), (x + 0.8, 3.2, z + 0.8), "#tooth", "#tooth")
    # The horn's end leaves the block, so its long faces name their own texels.
    tip = {name: {"texture": key, "uv": uv} for name, key, uv in (
        ("up", "#top", [3.5, 12, 5, 16]), ("down", "#bone", [3.5, 0, 5, 4]), ("west", "#bone", [12, 4.6, 16, 6.1]), ("east", "#bone", [0, 4.6, 4, 6.1]))}
    return [
        box((5.2, 0, 1.5), (10.8, 1.6, 11)),
        box((5, 3.2, 1), (11, 6, 8)),
        box((6.5, 6, 3), (9.5, 6.8, 9)),
        box((3.5, 2.4, 8), (12.5, 8.6, 14)),
        box((5.6, 1.2, 8.4), (10.4, 2.6, 13), "#shadow", "#shadow"),
        box((6.5, 3.2, 14), (9.5, 6.2, 16)),
        box((7.4, 8.6, 9), (8.6, 9.8, 14)),
    ] + mirrored([
        box((5.4, 6, 1.4), (7, 7, 3)),
        tooth(5.2, 1.2), tooth(6.8, 1.2), tooth(5.2, 3.2), tooth(5.2, 5.2), tooth(5.2, 7),
        box((3.3, 4.6, 8.8), (3.6, 6.8, 11.6), "#shadow", "#shadow"),
        box((4.2, 4.8, 7.8), (6, 6.4, 8.1), "#shadow", "#shadow"),
        box((3, 7, 8), (5, 8.2, 13)),
        box((3.2, 8, 9.5), (5.4, 10.2, 14), turn=("x", -22.5, (4.3, 9, 10))),
        box((3.5, 9.9, 13), (5, 11.4, 17), turn=("x", -45, (4.3, 10.6, 13.4)), **tip),
    ])


def wither():
    """Three skulls heaped on the spine and ribs, facing north."""
    front, small = ({"texture": "#face", "uv": uv} for uv in ([0, 0, 8, 8], [8, 0, 14, 6]))
    return [
        box((7, 0, 7), (9, 3, 9.5)),
        box((4, 3, 2), (12, 11, 10), north=front),
        box((6.9, 0, 9.5), (9.1, 1.6, 15.5)),
    ] + mirrored([
        box((0.2, 0, 3), (6.2, 6, 9), north=small, turn=("y", 22.5, (3.2, 0, 6))),
        box((3.4, 0.3, 10.2), (6.9, 1.3, 11.2)), box((2.6, 0, 10.2), (3.6, 1.3, 12.4)),
        box((4.2, 0.3, 13), (6.9, 1.3, 14)), box((3.4, 0, 13), (4.4, 1.3, 15)),
    ])


def warden():
    """A slumped sculk mound: the bowed head with its two tendrils, ribs over the soul light, an arm at each side."""
    skin, rib = {"side": "#shell", "top": "#shell_top"}, {"side": "#bone", "top": "#bone"}
    return [
        box((3, 0, 6), (13, 4.5, 15), **skin),
        box((4, 4.5, 7.5), (12, 7, 14), **skin),
        box((4.4, 1.2, 5.7), (11.6, 5.6, 6.1), "#soul", "#soul", north={"texture": "#soul", "uv": [4.4, 5.8, 11.6, 10.2]}),
        box((4.5, 5.5, 3.4), (11.5, 10, 8.4), **skin),
        box((5.6, 6.6, 3.1), (10.4, 7.6, 3.5), "#shadow", "#shadow"),
    ] + mirrored([
        box((4.2, 1.6, 5), (7.2, 2.4, 5.8), **rib), box((4.2, 3.2, 5), (7.2, 4, 5.8), **rib), box((4.2, 4.8, 5), (7.2, 5.4, 5.8), **rib),
        box((1, 0, 3), (3, 2.6, 11), **skin), box((0.6, 0, 1), (3.4, 2, 3.4), **skin),
        box((2.5, 8.4, 5.4), (4.5, 9.6, 6.4), "#accent", "#accent"), box((1, 8.4, 5.4), (2.5, 13, 6.4), "#accent", "#accent"),
        box((2.5, 11, 5.4), (3.6, 12.2, 6.4), "#accent", "#accent"),
    ])


def tex(**names):
    return {key: f"{NS}:block/{name}" for key, name in names.items()}


MODELS = {
    "dragon": (dragon, tex(particle="dragon_bone", bone="dragon_bone", top="dragon_bone_top", shadow="dragon_shadow", tooth="dragon_tooth")),
    "wither": (wither, tex(particle="wither_bone", bone="wither_bone", top="wither_bone_top", face="wither_face")),
    "warden": (warden, tex(particle="warden_shell", shell="warden_shell", shell_top="warden_shell_top", bone="dragon_bone", accent="warden_tendril", soul="warden_accent", shadow="dragon_shadow")),
}
TEXTURES["warden_tendril"] = lambda: surface(SOUL, 1, cracks=False)


def outline(elements):
    """The box round every element, turned ones included, in the 0..1 space of block shapes."""
    low, high = [16.0] * 3, [0.0] * 3
    for part in elements:
        matrix = render.element_matrix(part)
        for corner in range(8):
            point = [part["to" if corner >> axis & 1 else "from"][axis] for axis in range(3)] + [1]
            for axis, value in enumerate((matrix @ point)[:3]):
                low[axis], high[axis] = min(low[axis], value), max(high[axis], value)
    return [round(max(0.0, min(16.0, v)) / 16, 4) for v in low + high]


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\n")


def main():
    for name, draw in TEXTURES.items():
        draw().save(ASSETS / "textures/block" / f"{name}.png")
    shapes = {}
    for name, (build, textures) in MODELS.items():
        elements = build()
        used = {face["texture"][1:] for part in elements for face in part["faces"].values()} | {"particle"}
        write_json(ASSETS / "models/block" / f"boss_remains_{name}.json", {"parent": "minecraft:block/block", "textures": {k: v for k, v in textures.items() if k in used}, "elements": elements})
        shapes[name] = [outline(elements)]
    path = ROOT / "data" / NS / "sunrise/block/boss_remains.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    data["shapes"] = data["collision_shapes"] = {"properties": ["boss"], "values": shapes}
    write_json(path, data)


if __name__ == "__main__":
    main()
