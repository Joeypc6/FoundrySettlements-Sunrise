"""Art batch generator for issues #199, #201, #203, #204, #205.

Generates 16x16 Foundry-style shaded textures, 3D block models with proper GUI/hand/ground
display transforms, blockstates, item models, and sunrise block shapes for:
  - #199: hut_gatehouse & hut_stable (display transforms + block-atlas bell/saddle textures)
  - #201: chair (proper 3D dining chair, warm oak + woven seat, matched collision/selection)
  - #203: ice_box (3D chest & upright cabinet variants with feet, straps, recessed frost, hinges/handle)
  - #204: butcher_table (3D chopping block table with legs, shelf, hooks, and embedded cleaver)
  - #205: rice_bowl (layered item model: layer0 minecraft:item/bowl + layer1 original rice overlay)
"""
import json
import os
import random
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"

STD_DISPLAY = {
    "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.375, 0.375, 0.375]},
    "thirdperson_lefthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.375, 0.375, 0.375]},
    "firstperson_righthand": {"rotation": [0, 45, 0], "scale": [0.4, 0.4, 0.4]},
    "firstperson_lefthand": {"rotation": [0, 225, 0], "scale": [0.4, 0.4, 0.4]},
    "ground": {"translation": [0, 3, 0], "scale": [0.25, 0.25, 0.25]},
    "gui": {"rotation": [30, 225, 0], "translation": [0, 0, 0], "scale": [0.625, 0.625, 0.625]},
    "fixed": {"scale": [0.5, 0.5, 0.5]},
    "on_shelf": {"rotation": [0, 180, 0]},
}


def clamp(v):
    return max(0, min(255, int(round(v))))


def shade(rgb, k):
    return (clamp(rgb[0] * k), clamp(rgb[1] * k), clamp(rgb[2] * k))


