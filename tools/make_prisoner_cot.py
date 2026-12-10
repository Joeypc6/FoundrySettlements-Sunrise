"""Generator for the 1x2 Prisoner's Cot (#202): textures, head/foot 3D models,
whole-cot 3D item model, blockstate, Sunrise bed block definition, loot table,
#minecraft:beds tag, and, given the vanilla assets/minecraft folder as argument, a preview contact sheet.
"""
import json
import math
import os
import random
import sys
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"

FACINGS = {"north": 0, "east": 1, "south": 2, "west": 3}

ITEM_DISPLAY = {
    "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28, 0.28, 0.28]},
    "thirdperson_lefthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28, 0.28, 0.28]},
    "firstperson_righthand": {"rotation": [0, 45, 0], "translation": [0, 1.5, 0], "scale": [0.3, 0.3, 0.3]},
    "firstperson_lefthand": {"rotation": [0, 225, 0], "translation": [0, 1.5, 0], "scale": [0.3, 0.3, 0.3]},
    "ground": {"translation": [0, 3, 0], "scale": [0.2, 0.2, 0.2]},
    "gui": {"rotation": [30, 225, 0], "translation": [0, 1.5, 0], "scale": [0.43, 0.43, 0.43]},
    "fixed": {"rotation": [0, 90, 0], "translation": [0, 1, 0], "scale": [0.38, 0.38, 0.38]},
    "on_shelf": {"rotation": [0, 180, 0], "scale": [0.5, 0.5, 0.5]},
}


def clamp(v):
    return max(0, min(255, int(round(v))))


def shade(rgb, k):
    return (clamp(rgb[0] * k), clamp(rgb[1] * k), clamp(rgb[2] * k))


def put_json(rel_path, data):
    path = os.path.join(ROOT, rel_path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    newline = "\n"
    if os.path.exists(path):
        with open(path, "rb") as f:
            if b"\r\n" in f.read():
                newline = "\r\n"
    with open(path, "w", encoding="utf-8", newline=newline) as f:
        f.write(json.dumps(data, indent=2) + "\n")


def save_tex(name, img):
    path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path)


def box(lo, hi, faces, allow_cull=True):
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
        if allow_cull and edge.get(side):
            f["cullface"] = side
        out[side] = f
    return {"from": list(lo), "to": list(hi), "faces": out}


def all_faces(key, uv=None):
    spec = (key, uv) if uv is not None else key
    return {s: spec for s in ("north", "south", "east", "west", "up", "down")}


def rotate_box(b, q):
    x1, y1, z1, x2, y2, z2 = b
    for _ in range(q):
        x1, z1, x2, z2 = 16 - z2, x1, 16 - z1, x2
    return [round(v / 16.0, 4) for v in (x1, y1, z1, x2, y2, z2)]


# Textures (16x16 Foundry vanilla-style)

def draw_prison_wood():
    rnd = random.Random(2021)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    base = (106, 78, 52)
    dark = (74, 53, 35)
    for y in range(16):
        plank_seam = y in (0, 8)
        row_tone = 0.94 if y < 8 else 1.03
        for x in range(16):
            grain = 1.0 + 0.08 * math.sin((x + (y // 8) * 5) * 0.7)
            knot = 0.78 if (x in (5, 6) and y in (3, 4)) or (x in (11, 12) and y in (12, 13)) else 1.0
            c = dark if plank_seam else base
            px[x, y] = shade(c, row_tone * grain * knot * rnd.uniform(0.94, 1.06))
    return img


def draw_prison_iron():
    rnd = random.Random(2022)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    base = (68, 72, 78)
    for y in range(16):
        for x in range(16):
            rivet = (x in (3, 12) and y in (3, 12))
            bevel = 1.16 if (x == 0 or y == 0) else (0.76 if (x == 15 or y == 15) else 1.0)
            k = (1.32 if rivet else bevel) * rnd.uniform(0.94, 1.06)
            px[x, y] = shade(base, k)
    return img


def draw_mattress():
    rnd = random.Random(2023)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    hemp = (188, 174, 144)
    stripe = (158, 144, 118)
    seam = (132, 118, 94)
    for y in range(16):
        for x in range(16):
            edge = x in (0, 15) or y in (0, 15)
            tick = x % 4 == 1
            weave = 1.04 if (x + y) % 2 == 0 else 0.96
            c = seam if edge else (stripe if tick else hemp)
            px[x, y] = shade(c, weave * rnd.uniform(0.95, 1.05))
    return img


def draw_blanket():
    rnd = random.Random(2024)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    wool = (104, 108, 114)
    band = (82, 86, 92)
    hem = (128, 130, 134)
    for y in range(16):
        for x in range(16):
            is_hem = y in (1, 14)
            is_band = y in (2, 13) or x in (0, 15)
            weave = 1.05 if (x + y) % 2 == 0 else 0.95
            c = hem if is_hem else (band if is_band else wool)
            px[x, y] = shade(c, weave * rnd.uniform(0.94, 1.06))
    return img


def draw_pillow():
    rnd = random.Random(2025)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    linen = (212, 204, 188)
    edge_c = (168, 158, 142)
    for y in range(16):
        for x in range(16):
            dx = abs(x - 7.5) / 7.5
            dy = abs(y - 7.5) / 7.5
            puff = 1.08 - 0.18 * (dx * dx + dy * dy)
            edge = x in (0, 15) or y in (0, 15)
            c = edge_c if edge else linen
            px[x, y] = shade(c, puff * rnd.uniform(0.97, 1.03))
    return img


# 3D Geometry (facing=north: head at z=0..16 with headboard at z=0.5, foot at z=0..16 with footboard at z=15.5)

def head_elements(z_off=0.0, allow_cull=True):
    def p(x1, y1, z1, x2, y2, z2):
        return [x1, y1, z1 + z_off], [x2, y2, z2 + z_off]

    els = [
        # Head corner posts
        box(*p(1, 0, 0.5, 3, 12.5, 2.5), all_faces("wood", [0, 0, 4, 16]), allow_cull=allow_cull),
        box(*p(13, 0, 0.5, 15, 12.5, 2.5), all_faces("wood", [4, 0, 8, 16]), allow_cull=allow_cull),
        # Wrought-iron corner brackets
        box(*p(0.8, 3.2, 0.3, 3.2, 5.8, 2.7), all_faces("iron", [0, 0, 16, 16]), allow_cull=allow_cull),
        box(*p(12.8, 3.2, 0.3, 15.2, 5.8, 2.7), all_faces("iron", [0, 0, 16, 16]), allow_cull=allow_cull),
        # Headboard top rail & lower crossbar
        box(*p(3, 9.5, 0.75, 13, 11.5, 2.25), all_faces("wood", [0, 0, 16, 6]), allow_cull=allow_cull),
        box(*p(3, 3.5, 0.75, 13, 5.5, 2.25), all_faces("wood", [0, 8, 16, 14]), allow_cull=allow_cull),
        # Three vertical headboard slats
        box(*p(4.4, 5.5, 1.0, 5.6, 9.5, 2.0), all_faces("wood", [2, 0, 5, 10]), allow_cull=allow_cull),
        box(*p(7.4, 5.5, 1.0, 8.6, 9.5, 2.0), all_faces("wood", [6, 0, 9, 10]), allow_cull=allow_cull),
        box(*p(10.4, 5.5, 1.0, 11.6, 9.5, 2.0), all_faces("wood", [10, 0, 13, 10]), allow_cull=allow_cull),
        # Low wooden side rails running to seam (z=16)
        box(*p(1, 3.5, 2.5, 2.5, 5.5, 16), {
            "west": ("wood", [0, 0, 16, 4]), "east": ("wood", [0, 0, 16, 4]),
            "up": ("wood", [0, 0, 16, 3]), "down": ("wood", [0, 0, 16, 3]),
            "north": ("wood", [0, 0, 3, 4]),
        }, allow_cull=allow_cull),
        box(*p(13.5, 3.5, 2.5, 15, 5.5, 16), {
            "west": ("wood", [0, 8, 16, 12]), "east": ("wood", [0, 8, 16, 12]),
            "up": ("wood", [0, 8, 16, 11]), "down": ("wood", [0, 8, 16, 11]),
            "north": ("wood", [0, 8, 3, 12]),
        }, allow_cull=allow_cull),
        # Slatted under-frame board
        box(*p(2.5, 4.0, 2.5, 13.5, 5.0, 16), {
            "up": ("wood", [0, 0, 16, 16]), "down": ("wood", [0, 0, 16, 16]),
        }, allow_cull=allow_cull),
        # Thin hemp mattress
        box(*p(2.0, 5.0, 2.5, 14.0, 7.25, 16), {
            "up": ("mattress", [0, 0, 16, 16]), "down": ("mattress", [0, 0, 16, 16]),
            "west": ("mattress", [0, 0, 16, 4]), "east": ("mattress", [0, 0, 16, 4]),
            "north": ("mattress", [0, 0, 16, 4]),
        }, allow_cull=allow_cull),
        # Flat linen pillow
        box(*p(3.25, 7.25, 3.25, 12.75, 8.75, 8.25), all_faces("pillow", [0, 0, 16, 16]), allow_cull=allow_cull),
        # Folded-back cuff of blanket
        box(*p(1.75, 7.1, 9.75, 14.25, 8.0, 11.5), all_faces("pillow", [0, 4, 16, 12]), allow_cull=allow_cull),
        # Coarse wool blanket continuing seamlessly across z=16 onto foot half
        box(*p(1.75, 6.75, 11.25, 14.25, 7.85, 16), {
            "up": ("blanket", [0, 0, 16, 8]), "west": ("blanket", [0, 0, 8, 3]),
            "east": ("blanket", [0, 0, 8, 3]), "north": ("blanket", [0, 0, 16, 3]),
            "down": ("blanket", [0, 0, 16, 8]),
        }, allow_cull=allow_cull),
    ]
    return els


def foot_elements(z_off=0.0, allow_cull=True):
    def p(x1, y1, z1, x2, y2, z2):
        return [x1, y1, z1 + z_off], [x2, y2, z2 + z_off]

    els = [
        # Lower foot corner posts
        box(*p(1, 0, 13.5, 3, 8.25, 15.5), all_faces("wood", [0, 0, 4, 12]), allow_cull=allow_cull),
        box(*p(13, 0, 13.5, 15, 8.25, 15.5), all_faces("wood", [4, 0, 8, 12]), allow_cull=allow_cull),
        # Wrought-iron foot brackets
        box(*p(0.8, 3.2, 13.3, 3.2, 5.8, 15.7), all_faces("iron", [0, 0, 16, 16]), allow_cull=allow_cull),
        box(*p(12.8, 3.2, 13.3, 15.2, 5.8, 15.7), all_faces("iron", [0, 0, 16, 16]), allow_cull=allow_cull),
        # Low footboard rail + upper thin bar
        box(*p(3, 3.5, 13.75, 13, 5.5, 15.25), all_faces("wood", [0, 8, 16, 14]), allow_cull=allow_cull),
        box(*p(3, 6.5, 14.0, 13, 7.6, 15.0), all_faces("wood", [0, 0, 16, 4]), allow_cull=allow_cull),
        # Low wooden side rails from seam (z=0) to foot posts
        box(*p(1, 3.5, 0, 2.5, 5.5, 13.5), {
            "west": ("wood", [0, 0, 16, 4]), "east": ("wood", [0, 0, 16, 4]),
            "up": ("wood", [0, 0, 16, 3]), "down": ("wood", [0, 0, 16, 3]),
            "south": ("wood", [0, 0, 3, 4]),
        }, allow_cull=allow_cull),
        box(*p(13.5, 3.5, 0, 15, 5.5, 13.5), {
            "west": ("wood", [0, 8, 16, 12]), "east": ("wood", [0, 8, 16, 12]),
            "up": ("wood", [0, 8, 16, 11]), "down": ("wood", [0, 8, 16, 11]),
            "south": ("wood", [0, 8, 3, 12]),
        }, allow_cull=allow_cull),
        # Under-frame
        box(*p(2.5, 4.0, 0, 13.5, 5.0, 13.5), {
            "up": ("wood", [0, 0, 16, 16]), "down": ("wood", [0, 0, 16, 16]),
        }, allow_cull=allow_cull),
        # Thin hemp mattress
        box(*p(2.0, 5.0, 0, 14.0, 7.25, 13.5), {
            "up": ("mattress", [0, 0, 16, 16]), "down": ("mattress", [0, 0, 16, 16]),
            "west": ("mattress", [0, 0, 16, 4]), "east": ("mattress", [0, 0, 16, 4]),
            "south": ("mattress", [0, 0, 16, 4]),
        }, allow_cull=allow_cull),
        # Coarse wool blanket tucked near footboard
        box(*p(1.75, 6.75, 0, 14.25, 7.85, 12.75), {
            "up": ("blanket", [0, 0, 16, 16]), "west": ("blanket", [0, 0, 16, 3]),
            "east": ("blanket", [0, 0, 16, 3]), "south": ("blanket", [0, 0, 16, 3]),
            "down": ("blanket", [0, 0, 16, 16]),
        }, allow_cull=allow_cull),
    ]
    return els


TEXTURES = {
    "wood": f"{NS}:block/prison_wood",
    "iron": f"{NS}:block/prison_iron",
    "mattress": f"{NS}:block/prisoner_mattress",
    "blanket": f"{NS}:block/prisoner_blanket",
    "pillow": f"{NS}:block/prisoner_pillow",
    "particle": f"{NS}:block/prisoner_blanket",
}


# Simple orthographic 3D preview renderer for docs/art/prisoner-cot-202.png

def render_iso(elements, tex_map, size=240, yaw_deg=225, pitch_deg=30, scale=5.0, center=(8.0, 5.5, 8.0)):
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    canvas = img.load()
    depth_buffer = [-math.inf] * (size * size)
    textures = {key: image.convert('RGBA').load() for key, image in tex_map.items()}
    yaw = math.radians(yaw_deg)
    pitch = math.radians(pitch_deg)
    cy, sy = math.cos(yaw), math.sin(yaw)
    cp, sp = math.cos(pitch), math.sin(pitch)

    def proj(x, y, z):
        dx, dy, dz = x - center[0], y - center[1], z - center[2]
        rx = dx * cy - dz * sy
        rz = dx * sy + dz * cy
        ry = dy * cp - rz * sp
        depth = dy * sp + rz * cp
        sx = size * 0.5 + rx * scale
        sy_ = size * 0.52 - ry * scale
        return sx, sy_, depth

    face_defs = {
        "up":    lambda a, b: ([(a[0], b[1], a[2]), (b[0], b[1], a[2]), (b[0], b[1], b[2]), (a[0], b[1], b[2])], (0, 1, 0), 1.06),
        "down":  lambda a, b: ([(a[0], a[1], b[2]), (b[0], a[1], b[2]), (b[0], a[1], a[2]), (a[0], a[1], a[2])], (0, -1, 0), 0.55),
        "north": lambda a, b: ([(b[0], b[1], a[2]), (a[0], b[1], a[2]), (a[0], a[1], a[2]), (b[0], a[1], a[2])], (0, 0, -1), 0.86),
        "south": lambda a, b: ([(a[0], b[1], b[2]), (b[0], b[1], b[2]), (b[0], a[1], b[2]), (a[0], a[1], b[2])], (0, 0, 1), 0.82),
        "west":  lambda a, b: ([(a[0], b[1], a[2]), (a[0], b[1], b[2]), (a[0], a[1], b[2]), (a[0], a[1], a[2])], (-1, 0, 0), 0.72),
        "east":  lambda a, b: ([(b[0], b[1], b[2]), (b[0], b[1], a[2]), (b[0], a[1], a[2]), (b[0], a[1], b[2])], (1, 0, 0), 0.92),
    }

    for el in elements:
        a, b = el["from"], el["to"]
        for side, spec in el["faces"].items():
            verts, normal, light = face_defs[side](a, b)
            # Back-face cull in camera space (camera looks toward -depth)
            nx, ny, nz = normal
            rnx = nx * cy - nz * sy
            rnz = nx * sy + nz * cy
            ndepth = ny * sp + rnz * cp
            if ndepth <= -0.001:
                continue
            points = [proj(*v) for v in verts]
            x0, y0, d0 = points[0]
            ex, ey, ed = (points[1][axis] - points[0][axis] for axis in range(3))
            fx, fy, fd = (points[3][axis] - points[0][axis] for axis in range(3))
            det = ex * fy - ey * fx
            if abs(det) < 1e-8:
                continue
            x_start = max(0, math.floor(min(p[0] for p in points)))
            x_end = min(size, math.ceil(max(p[0] for p in points)))
            y_start = max(0, math.floor(min(p[1] for p in points)))
            y_end = min(size, math.ceil(max(p[1] for p in points)))
            tex = textures[spec["texture"].lstrip("#")]
            u0, v0, u1, v1 = spec.get("uv", [0, 0, 16, 16])
            uvs = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
            turn = spec.get("rotation", 0) // 90
            uvs = [uvs[(i - turn) % 4] for i in range(4)]
            (u, v), (ue, ve), _, (uf, vf) = uvs

            # Per-pixel depth keeps nearby layers and narrow straps from
            # swapping order when their face centres differ in depth.
            for y in range(y_start, y_end):
                dy = y + 0.5 - y0
                for x in range(x_start, x_end):
                    dx = x + 0.5 - x0
                    s = (dx * fy - dy * fx) / det
                    t = (ex * dy - ey * dx) / det
                    if not (0 <= s <= 1 and 0 <= t <= 1):
                        continue
                    depth = d0 + ed * s + fd * t
                    idx = y * size + x
                    if depth <= depth_buffer[idx]:
                        continue
                    tx = min(15, max(0, int(u + (ue - u) * s + (uf - u) * t)))
                    ty = min(15, max(0, int(v + (ve - v) * s + (vf - v) * t)))
                    pixel = tex[tx, ty]
                    if pixel[3] == 0:
                        continue
                    depth_buffer[idx] = depth
                    canvas[x, y] = shade(pixel[:3], light) + (pixel[3],)
    return img


def vanilla_bed(assets):
    def model(name):
        with open(os.path.join(assets, "models", name + ".json"), encoding="utf-8") as f:
            data = json.load(f)
        parent = data.get("parent", "").removeprefix("minecraft:")
        base = model(parent) if parent else {"textures": {}, "elements": []}
        return {"textures": {**base["textures"], **data.get("textures", {})}, "elements": data.get("elements", base["elements"])}

    elements, textures = [], {}
    for part, z_off in (("head", -8.0), ("foot", 8.0)):
        m = model(f"block/red_bed_{part}")
        for name, ref in m["textures"].items():
            while ref.startswith("#"):
                ref = m["textures"][ref[1:]]
            path = os.path.join(assets, "textures", ref.removeprefix("minecraft:") + ".png")
            textures[f"{part}_{name}"] = Image.open(path).convert("RGBA")
        for el in m["elements"]:
            a, b = el["from"], el["to"]
            faces = {side: {**spec, "texture": f"#{part}_{spec['texture'][1:]}"} for side, spec in el["faces"].items()}
            elements.append({"from": [a[0], a[1], a[2] + z_off], "to": [b[0], b[1], b[2] + z_off], "faces": faces})
    return elements, textures


def build_contact_sheet(tex_map, assets):
    sheet = Image.new("RGBA", (820, 640), (34, 36, 42, 255))
    draw = ImageDraw.Draw(sheet)

    draw.text((20, 12), "Prisoner's Cot (#202) - 1x2 Bed Model & Whole-Cot Item Icon", fill=(235, 235, 240, 255))

    whole_els = head_elements(z_off=-8.0, allow_cull=False) + foot_elements(z_off=8.0, allow_cull=False)

    # Panel 1: 3/4 Front-Left (Head -> Foot)
    p1 = render_iso(whole_els, tex_map, size=240, yaw_deg=225, pitch_deg=30, scale=5.2, center=(8.0, 5.5, 8.0))
    draw.rectangle([18, 40, 262, 284], fill=(48, 52, 60, 255), outline=(90, 96, 110, 255))
    sheet.alpha_composite(p1, (20, 42))
    draw.text((48, 290), "3/4 Iso (Head -> Foot)", fill=(205, 210, 220, 255))

    # Panel 2: 3/4 Rear-Right (Foot -> Head)
    p2 = render_iso(whole_els, tex_map, size=240, yaw_deg=45, pitch_deg=28, scale=5.2, center=(8.0, 5.5, 8.0))
    draw.rectangle([280, 40, 524, 284], fill=(48, 52, 60, 255), outline=(90, 96, 110, 255))
    sheet.alpha_composite(p2, (282, 42))
    draw.text((314, 290), "3/4 Iso (Foot -> Head)", fill=(205, 210, 220, 255))

    # Panel 3: Inventory slot icon preview
    slot_x, slot_y = 560, 60
    draw.rectangle([slot_x, slot_y, slot_x + 128, slot_y + 128], fill=(139, 139, 139, 255), outline=(55, 55, 55, 255), width=4)
    icon = render_iso(whole_els, tex_map, size=120, yaw_deg=225, pitch_deg=30, scale=2.7, center=(8.0, 5.5, 8.0))
    sheet.alpha_composite(icon, (slot_x + 4, slot_y + 4))
    draw.text((slot_x + 8, slot_y + 136), "Item Slot (Whole Cot)", fill=(205, 210, 220, 255))

    # Swatches of the 5 textures
    draw.text((560, 224), "16x16 Textures:", fill=(205, 210, 220, 255))
    names = ["wood", "iron", "mattress", "blanket", "pillow"]
    for idx, k in enumerate(names):
        tx = 545 + idx * 54
        ty = 246
        sw = tex_map[k].resize((40, 40), Image.NEAREST).convert("RGBA")
        sheet.alpha_composite(sw, (tx, ty))
        draw.rectangle([tx, ty, tx + 40, ty + 40], outline=(110, 115, 125, 255))
        draw.text((tx, ty + 44), k, fill=(180, 185, 195, 255))

    bed, bed_tex = vanilla_bed(assets)
    draw.text((20, 330), "Vanilla red bed, same camera and scale (for comparison)", fill=(235, 235, 240, 255))
    for x, yaw, pitch in ((18, 225, 30), (280, 45, 28)):
        draw.rectangle([x, 354, x + 244, 598], fill=(48, 52, 60, 255), outline=(90, 96, 110, 255))
        sheet.alpha_composite(render_iso(bed, bed_tex, size=240, yaw_deg=yaw, pitch_deg=pitch, scale=5.2, center=(8.0, 5.5, 8.0)), (x + 2, 356))
    draw.rectangle([560, 374, 688, 502], fill=(139, 139, 139, 255), outline=(55, 55, 55, 255), width=4)
    sheet.alpha_composite(render_iso(bed, bed_tex, size=120, yaw_deg=225, pitch_deg=30, scale=2.7, center=(8.0, 5.5, 8.0)), (564, 378))

    out_path = os.path.join(ROOT, "docs", "art", "prisoner-cot-202.png")
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    sheet.save(out_path)
    print(f"Saved preview: {out_path}")


def main():
    tex_map = {
        "wood": draw_prison_wood(),
        "iron": draw_prison_iron(),
        "mattress": draw_mattress(),
        "blanket": draw_blanket(),
        "pillow": draw_pillow(),
    }
    save_tex("prison_wood", tex_map["wood"])
    save_tex("prison_iron", tex_map["iron"])
    save_tex("prisoner_mattress", tex_map["mattress"])
    save_tex("prisoner_blanket", tex_map["blanket"])
    save_tex("prisoner_pillow", tex_map["pillow"])

    # Block models: head & foot
    put_json(f"assets/{NS}/models/block/prisoner_cot_head.json", {
        "parent": "minecraft:block/block",
        "textures": TEXTURES,
        "elements": head_elements(),
    })
    put_json(f"assets/{NS}/models/block/prisoner_cot_foot.json", {
        "parent": "minecraft:block/block",
        "textures": TEXTURES,
        "elements": foot_elements(),
    })

    # Whole-cot 3D item model (spans z = -8..24, centered at z=8)
    put_json(f"assets/{NS}/models/item/prisoner_cot.json", {
        "parent": "minecraft:block/block",
        "textures": TEXTURES,
        "display": ITEM_DISPLAY,
        "elements": head_elements(z_off=-8.0, allow_cull=False) + foot_elements(z_off=8.0, allow_cull=False),
    })

    # Item definition points to whole-cot item model
    put_json(f"assets/{NS}/items/prisoner_cot.json", {
        "model": {
            "type": "minecraft:model",
            "model": f"{NS}:item/prisoner_cot",
        }
    })

    # Blockstate: 8 facing x part variants
    variants = {}
    for facing, q in FACINGS.items():
        for part in ("head", "foot"):
            entry = {"model": f"{NS}:block/prisoner_cot_{part}"}
            if q:
                entry["y"] = 90 * q
            variants[f"facing={facing},part={part}"] = entry
    put_json(f"assets/{NS}/blockstates/prisoner_cot.json", {"variants": variants})

    # Sunrise block definition: white_bed template + MODEL render_shape + matched shapes
    head_boxes_north = [
        (1, 0, 0.5, 15, 8.75, 16),
        (1, 0, 0.5, 15, 12.5, 2.5),
    ]
    foot_boxes_north = [
        (1, 0, 0, 15, 8.25, 15.5),
    ]
    shapes = {}
    for facing, q in FACINGS.items():
        shapes[f"{facing},head"] = [rotate_box(b, q) for b in head_boxes_north]
        shapes[f"{facing},foot"] = [rotate_box(b, q) for b in foot_boxes_north]

    put_json(f"data/{NS}/sunrise/block/prisoner_cot.json", {
        "template": "minecraft:white_bed",
        "properties": {
            "hardness": 1.0,
            "explosion_resistance": 3.0,
            "sounds": "minecraft:white_wool",
            "ignited_by_lava": True,
            "occludes": False,
            "render_shape": "MODEL",
        },
        "shapes": {
            "properties": ["facing", "part"],
            "values": shapes,
        },
    })

    # Loot table: drop 1 cot when the head half is broken (like vanilla beds)
    put_json(f"data/{NS}/loot_table/blocks/prisoner_cot.json", {
        "type": "minecraft:block",
        "pools": [{
            "rolls": 1,
            "entries": [{
                "type": "minecraft:item",
                "name": f"{NS}:prisoner_cot",
                "conditions": [{
                    "condition": "minecraft:block_state_property",
                    "block": f"{NS}:prisoner_cot",
                    "properties": {"part": "head"},
                }],
            }],
            "conditions": [{"condition": "minecraft:survives_explosion"}],
        }],
        "random_sequence": f"{NS}:blocks/prisoner_cot",
    })

    # #minecraft:beds tag so LivingEntity.getBedOrientation / startSleeping work
    put_json("data/minecraft/tags/block/beds.json", {
        "replace": False,
        "values": [f"{NS}:prisoner_cot"],
    })

    if len(sys.argv) > 1:
        build_contact_sheet(tex_map, sys.argv[1])
    else:
        print("Contact sheet skipped: pass the vanilla assets/minecraft folder to rebuild it.")
    print("Prisoner's Cot (#202) assets generated successfully.")


if __name__ == "__main__":
    main()