def put_json(rel_path, data):
    path = os.path.join(ROOT, rel_path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    # Preserve existing CRLF if the file already uses CRLF.
    newline = "\n"
    if os.path.exists(path):
        with open(path, "rb") as f:
            raw = f.read()
        if b"\r\n" in raw:
            newline = "\r\n"
    with open(path, "w", encoding="utf-8", newline=newline) as f:
        f.write(json.dumps(data, indent=2) + "\n")


def save_tex(kind, name, img):
    path = os.path.join(ROOT, "assets", NS, "textures", kind, f"{name}.png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path)


def box(lo, hi, faces, rotation=None):
    edge = {
        "north": lo[2] == 0, "south": hi[2] == 16,
        "west": lo[0] == 0, "east": hi[0] == 16,
        "down": lo[1] == 0, "up": hi[1] == 16,
    }
    out = {}
    for side, spec in faces.items():
        if isinstance(spec, tuple):
            key, uv = spec
        else:
            key, uv = spec, None
        f = {"texture": f"#{key}"}
        if uv is not None:
            f["uv"] = uv
        if edge.get(side) and rotation is None:
            f["cullface"] = side
        out[side] = f
    el = {"from": list(lo), "to": list(hi), "faces": out}
    if rotation is not None:
        el["rotation"] = rotation
    return el


def all_faces(key, uv=None):
    spec = (key, uv) if uv is not None else key
    return {s: spec for s in ("north", "south", "east", "west", "up", "down")}


def rotate_box(b, q):
    x1, y1, z1, x2, y2, z2 = b
    for _ in range(q):
        x1, z1, x2, z2 = 16 - z2, x1, 16 - z1, x2
    return [round(v / 16.0, 4) for v in (x1, y1, z1, x2, y2, z2)]


# ---------------------------------------------------------------------------
# #199: Gatehouse & Stable inventory icons + block-atlas textures
# ---------------------------------------------------------------------------

def draw_bell_tex():
    rnd = random.Random(1991)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    base = (212, 174, 68)
    for y in range(16):
        band = 1.12 if y in (2, 3, 4) else (0.78 if y in (6, 7, 14, 15) else 0.98)
        for x in range(16):
            sheen = 1.08 if x in (1, 4, 7, 10) else 0.96
            px[x, y] = shade(base, band * sheen * rnd.uniform(0.95, 1.05))
    return img


def draw_saddle_tex():
    rnd = random.Random(1992)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    leather = (128, 66, 36)
    stitch = (164, 96, 54)
    buckle = (156, 162, 170)
    for y in range(16):
        for x in range(16):
            if (x in (9, 13) and y % 2 == 0) or (y in (1, 5) and x % 2 == 0):
                c = stitch
            elif x in (11, 12) and y in (3, 4):
                c = buckle
            else:
                c = leather
            px[x, y] = shade(c, rnd.uniform(0.92, 1.08))
    return img


def fix_hut_models():
    save_tex("block", "hut_gatehouse_bell", draw_bell_tex())
    save_tex("block", "hut_stable_saddle", draw_saddle_tex())

    # Gatehouse: bounds [0,0,0]..[16,21,16.25], front faces west in model.
    gh_path = os.path.join(ROOT, "assets", NS, "models", "block", "hut_gatehouse.json")
    with open(gh_path, encoding="utf-8") as f:
        gh = json.load(f)
    gh["parent"] = "minecraft:block/block"
    gh["textures"]["1"] = f"{NS}:block/hut_gatehouse_bell"
    gh["display"] = {
        **STD_DISPLAY,
        "gui": {"rotation": [30, 135, 0], "translation": [0, -1.25, 0], "scale": [0.54, 0.54, 0.54]},
        "fixed": {"rotation": [0, 90, 0], "translation": [0, -1.0, 0], "scale": [0.46, 0.46, 0.46]},
    }
    put_json(f"assets/{NS}/models/block/hut_gatehouse.json", gh)

    # Stable: bounds [0,0,0.5]..[16.27,17,16], saddle on west, bucket/barrel on east.
    st_path = os.path.join(ROOT, "assets", NS, "models", "block", "hut_stable.json")
    with open(st_path, encoding="utf-8") as f:
        st = json.load(f)
    st["parent"] = "minecraft:block/block"
    st["textures"]["5"] = f"{NS}:block/hut_stable_saddle"
    st["display"] = {
        **STD_DISPLAY,
        "gui": {"rotation": [30, 135, 0], "translation": [0, -0.5, 0], "scale": [0.60, 0.60, 0.60]},
        "fixed": {"rotation": [0, 90, 0], "scale": [0.5, 0.5, 0.5]},
    }
    put_json(f"assets/{NS}/models/block/hut_stable.json", st)


# ---------------------------------------------------------------------------
# #201: Chair model & textures
# ---------------------------------------------------------------------------

def draw_chair_wood():
    rnd = random.Random(2011)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    oak = (158, 114, 68)
    grain = (126, 88, 48)
    hi = (182, 136, 86)
    for y in range(16):
        for x in range(16):
            if x % 4 == 0:
                base = grain
            elif x % 4 == 2 and (y + x) % 5 == 0:
                base = hi
            else:
                base = oak
            v_fade = 0.94 + 0.08 * (1.0 - abs(y - 7.5) / 8.0)
            px[x, y] = shade(base, v_fade * rnd.uniform(0.94, 1.06))
    return img


def draw_chair_seat():
    rnd = random.Random(2012)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    frame_hi = (164, 118, 70)
    frame_lo = (114, 78, 44)
    rush_a = (206, 174, 116)
    rush_b = (176, 142, 86)
    for y in range(16):
        for x in range(16):
            if x in (0, 15) or y in (0, 15):
                px[x, y] = shade(frame_lo if (x == 15 or y == 15) else frame_hi, rnd.uniform(0.95, 1.05))
            elif x in (1, 14) or y in (1, 14):
                px[x, y] = shade(frame_lo, rnd.uniform(0.92, 1.04))
            else:
                # Subtle herringbone / woven rush pattern.
                weave = ((x // 2) + (y // 2)) % 2 == 0
                strip = (x % 2 == 0) if weave else (y % 2 == 0)
                c = rush_a if strip else rush_b
                px[x, y] = shade(c, rnd.uniform(0.95, 1.05))
    return img


def build_chair():
    save_tex("block", "chair_wood", draw_chair_wood())
    save_tex("block", "chair_seat", draw_chair_seat())

    leg_uv = [0, 0, 2, 8]
    top_uv = [2, 2, 4, 4]
    els = []
    # Four legs (2x7.5x2) inset at 2..4 and 12..14.
    for x0 in (2, 12):
        for z0 in (2, 12):
            els.append(box(
                (x0, 0, z0), (x0 + 2, 7.5, z0 + 2),
                {
                    "north": ("wood", leg_uv), "south": ("wood", leg_uv),
                    "east": ("wood", leg_uv), "west": ("wood", leg_uv),
                    "down": ("wood", top_uv),
                },
            ))
    # Cross-stretchers on west, east, and south sides for chair stability.
    els.append(box((2.5, 2.5, 4), (3.5, 3.5, 12), all_faces("wood", [4, 2, 12, 3])))
    els.append(box((12.5, 2.5, 4), (13.5, 3.5, 12), all_faces("wood", [4, 2, 12, 3])))
    els.append(box((4, 2.5, 12.5), (12, 3.5, 13.5), all_faces("wood", [4, 6, 12, 7])))
    # Seat wooden frame (1.5..14.5, y=7.5..9.25).
    els.append(box(
        (1.5, 7.5, 1.5), (14.5, 9.25, 14.5),
        {
            "north": ("wood", [1, 10, 15, 12]), "south": ("wood", [1, 10, 15, 12]),
            "east": ("wood", [1, 12, 15, 14]), "west": ("wood", [1, 12, 15, 14]),
            "up": ("wood", [1, 1, 15, 15]), "down": ("wood", [1, 1, 15, 15]),
        },
    ))
    # Woven rush seat pad (y=9.25..10.0 so sitter height stays at 10/16 = 0.625).
    els.append(box(
        (2.25, 9.25, 2.25), (13.75, 10.0, 12.25),
        {
            "up": ("seat", [0, 0, 16, 16]),
            "north": ("seat", [0, 0, 16, 1]), "south": ("seat", [0, 15, 16, 16]),
            "east": ("seat", [15, 0, 16, 16]), "west": ("seat", [0, 0, 1, 16]),
        },
    ))
    # Backrest stiles (on south edge z=12.25..14.25, rising to y=17.5) + finials to y=18.5.
    for x0 in (2, 12):
        els.append(box((x0, 9.25, 12.25), (x0 + 2, 17.5, 14.25), all_faces("wood", [0, 0, 2, 8])))
        els.append(box((x0 + 0.25, 17.5, 12.5), (x0 + 1.75, 18.5, 14.0), all_faces("wood", [2, 0, 4, 2])))
    # Backrest top crest rail and lower rail.
    els.append(box((4, 15.25, 12.5), (12, 17.25, 14.0), all_faces("wood", [4, 2, 12, 4])))
    els.append(box((4, 10.75, 12.5), (12, 12.0, 14.0), all_faces("wood", [4, 6, 12, 8])))
    # Three vertical backrest spindles.
    for x0 in (5.0, 7.25, 9.5):
        els.append(box((x0, 12.0, 12.75), (x0 + 1.5, 15.25, 13.75), all_faces("wood", [6, 8, 8, 12])))

    model = {
        "parent": "minecraft:block/block",
        "textures": {
            "wood": f"{NS}:block/chair_wood",
            "seat": f"{NS}:block/chair_seat",
            "particle": f"{NS}:block/chair_wood",
        },
        "display": {
            **STD_DISPLAY,
            "gui": {"rotation": [30, 135, 0], "translation": [0, -1.0, 0], "scale": [0.58, 0.58, 0.58]},
            "fixed": {"rotation": [0, 180, 0], "translation": [0, -0.5, 0], "scale": [0.5, 0.5, 0.5]},
        },
        "elements": els,
    }
    put_json(f"assets/{NS}/models/block/chair.json", model)

    # Matching collision & selection shapes per facing.
    chair_boxes = [[1.5, 0, 1.5, 14.5, 10, 14.5], [2, 10, 12, 14, 16, 14.5]]
    facings = {"north": 0, "east": 1, "south": 2, "west": 3}
    sunrise = {
        "template": "minecraft:white_glazed_terracotta",
        "properties": {
            "hardness": 2.0,
            "explosion_resistance": 3.0,
            "sounds": "minecraft:oak_planks",
            "ignited_by_lava": True,
            "occludes": False,
        },
        "shapes": {
            "properties": ["facing"],
            "values": {f: [rotate_box(b, q) for b in chair_boxes] for f, q in facings.items()},
        },
    }
    put_json(f"data/{NS}/sunrise/block/chair.json", sunrise)


# ---------------------------------------------------------------------------
# #203: Icebox 3D models (top-lid chest + horizontal front-door cabinet)
# ---------------------------------------------------------------------------

def build_icebox():
    tex = {
        "wood": f"{NS}:block/ice_box_wood",
        "frost": f"{NS}:block/ice_box_frost",
        "metal": f"{NS}:block/ice_box_metal",
        "particle": f"{NS}:block/ice_box_wood",
    }

    # 1) Top-opening ice chest (facing=up, facing=down, inventory icon).
    chest = []
    # Four iron corner feet (y=0..1).
    for x0 in (1, 13):
        for z0 in (1, 13):
            chest.append(box((x0, 0, z0), (x0 + 2, 1, z0 + 2), all_faces("metal", [1, 1, 3, 3])))
    # Riveted iron base plate (y=1..2).
    chest.append(box((0.5, 1, 0.5), (15.5, 2, 15.5), all_faces("metal", [0, 0, 16, 16])))
    # Recessed wooden plank body (x=1..15, z=1..15, y=2..13).
    chest.append(box(
        (1, 2, 1), (15, 13, 15),
        {
            "north": ("wood", [1, 4, 15, 12]), "south": ("wood", [1, 4, 15, 12]),
            "east": ("wood", [1, 4, 15, 12]), "west": ("wood", [1, 4, 15, 12]),
            "down": ("metal", [0, 0, 16, 16]),
        },
    ))
    # Four raised wooden corner posts (proud by 0.5px).
    for x0 in (0.5, 14.0):
        for z0 in (0.5, 14.0):
            chest.append(box((x0, 2, z0), (x0 + 1.5, 13, z0 + 1.5), all_faces("wood", [0, 4, 2, 12])))
    # Two raised iron strap bands wrapping the body.
    for y0 in (4.0, 9.75):
        chest.append(box(
            (0.25, y0, 0.25), (15.75, y0 + 1.5, 15.75),
            {
                "north": ("metal", [0, 0, 16, 2]), "south": ("metal", [0, 0, 16, 2]),
                "east": ("metal", [0, 0, 16, 2]), "west": ("metal", [0, 0, 16, 2]),
                "up": ("metal", [0, 0, 16, 1]), "down": ("metal", [0, 0, 16, 1]),
            },
        ))
    # Lid rim: 4 wooden frame rails around a recessed frosted ice panel (y=13..15.5).
    chest.append(box((0.5, 13, 0.5), (15.5, 15.5, 2.5), all_faces("wood", [0, 4, 16, 7])))
    chest.append(box((0.5, 13, 13.5), (15.5, 15.5, 15.5), all_faces("wood", [0, 4, 16, 7])))
    chest.append(box((0.5, 13, 2.5), (2.5, 15.5, 13.5), all_faces("wood", [0, 4, 12, 7])))
    chest.append(box((13.5, 13, 2.5), (15.5, 15.5, 13.5), all_faces("wood", [0, 4, 12, 7])))
    # Recessed frosted ice panel inside the lid (y=13..14.8, 0.7px below rim!).
    chest.append(box(
        (2.5, 13, 2.5), (13.5, 14.8, 13.5),
        {"up": ("frost", [2, 2, 14, 14]), "down": ("metal", [2, 2, 14, 14])},
    ))
    # Four iron corner plates on the lid.
    for x0 in (0.25, 13.75):
        for z0 in (0.25, 13.75):
            chest.append(box((x0, 13.25, z0), (x0 + 2.0, 15.75, z0 + 2.0), all_faces("metal", [0, 0, 3, 3])))
    # Two iron hinges on the back edge (south, z=15.25..16.0).
    for x0 in (3.0, 11.0):
        chest.append(box((x0, 12.0, 15.25), (x0 + 2.0, 14.5, 16.0), all_faces("metal", [1, 1, 4, 4])))
    # Front iron latch & handle (north, z=0..0.75).
    chest.append(box((6.5, 11.75, 0.0), (9.5, 14.5, 0.75), all_faces("metal", [1, 1, 5, 5])))
    chest.append(box((5.5, 13.5, -0.25), (10.5, 14.5, 0.25), all_faces("metal", [0, 0, 6, 2])))

    put_json(f"assets/{NS}/models/block/ice_box.json", {
        "parent": "minecraft:block/block",
        "textures": tex,
        "display": {
            **STD_DISPLAY,
            "gui": {"rotation": [30, 135, 0], "translation": [0, 0, 0], "scale": [0.625, 0.625, 0.625]},
        },
        "elements": chest,
    })

    # 2) Upright cabinet-style icebox for horizontal facings (feet stay on the floor!).
    cab = []
    for x0 in (1, 13):
        for z0 in (1, 13):
            cab.append(box((x0, 0, z0), (x0 + 2, 1, z0 + 2), all_faces("metal", [1, 1, 3, 3])))
    cab.append(box((0.5, 1, 0.5), (15.5, 2, 15.5), all_faces("metal", [0, 0, 16, 16])))
    # Main insulated body (z=2..15, y=2..14.5).
    cab.append(box(
        (1, 2, 2), (15, 14.5, 15),
        {
            "south": ("wood", [1, 4, 15, 12]), "east": ("wood", [1, 4, 15, 12]),
            "west": ("wood", [1, 4, 15, 12]), "down": ("metal", [0, 0, 16, 16]),
        },
    ))
    # Iron strap bands around sides and back.
    for y0 in (4.5, 11.0):
        cab.append(box((0.5, y0, 1.5), (15.5, y0 + 1.5, 15.5), all_faces("metal", [0, 0, 16, 2])))
    # Top cornice cap (y=14.5..16).
    cab.append(box(
        (0.5, 14.5, 0.5), (15.5, 16, 15.5),
        {
            "up": ("wood", [0, 4, 16, 12]), "down": ("wood", [0, 4, 16, 12]),
            "north": ("wood", [0, 4, 16, 6]), "south": ("wood", [0, 4, 16, 6]),
            "east": ("wood", [0, 4, 16, 6]), "west": ("wood", [0, 4, 16, 6]),
        },
    ))
    # Front door frame on north face (z=0.5..2.0, y=2..14.5) around recessed frost panel.
    cab.append(box((0.75, 2, 0.5), (15.25, 3.75, 2.0), all_faces("wood", [0, 4, 16, 6])))
    cab.append(box((0.75, 12.75, 0.5), (15.25, 14.5, 2.0), all_faces("wood", [0, 4, 16, 6])))
    cab.append(box((0.75, 3.75, 0.5), (2.75, 12.75, 2.0), all_faces("wood", [0, 4, 2, 12])))
    cab.append(box((13.25, 3.75, 0.5), (15.25, 12.75, 2.0), all_faces("wood", [0, 4, 2, 12])))
    # Recessed frosted door panel (z=1.25..2.0).
    cab.append(box((2.75, 3.75, 1.25), (13.25, 12.75, 2.0), {"north": ("frost", [2, 2, 14, 14])}))
    # Door hinges on east edge, iron vertical handle on west edge.
    for y0 in (3.5, 11.0):
        cab.append(box((14.5, y0, 0.25), (15.75, y0 + 1.5, 1.75), all_faces("metal", [1, 1, 3, 3])))
    cab.append(box((1.5, 6.25, -0.25), (2.5, 10.25, 0.5), all_faces("metal", [0, 0, 2, 6])))

    put_json(f"assets/{NS}/models/block/ice_box_side.json", {
        "parent": "minecraft:block/block",
        "textures": tex,
        "display": {
            **STD_DISPLAY,
            "gui": {"rotation": [30, 135, 0], "translation": [0, 0, 0], "scale": [0.625, 0.625, 0.625]},
        },
        "elements": cab,
    })

    # Blockstate: up/down use chest model; horizontal facings use upright cabinet model rotated around Y.
    variants = {}
    for o in ("false", "true"):
        variants[f"facing=up,open={o}"] = {"model": f"{NS}:block/ice_box"}
        variants[f"facing=down,open={o}"] = {"model": f"{NS}:block/ice_box", "x": 180}
        variants[f"facing=north,open={o}"] = {"model": f"{NS}:block/ice_box_side"}
        variants[f"facing=east,open={o}"] = {"model": f"{NS}:block/ice_box_side", "y": 90}
        variants[f"facing=south,open={o}"] = {"model": f"{NS}:block/ice_box_side", "y": 180}
        variants[f"facing=west,open={o}"] = {"model": f"{NS}:block/ice_box_side", "y": 270}
    put_json(f"assets/{NS}/blockstates/ice_box.json", {"variants": variants})

    put_json(f"data/{NS}/sunrise/block/ice_box.json", {
        "template": "minecraft:barrel",
        "properties": {
            "hardness": 2.0,
            "explosion_resistance": 2.0,
            "sounds": "minecraft:oak_planks",
            "occludes": False,
        },
        "shapes": {"default": [[0.03125, 0.0, 0.03125, 0.96875, 1.0, 0.96875]]},
    })


# ---------------------------------------------------------------------------
# #204: Butcher's Table 3D model & Foundry-style textures
# ---------------------------------------------------------------------------

def draw_butcher_top():
    """End-grain butcher block squares, fine knife score lines, and a muted crimson stain."""
    rnd = random.Random(2041)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    blocks = [(198, 162, 114), (186, 148, 100), (208, 174, 126), (178, 140, 94)]
    rim = (132, 94, 56)
    stain = (138, 38, 34)
    stain_dark = (104, 24, 22)
    for y in range(16):
        for x in range(16):
            if x in (0, 15) or y in (0, 15):
                px[x, y] = shade(rim, rnd.uniform(0.92, 1.08))
            else:
                bi = ((x // 4) + (y // 4) * 2) % 4
                seam = (x % 4 == 0) or (y % 4 == 0)
                c = shade(blocks[bi], 0.84 if seam else rnd.uniform(0.95, 1.05))
                px[x, y] = c
    # Knife score marks across the middle.
    for x, y in ((4, 5), (5, 5), (6, 6), (7, 6), (5, 9), (6, 9), (7, 10), (8, 10), (9, 7), (10, 7)):
        px[x, y] = shade(px[x, y], 0.72)
    # Subtle butcher stain patch on the left-center.
    for x, y in ((3, 6), (4, 6), (4, 7), (5, 7), (3, 7), (4, 8), (5, 8), (6, 8)):
        px[x, y] = shade(stain if (x + y) % 2 == 0 else stain_dark, rnd.uniform(0.92, 1.08))
    return img


def draw_butcher_side():
    """Thick oak butcher-block apron with horizontal grain and iron corner bands."""
    rnd = random.Random(2042)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    wood = (146, 102, 60)
    dark = (108, 72, 40)
    iron = (88, 92, 100)
    iron_hi = (132, 138, 148)
    for y in range(16):
        for x in range(16):
            if x in (0, 1, 14, 15):
                c = iron_hi if (y % 4 == 0) else iron
                if x in (1, 14) and y in (2, 13):
                    c = (52, 54, 60)
            else:
                c = dark if y in (0, 4, 8, 12, 15) else wood
            px[x, y] = shade(c, rnd.uniform(0.94, 1.06))
    return img


def draw_butcher_leg():
    rnd = random.Random(2043)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    wood = (118, 80, 46)
    grain = (90, 58, 32)
    for y in range(16):
        wear = 0.85 + 0.18 * (1.0 - y / 15.0)
        for x in range(16):
            c = grain if x % 3 == 0 else wood
            px[x, y] = shade(c, wear * rnd.uniform(0.94, 1.06))
    return img


def draw_butcher_iron():
    """Forged steel for the cleaver blade (bright honed lower edge, dark spine) and hooks."""
    rnd = random.Random(2044)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    for y in range(16):
        if y >= 13:
            base = (212, 218, 224)  # honed bright edge
        elif y <= 3:
            base = (86, 90, 98)     # forged dark spine
        else:
            base = (148, 154, 164)
        for x in range(16):
            px[x, y] = shade(base, rnd.uniform(0.94, 1.06))
    # Hanging hole near top-front of cleaver.
    for x, y in ((3, 4), (4, 4), (3, 5), (4, 5)):
        px[x, y] = (44, 46, 52)
    return img


def build_butcher_table():
    save_tex("block", "butcher_table_top", draw_butcher_top())
    save_tex("block", "butcher_table_side", draw_butcher_side())
    save_tex("block", "butcher_table_leg", draw_butcher_leg())
    save_tex("block", "butcher_table_iron", draw_butcher_iron())

    els = []
    # Four sturdy legs (2.5x11x2.5).
    for x0 in (1, 12.5):
        for z0 in (1, 12.5):
            els.append(box((x0, 0, z0), (x0 + 2.5, 11, z0 + 2.5), all_faces("leg", [0, 0, 3, 11])))
    # Lower wooden shelf & cross-braces (y=3..4.25).
    els.append(box((2, 3, 2), (14, 4.25, 14), all_faces("leg", [2, 2, 14, 14])))
    # Thick chopping-block tabletop (y=11..15.5).
    els.append(box(
        (0, 11, 0), (16, 15.5, 16),
        {
            "up": ("top", [0, 0, 16, 16]),
            "down": ("leg", [0, 0, 16, 16]),
            "north": ("side", [0, 0, 16, 5]),
            "south": ("side", [0, 0, 16, 5]),
            "east": ("side", [0, 0, 16, 5]),
            "west": ("side", [0, 0, 16, 5]),
        },
    ))
    # Two forged iron hooks mounted on the front apron (north, z=-0.5..0.25).
    for x0 in (4.0, 11.0):
        els.append(box((x0, 12.25, -0.5), (x0 + 1.0, 14.25, 0.25), all_faces("iron", [0, 0, 2, 4])))
        els.append(box((x0, 11.75, -0.75), (x0 + 1.0, 12.5, -0.25), all_faces("iron", [0, 12, 2, 14])))
    # Small wooden cutting board on the left side of the block.
    els.append(box(
        (1.5, 15.5, 2.5), (6.5, 16.25, 9.5),
        {
            "up": ("leg", [2, 2, 10, 12]),
            "north": ("leg", [2, 0, 10, 1]), "south": ("leg", [2, 0, 10, 1]),
            "east": ("leg", [2, 0, 10, 1]), "west": ("leg", [2, 0, 10, 1]),
        },
    ))
    # 3D Butcher's Cleaver embedded into the right side of the chopping block at -22.5 deg!
    cleaver_rot = {"origin": [11.0, 15.5, 8.0], "axis": "y", "angle": -22.5}
    # Broad steel cleaver blade.
    els.append(box(
        (10.6, 15.0, 4.0), (11.4, 18.75, 9.5),
        {
            "east": ("iron", [0, 0, 16, 16]), "west": ("iron", [0, 0, 16, 16]),
            "north": ("iron", [0, 0, 2, 16]), "south": ("iron", [14, 0, 16, 16]),
            "up": ("iron", [0, 0, 16, 3]), "down": ("iron", [0, 13, 16, 16]),
        },
        rotation=cleaver_rot,
    ))
    # Dark wood cleaver handle extending from the upper back of the blade.
    els.append(box(
        (10.35, 17.5, 9.5), (11.65, 18.85, 13.75),
        all_faces("leg", [2, 2, 10, 5]),
        rotation=cleaver_rot,
    ))

    put_json(f"assets/{NS}/models/block/butcher_table.json", {
        "parent": "minecraft:block/block",
        "textures": {
            "top": f"{NS}:block/butcher_table_top",
            "side": f"{NS}:block/butcher_table_side",
            "leg": f"{NS}:block/butcher_table_leg",
            "iron": f"{NS}:block/butcher_table_iron",
            "particle": f"{NS}:block/butcher_table_top",
        },
        "display": {
            **STD_DISPLAY,
            "gui": {"rotation": [30, 135, 0], "translation": [0, -0.75, 0], "scale": [0.58, 0.58, 0.58]},
        },
        "elements": els,
    })

    put_json(f"data/{NS}/sunrise/block/butcher_table.json", {
        "template": "minecraft:white_glazed_terracotta",
        "properties": {
            "hardness": 2.0,
            "explosion_resistance": 3.0,
            "sounds": "minecraft:oak_planks",
            "occludes": False,
        },
        "shapes": {
            "default": [
                [0.0, 0.6875, 0.0, 1.0, 0.96875, 1.0],
                [0.0625, 0.0, 0.0625, 0.9375, 0.6875, 0.9375],
            ]
        },
    })


# ---------------------------------------------------------------------------
# #205: Rice Bowl layered item model (layer0 vanilla bowl + layer1 our rice)
# ---------------------------------------------------------------------------

def draw_rice_overlay():
    """Original 16x16 RGBA steamed-rice mound aligned to vanilla minecraft:item/bowl opening.
    No vanilla pixels: transparent everywhere outside the rice mound.
    """
    # Exact pixel map aligned to vanilla bowl opening (rows 5..9 rim/cavity):
    # W=bright white highlight, w=warm rice mid, s=shaded rice grain, o=soft outline, g=scallion herb
    rows = [
        "................",  # 0
        "................",  # 1
        "................",  # 2
        "......oooo......",  # 3
        ".....oWWwwo.....",  # 4
        "....oWWwwWso....",  # 5
        "....WWwwWwsW....",  # 6
        "...wWwwggwwss...",  # 7
        "...wwswwgwsss...",  # 8
        ".....ssssss.....",  # 9
        "................",  # 10
        "................",  # 11
        "................",  # 12
        "................",  # 13
        "................",  # 14
        "................",  # 15
    ]
    pal = {
        "W": (252, 250, 244, 255),
        "w": (236, 231, 218, 255),
        "s": (204, 196, 178, 255),
        "o": (162, 152, 136, 255),
        "g": (96, 156, 62, 255),
    }
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch in pal:
                px[x, y] = pal[ch]
    return img


def build_rice_bowl():
    save_tex("item", "rice_bowl", draw_rice_overlay())
    put_json(f"assets/{NS}/models/item/rice_bowl.json", {
        "parent": "minecraft:item/generated",
        "textures": {
            "layer0": "minecraft:item/bowl",
            "layer1": f"{NS}:item/rice_bowl",
        },
    })


def main():
    fix_hut_models()
    build_chair()
    build_icebox()
    build_butcher_table()
    build_rice_bowl()
    print("Art batch generated successfully.")


if __name__ == "__main__":
    main()
