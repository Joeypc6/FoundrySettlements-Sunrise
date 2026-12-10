"""Generate shaped power-machine models with deterministic 16x16 fabrication-grey materials; no ImageGen prompts or credits are used."""
import json
import math
import os
import sys
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"


def put(relative, value):
    path = os.path.join(ROOT, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def part(lo, hi, material, face_overrides=None):
    w, h, d = hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]
    sizes = {"north": (w, h), "south": (w, h), "east": (d, h), "west": (d, h), "up": (w, d), "down": (w, d)}
    faces = {side: material for side in sizes}
    faces.update(face_overrides or {})
    result = {}
    for side, value in faces.items():
        key, uv = value if isinstance(value, tuple) else (value, (0, 0, *sizes[side]))
        result[side] = {"texture": f"#{key}", "uv": list(uv)}
    return {"from": lo, "to": hi, "faces": result}


# Texture coordinates for north/east/down have the opposite orientation
# along one axis from their south/west/up counterparts.
FACE_AXES = {
    "north": (2, 0, 0, -1, 1, -1),
    "south": (2, 1, 0, 1, 1, -1),
    "west": (0, 0, 2, 1, 1, -1),
    "east": (0, 1, 2, -1, 1, -1),
    "down": (1, 0, 0, 1, 2, -1),
    "up": (1, 1, 0, 1, 2, 1),
}


def subtract_box(box, cutter):
    """Return disjoint pieces of box outside cutter, in axis order."""
    lo, hi = box
    cut_lo = [max(a, b) for a, b in zip(lo, cutter[0])]
    cut_hi = [min(a, b) for a, b in zip(hi, cutter[1])]
    if any(a >= b for a, b in zip(cut_lo, cut_hi)):
        return [box]

    pieces = []
    lo, hi = list(lo), list(hi)
    for axis in range(3):
        if lo[axis] < cut_lo[axis]:
            end = hi.copy()
            end[axis] = cut_lo[axis]
            pieces.append((lo.copy(), end))
            lo[axis] = cut_lo[axis]
        if cut_hi[axis] < hi[axis]:
            start = lo.copy()
            start[axis] = cut_hi[axis]
            pieces.append((start, hi.copy()))
            hi[axis] = cut_hi[axis]
    return pieces


def clipped_uv(bounds, original, axis, direction, start, end):
    length = original[1][axis] - original[0][axis]
    if direction > 0:
        offsets = [bound[axis] - original[0][axis] for bound in bounds]
    else:
        offsets = [original[1][axis] - bound[axis] for bound in reversed(bounds)]
    return [round(start + (end - start) * offset / length, 6) for offset in offsets]


def clip_faces(element, bounds):
    """Keep only original surfaces and preserve their texture positions."""
    original = (element["from"], element["to"])
    faces = {}
    for side, face in element["faces"].items():
        normal, plane, u_axis, u_dir, v_axis, v_dir = FACE_AXES[side]
        if bounds[plane][normal] != original[plane][normal]:
            continue
        u0, v0, u1, v1 = face["uv"]
        u = clipped_uv(bounds, original, u_axis, u_dir, u0, u1)
        v = clipped_uv(bounds, original, v_axis, v_dir, v0, v1)
        faces[side] = {**face, "uv": [u[0], v[0], u[1], v[1]]}
    return faces


def disjoint_cuboids(elements):
    """Split early structural parts around later details without changing their union."""
    cutters = []
    output = []
    for element in reversed(elements):
        box = (element["from"], element["to"])
        pieces = [box]
        for cutter in cutters:
            pieces = [piece for bounds in pieces for piece in subtract_box(bounds, cutter)]
        cutters.append(box)
        output.extend({"from": lo, "to": hi, "faces": clip_faces(element, (lo, hi))}
                      for lo, hi in pieces)
    return output


def fabrication_textures():
    names = ("steel", "iron", "drawers", "board", "top", "lamp", "light", "copper", "ceramic", "brass", "transformer_frame", "transformer_copper", "heat_glow")
    return {name: f"{NS}:block/power_machine_{name}" for name in names} | {
        "particle": f"{NS}:block/power_machine_steel"}


def make_metal(base, seed):
    image = Image.new("RGB", (16, 16))
    pixels = image.load()
    for y in range(16):
        for x in range(16):
            variation = 1 + 0.025 * math.sin((y + seed) * 0.42) + 0.008 * math.cos((x + seed) * 0.55)
            if x in (0, 15) or y in (0, 15):
                variation *= 0.84
            pixels[x, y] = tuple(max(0, min(255, round(channel * variation))) for channel in base)
    return image


def make_solar_cells():
    image = Image.new("RGB", (16, 16), (53, 65, 71))
    pixels = image.load()
    for row in range(3):
        for column in range(3):
            for y in range(1 + row * 5, 5 + row * 5):
                for x in range(1 + column * 5, 5 + column * 5):
                    tone = 1.0 + 0.035 * math.sin((x + row * 3) * 0.8 + (y + column) * 0.35)
                    pixels[x, y] = tuple(round(channel * tone) for channel in (79, 96, 103))
    return image


def write_materials():
    materials = {"steel": ((92, 98, 106), 13), "iron": ((68, 72, 78), 17),
                 "drawers": ((48, 52, 58), 19), "board": ((82, 87, 94), 23),
                 "top": ((99, 105, 112), 29), "lamp": ((48, 52, 58), 31),
                 "light": ((92, 98, 106), 37), "copper": ((143, 93, 58), 41),
                 "ceramic": ((194, 181, 151), 43), "brass": ((154, 119, 57), 47),
                 "transformer_frame": ((104, 110, 118), 53), "transformer_copper": ((181, 111, 62), 59),
                 "heat_glow": ((190, 113, 55), 61)}
    for name, (base, seed) in materials.items():
        path = os.path.join(ROOT, "assets", NS, "textures", "block", f"power_machine_{name}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        make_metal(base, seed).save(path)
    Image.new("RGB", (16, 16), (169, 164, 148)).save(
        os.path.join(ROOT, "assets", NS, "textures", "block", "power_machine_freezer_enamel.png"))
    make_solar_cells().save(os.path.join(ROOT, "assets", NS, "textures", "block", "solar_panel_ulv_top.png"))


def transformer_parts(tier):
    count = {"transformer_ulv_lv": 1, "transformer_lv_mv": 2, "transformer_mv_hv": 3}[tier]
    elements = [
        part([1, 0, 2], [5, 1, 5], "transformer_frame"), part([11, 0, 2], [15, 1, 5], "transformer_frame"),
        part([1, 0, 11], [5, 1, 14], "transformer_frame"), part([11, 0, 11], [15, 1, 14], "transformer_frame"),
        part([2, 1, 2], [14, 2.5, 14], "transformer_frame"),
        part([4.8, 2.5, 6.8], [6.3, 12.5, 9.2], "transformer_frame"),
        part([9.7, 2.5, 6.8], [11.2, 12.5, 9.2], "transformer_frame"),
        part([3.5, 12.5, 4], [12.5, 14, 12], "transformer_frame"),
    ]
    coil_levels = (4.0, 7.0, 10.0)
    for y in coil_levels:
        elements.extend((part([3.25, y, 4.5], [12.75, y + 1.8, 5.8], "transformer_copper"),
                         part([3.25, y, 10.2], [12.75, y + 1.8, 11.5], "transformer_copper"),
                         part([3.25, y, 5.8], [4.55, y + 1.8, 10.2], "transformer_copper"),
                         part([11.45, y, 5.8], [12.75, y + 1.8, 10.2], "transformer_copper")))
    # Opposed north/south cable ports use a brass rim with a visibly smaller high-side opening.
    elements.extend((part([6.5, 7.1, 3.8], [9.5, 8.1, 4.5], "transformer_frame"),
                     part([7, 7.1, 11.5], [9, 8.1, 12.5], "transformer_frame"),
                     part([5.2, 4.6, 2.8], [10.8, 5.3, 3.5], "brass"),
                     part([5.2, 8.7, 2.8], [10.8, 9.4, 3.5], "brass"),
                     part([5.2, 5.3, 2.8], [5.9, 8.7, 3.5], "brass"),
                     part([10.1, 5.3, 2.8], [10.8, 8.7, 3.5], "brass"),
                     part([5.9, 5.3, 3.55], [10.1, 8.7, 3.8], "drawers"),
                     part([6.2, 5.6, 12.5], [9.8, 6.1, 13.2], "brass"),
                     part([6.2, 7.9, 12.5], [9.8, 8.4, 13.2], "brass"),
                     part([6.2, 6.1, 12.5], [6.7, 7.9, 13.2], "brass"),
                     part([9.3, 6.1, 12.5], [9.8, 7.9, 13.2], "brass"),
                     part([6.7, 6.1, 13.25], [9.3, 7.9, 13.5], "drawers")))
    for x in (5.1, 7.55, 10.0)[:count]:
        elements.extend((part([x, 14, 6], [x + 1.6, 14.65, 10], "ceramic"),
                         part([x + 0.15, 14.65, 6.3], [x + 1.45, 15.3, 9.7], "ceramic"),
                         part([x + 0.3, 15.3, 6.6], [x + 1.3, 15.8, 9.4], "ceramic"),
                         part([x + 0.35, 15.8, 7.25], [x + 1.25, 16, 8.75], "brass")))
    return elements


def transformer_shapes(tier):
    return [[coordinate / 16 for coordinate in (*element["from"], *element["to"])]
            for element in disjoint_cuboids(transformer_parts(tier))]


def transformer_sheet(path):
    from PIL import Image, ImageDraw
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import make_prisoner_cot as cot

    names = ("transformer_ulv_lv", "transformer_lv_mv", "transformer_mv_hv")
    gray = (139, 139, 139, 255)
    sheet = Image.new("RGBA", (790, 660), gray)
    draw = ImageDraw.Draw(sheet)
    draw.text((18, 12), "Transformer frames · front / back · fabrication furniture scale", fill=(35, 35, 35))
    cot_elements = cot.head_elements(z_off=-8.0, allow_cull=False) + cot.foot_elements(z_off=8.0, allow_cull=False)
    cot_textures = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                    for key, ref in cot.TEXTURES.items()}
    for row, name in enumerate(names):
        config = MACHINES[name]
        machine = model(name, *config)
        textures = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                    for key, ref in machine["textures"].items()}
        y = 42 + row * 202
        draw.text((18, y), name.replace("transformer_", "").upper(), fill=(35, 35, 35))
        for x, label, yaw in ((18, "Front / low side", 180), (210, "Back / high side", 0)):
            draw.text((x, y + 17), label, fill=(45, 45, 45))
            rendered = cot.render_iso(machine["elements"], textures, size=180, yaw_deg=yaw, pitch_deg=14,
                                      scale=5.0, center=(8, 8, 8))
            sheet.alpha_composite(rendered, (x, y + 35))
        draw.text((405, y + 17), "Beside cot", fill=(45, 45, 45))
        rendered_cot = cot.render_iso(cot_elements, cot_textures, size=180, yaw_deg=225, pitch_deg=28,
                                      scale=3.0, center=(8, 5.5, 8))
        sheet.alpha_composite(rendered_cot, (405, y + 35))
        sheet.alpha_composite(cot.render_iso(machine["elements"], textures, size=180, yaw_deg=225, pitch_deg=28,
                                             scale=3.0, center=(8, 8, 8)), (590, y + 35))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.convert("RGB").save(path)


def electric_machine_sheet(path):
    from PIL import Image, ImageDraw
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import make_prisoner_cot as cot

    names = ("electric_freezer", "electric_furnace", "electric_workshop", "rf_converter")
    gray = (139, 139, 139, 255)
    sheet = Image.new("RGBA", (790, 850), gray)
    draw = ImageDraw.Draw(sheet)
    draw.text((16, 12), "Electric machines · front / back · beside cot", fill=(35, 35, 35))
    cot_elements = cot.head_elements(z_off=-8.0, allow_cull=False) + cot.foot_elements(z_off=8.0, allow_cull=False)
    cot_textures = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                    for key, ref in cot.TEXTURES.items()}
    for row, name in enumerate(names):
        config = MACHINES[name]
        machine = model(name, *config)
        textures = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                    for key, ref in machine["textures"].items()}
        y = 42 + row * 200
        draw.text((16, y), name.replace("_", " ").upper(), fill=(35, 35, 35))
        for x, label, yaw in ((14, "Front", 180), (208, "Back", 0)):
            draw.text((x, y + 18), label, fill=(45, 45, 45))
            rendered = cot.render_iso(machine["elements"], textures, size=180, yaw_deg=yaw, pitch_deg=14,
                                      scale=4.8, center=(8, 8, 8))
            sheet.alpha_composite(rendered, (x, y + 32))
        draw.text((406, y + 18), "Beside cot", fill=(45, 45, 45))
        rendered_cot = cot.render_iso(cot_elements, cot_textures, size=180, yaw_deg=225, pitch_deg=28,
                                      scale=3.0, center=(8, 5.5, 8))
        sheet.alpha_composite(rendered_cot, (406, y + 32))
        sheet.alpha_composite(cot.render_iso(machine["elements"], textures, size=180, yaw_deg=225, pitch_deg=28,
                                             scale=3.0, center=(8, 8, 8)), (590, y + 32))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.convert("RGB").save(path)


def generator_sheet(path):
    from PIL import Image, ImageDraw
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import make_prisoner_cot as cot

    names = ("steam_turbine_lv", "combustion_generator_lv", "combustion_generator_mv", "solar_panel_ulv")
    sheet = Image.new("RGBA", (600, 920), (139, 139, 139, 255))
    draw = ImageDraw.Draw(sheet)
    draw.text((14, 12), "Generator models · front, back and cot scale reference", fill=(30, 30, 30))
    cot_elements = cot.head_elements(z_off=-8.0, allow_cull=False) + cot.foot_elements(z_off=8.0, allow_cull=False)
    cot_textures = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                    for key, ref in cot.TEXTURES.items()}
    for row, name in enumerate(names):
        y = 42 + row * 220
        draw.text((14, y), name.replace("_", " ").upper(), fill=(30, 30, 30))
        block = model(name, *MACHINES[name])
        textures = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                    for key, ref in block["textures"].items()}
        for x, label, yaw in ((12, "Front", 225), (205, "Back", 45)):
            draw.text((x, y + 18), label, fill=(40, 40, 40))
            rendered = cot.render_iso(block["elements"], textures, size=180, yaw_deg=yaw, pitch_deg=18,
                                      scale=8.0, center=(8, 7.5, 8))
            sheet.alpha_composite(rendered, (x, y + 35))
        draw.text((400, y + 18), "Beside cot", fill=(40, 40, 40))
        sheet.alpha_composite(cot.render_iso(cot_elements, cot_textures, size=180, yaw_deg=225,
                                             pitch_deg=28, scale=3.2, center=(8, 5.5, 8)), (400, y + 35))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.convert("RGB").save(path)


def machine_parts(name, shape):
    if shape == "transformer":
        return transformer_parts(name)
    if shape == "panel":
        panel = [part([2, y, z], [14, y + 1, z + 3], "board", {"up": ("panel", (0, 0, 16, 16))})
                 for y, z in ((5, 2), (6, 5), (7, 8), (8, 11))]
        rim = [part([2, y, z], [3, y + 1, z + 3], "iron") for y, z in ((5, 2), (6, 5), (7, 8), (8, 11))]
        rim.extend(part([13, y, z], [14, y + 1, z + 3], "iron")
                   for y, z in ((5, 2), (6, 5), (7, 8), (8, 11)))
        return [part([3, 0, 3], [5, 1.5, 5], "iron"), part([11, 0, 3], [13, 1.5, 5], "iron"),
                part([4, 0, 11], [6, 1.5, 13], "iron"), part([10, 0, 11], [12, 1.5, 13], "iron"),
                part([4, 1, 4], [5, 6, 5], "iron"), part([11, 1, 4], [12, 6, 5], "iron"),
                part([5, 1, 10], [6, 9, 11], "iron"), part([10, 1, 10], [11, 9, 11], "iron"),
                part([2, 5, 2], [14, 6, 14], "steel"), *panel, *rim]
    if shape == "tall":
        if name == "steam_turbine_lv":
            elements = [part([1, 0, 3], [3, 2, 13], "iron"), part([13, 0, 3], [15, 2, 13], "iron"),
                        part([2, 1, 5], [14, 3, 12], "iron"), part([3, 2, 6], [13, 4, 11], "steel"),
                        part([3, 12, 5], [13, 14, 12], "iron"), part([5, 4, 4], [11, 5.5, 12], "steel"),
                        part([3, 5.5, 4], [13, 6.5, 12], "steel"), part([2, 6.5, 4], [14, 10.5, 12], "steel"),
                        part([3, 10.5, 4], [13, 11.5, 12], "steel"), part([5, 11.5, 4], [11, 13, 12], "steel"),
                        part([5, 7, 12], [11, 10, 15], "iron"), part([6, 8, 11.2], [10, 9, 12.5], "copper"),
                        part([7, 12, 5], [9, 14, 7], "iron"), part([7, 13, 6], [9, 15, 11], "iron"),
                        part([6, 14, 10], [10, 15, 12], "brass"),
                        part([5.2, 6, 3.7], [10.8, 6.8, 4.2], "brass"),
                        part([4.2, 7, 3.7], [5.1, 9, 4.2], "brass"),
                        part([10.9, 7, 3.7], [11.8, 9, 4.2], "brass"),
                        part([5.2, 9.2, 3.7], [10.8, 10, 4.2], "brass"),
                        part([6, 7.1, 3.5], [10, 8.9, 3.9], "iron"),
                        part([7, 6.2, 3.3], [9, 9.8, 3.7], "brass"),
                        part([5.1, 7.7, 3.2], [10.9, 8.3, 3.6], "steel"),
                        part([7.6, 7.5, 3.0], [8.4, 8.5, 3.8], "brass")]
            return elements
        if name.startswith("combustion_generator_"):
            mv = name.endswith("_mv")
            top = 13 if mv else 12
            elements = [part([1, 0, 2], [3, 2, 14], "iron"), part([13, 0, 2], [15, 2, 14], "iron"),
                        part([2, 1, 4], [14, 3, 12], "iron"), part([3, 3, 4], [13, 10 if mv else 9, 12], "steel"),
                        part([4, 10 if mv else 9, 5], [12, 12 if mv else 11, 11], "iron"),
                        part([5, 12 if mv else 11, 6], [11, top, 10], "brass"),
                        part([4, 4, 3.5], [12, 8, 4.0], "drawers"), part([5, 5, 3.2], [11, 7, 3.7], "copper"),
                        part([3, 3, 12], [13, 4, 14], "iron"),
                        part([6, 11, 8], [10, 14, 10], "iron"), part([7, 13, 8], [9, 15, 10], "iron"),
                        part([6, 12, 10], [10, 14, 12], "brass"), part([4, 11, 4], [12, 13, 6], "iron")]
            for x in ((4, 7, 10) if mv else (5, 9)):
                elements.extend((part([x, top, 5], [x + 2, top + 1, 7], "steel"),
                                 part([x + .5, top + 1, 5.5], [x + 1.5, top + 1.8, 6.5], "brass")))
            if mv:
                elements.extend((part([4, 9, 3.1], [5, 12, 3.7], "iron"),
                                 part([11, 9, 3.1], [12, 12, 3.7], "iron"),
                                 part([4, 11, 3.1], [12, 12, 3.7], "brass")))
            return elements
        elements = [part([1, 0, 1], [15, 2, 15], "iron"), part([2, 2, 2], [14, 14, 14], "steel"),
                    part([1, 14, 1], [15, 16, 15], "iron"),
                    part([2, 4, 0], [14, 12, 1], "iron"),
                    part([3, 5, 0], [13, 11, 0.2], "drawers"),
                    part([3, 4, 0], [4, 12, 1], "iron"), part([12, 4, 0], [13, 12, 1], "iron"),
                    part([0, 4, 3], [1, 13, 13], "iron"), part([15, 4, 3], [16, 13, 13], "iron"),
                    part([4, 13, 3], [12, 16, 13], "steel"),
                    part([5, 15, 4], [11, 16, 12], "drawers")]
        if name == "steam_turbine_lv":
            elements.extend([part([5, 6.5, 0], [11, 9.5, 0.2], "board"),
                             part([7, 5, 0], [9, 11, 0.15], "iron"),
                             part([5.5, 7.5, 0], [10.5, 8.5, 0.1], "steel")])
        else:
            elements.extend([part([4, 6, 0], [12, 7, 0.2], "iron"),
                             part([4, 8, 0], [12, 9, 0.2], "steel"),
                             part([4, 10, 0], [12, 11, 0.2], "iron")])
        return elements
    if name == "electric_workshop":
        return [part([1, 0, 1], [3, 10, 15], "iron"), part([13, 0, 1], [15, 10, 15], "iron"),
                part([1, 1, 2], [4, 2, 14], "steel"), part([12, 1, 2], [15, 2, 14], "steel"),
                part([3, 3, 2], [13, 10, 14], "steel"), part([0, 10, 1], [16, 12, 15], "iron"),
                part([1, 12, 2], [15, 13, 14], "board"), part([2, 13, 2], [14, 14, 14], "top"),
                part([3, 5, 0], [13, 9, 1], "drawers"),
                part([4, 6, 0], [12, 7, 0.2], "iron"),
                part([4, 13, 5], [12, 13.7, 8], "iron"),
                part([7, 13.7, 5.6], [8, 15.2, 7.4], "steel"),
                part([6, 15, 5.8], [9, 16, 7.2], "steel"),
                part([5, 13.7, 8], [6, 15.4, 11], "iron"),
                part([4, 15.2, 8.3], [7, 16, 9.1], "steel"),
                part([9, 13.7, 8], [10, 15.4, 11], "iron"),
                part([8, 15.2, 8.3], [11, 16, 9.1], "steel"),
                part([4, 13.7, 11], [12, 14.4, 12], "drawers"),
                part([5, 14.4, 11.2], [11, 15, 11.8], "brass")]
    elements = [part([1, 0, 1], [15, 3, 15], "iron"), part([2, 2, 2], [14, 14, 14], "steel"),
                part([1, 14, 1], [15, 16, 15], "iron"),
                part([2, 4, 0], [14, 13, 1], "iron"), part([3, 5, 0], [13, 12, 0.2], "drawers"),
                part([3, 4, 0], [4, 13, 1], "steel"), part([12, 4, 0], [13, 13, 1], "steel"),
                part([5, 15, 4], [11, 16, 12], "steel")]
    if name == "electric_freezer":
        elements[2] = part([1, 14, 1], [15, 15.5, 15], "iron")
        # Replace the generic face with a closed vertical door and offset handle.
        del elements[3:]
        elements.extend([part([3, 3, 0.8], [13, 14, 2], "iron"),
                         part([3.5, 3.5, 0.6], [12.5, 13.5, 0.8], "freezer_enamel"),
                         part([3.6, 4.1, 0.4], [4.6, 5.3, 0.9], "brass"),
                         part([3.6, 11.3, 0.4], [4.6, 12.5, 0.9], "brass"),
                         part([10.7, 7.2, 0.3], [11.5, 9.6, 0.7], "drawers"),
                         part([10.8, 7.5, 0], [11.4, 9.3, 0.4], "steel"),
                         part([4.5, 15.5, 3], [5.25, 16, 11], "brass"),
                         part([10.75, 15.5, 3], [11.5, 16, 11], "brass"),
                         *[part([5.25, 15.5, z], [10.75, 16, z + 0.75], "drawers")
                           for z in (3, 4.8, 6.6, 8.4, 10.2)]])
    elif name == "electric_furnace":
        elements.extend([part([1, 0, 1], [15, 2, 15], "iron"),
                         part([2, 2, 2], [14, 14, 14], "steel"),
                         part([3, 3, 0], [13, 13, 1], "iron"),
                         part([4, 4, -0.2], [12, 12, 0], "drawers"),
                         part([5, 5, -0.35], [11, 11, -0.2], "heat_glow"),
                         part([4, 4, -0.5], [5, 12, -0.2], "brass"),
                         part([11, 4, -0.5], [12, 12, -0.2], "brass"),
                         part([5, 3.5, -0.55], [11, 4.2, -0.2], "iron"),
                         part([5, 11.8, -0.55], [11, 12.5, -0.2], "iron"),
                         part([6, 5.5, -0.45], [10, 6.1, -0.2], "steel"),
                         part([6, 10.9, -0.45], [10, 11.5, -0.2], "steel"),
                         part([7, 7.1, -0.5], [9, 8.9, -0.15], "brass"),
                         part([3, 2, 14], [13, 4, 15], "iron"),
                         *[part([3, y, 14.2], [13, y + 0.7, 15.5], "steel") for y in (4, 6, 8, 10, 12)],
                         part([3, 12.5, 13], [13, 15, 15], "iron"),
                         part([5, 14.8, 13], [11, 16, 15], "steel"),
                         part([2, 2, 2], [3, 4, 14], "iron"), part([13, 2, 2], [14, 4, 14], "iron")])
    elif name == "rf_converter":
        elements.extend([part([1, 0, 1], [15, 2, 15], "iron"),
                         part([2, 2, 2], [14, 13, 14], "steel"),
                         part([3, 3, 0], [13, 12, 1], "iron"),
                         part([4, 4, -0.2], [12, 11, 0], "drawers"),
                         part([5, 5, -0.4], [11, 10, -0.2], "board"),
                         part([6, 6, -0.55], [10, 9, -0.4], "copper"),
                         part([7, 7, -0.75], [9, 8, -0.55], "brass"),
                         part([4, 4.5, -0.6], [5, 10.5, -0.1], "brass"),
                         part([11, 4.5, -0.6], [12, 10.5, -0.1], "brass"),
                         part([5, 3.5, -0.6], [11, 4.2, -0.1], "steel"),
                         part([5, 10.8, -0.6], [11, 11.5, -0.1], "steel"),
                         part([2, 13, 2], [14, 14, 14], "iron"),
                         *[part([x, 13.5, 4], [x + 0.8, 16, 12], "steel") for x in (3, 5, 7, 9, 11, 13)],
                         part([3, 14.5, 3], [5, 16, 5], "ceramic"),
                         part([11, 14.5, 11], [13, 16, 13], "ceramic"),
                         part([4, 14.5, 0], [8, 15.5, 1], "copper"),
                         part([8, 14.5, 0], [12, 15.5, 1], "brass"),
                         part([5, 14.8, -0.4], [7, 15.2, -0.1], "ceramic"),
                         part([9, 14.8, -0.4], [11, 15.2, -0.1], "ceramic")])
    else:
        elements.extend([part([4, 4, 0], [12, 12, 0.2], "iron"), part([5, 5, 0], [11, 11, 0.15], "board"),
                         part([6, 6, 0], [10, 10, 0.1], "steel")])
    return elements


MACHINES = {
    "steam_turbine_lv": ("steam_turbine_lv_front", "steam_turbine_lv_side", "steam_turbine_lv_top", "tall"),
    "combustion_generator_lv": ("combustion_generator_lv_front", "combustion_generator_lv_side", "combustion_generator_lv_top", "tall"),
    "combustion_generator_mv": ("combustion_generator_mv_front", "combustion_generator_mv_side", "combustion_generator_mv_top", "tall"),
    "solar_panel_ulv": ("solar_panel_ulv_side", "solar_panel_ulv_side", "solar_panel_ulv_top", "panel"),
    "electric_freezer": ("electric_freezer_front", "electric_freezer_side", "electric_freezer_top", "cube"),
    "electric_furnace": ("electric_furnace_front", "electric_furnace_side", "electric_furnace_top", "cube"),
    "electric_workshop": ("electric_workshop_front", "electric_workshop_side", "electric_workshop_top", "cube"),
    "rf_converter": ("rf_converter_front", "rf_converter_side", "rf_converter_top", "cube"),
    "transformer_ulv_lv": ("transformer_ulv_lv_front", "transformer_ulv_lv_side", "transformer_top", "transformer"),
    "transformer_lv_mv": ("transformer_lv_mv_front", "transformer_lv_mv_side", "transformer_top", "transformer"),
    "transformer_mv_hv": ("transformer_mv_hv_front", "transformer_mv_hv_side", "transformer_top", "transformer"),
}


def contact_sheet(path):
    from PIL import Image, ImageDraw
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import make_prisoner_cot as cot

    def local_model(relative):
        with open(os.path.join(ROOT, relative), encoding="utf-8") as stream:
            data = json.load(stream)
        images = {}
        for key, ref in data["textures"].items():
            ref = ref.removeprefix(f"{NS}:").removeprefix("minecraft:")
            images[key] = Image.open(os.path.join(ROOT, "assets", NS, "textures", ref + ".png")).convert("RGBA")
        return data["elements"], images

    def render(elements, images, scale=4.3, center=(8, 8, 8), yaw=225):
        return cot.render_iso(elements, images, size=180, yaw_deg=yaw, pitch_deg=28, scale=scale, center=center)

    names = list(MACHINES)
    row_h, width = 210, 1150
    sheet = Image.new("RGBA", (width, 390 + row_h * len(names)), (34, 36, 42, 255))
    draw = ImageDraw.Draw(sheet)
    draw.text((14, 10), "Power machines: 3D sample beside cot and existing fabrication furniture", fill=(240, 240, 235))
    sample, sample_tex = transformer_parts("transformer_ulv_lv"), {
        key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
        for key, ref in fabrication_textures().items()}
    generator_config = MACHINES["steam_turbine_lv"]
    generator_model = model("steam_turbine_lv", *generator_config)
    generator_tex = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                     for key, ref in generator_model["textures"].items()}
    cot_elements = cot.head_elements(z_off=-8.0, allow_cull=False) + cot.foot_elements(z_off=8.0, allow_cull=False)
    cot_textures = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                    for key, ref in cot.TEXTURES.items()}
    bench_e, bench_t = local_model("assets/foundry_settlements/models/block/fabrication_bench.json")
    butcher_e, butcher_t = local_model("assets/foundry_settlements/models/block/butcher_table.json")
    for x, label, elements, textures, scale, center, yaw in (
            (8, "Transformer front/low", sample, sample_tex, 5.0, (8, 8, 8), 225),
            (196, "Transformer high side", sample, sample_tex, 5.0, (8, 8, 8), 45),
            (384, "Steam turbine generator", generator_model["elements"], generator_tex, 5.0, (8, 8, 8), 225),
            (572, "Prisoner cot", cot_elements, cot_textures, 3.0, (8, 5.5, 8), 225),
            (760, "Fabrication bench", bench_e, bench_t, 5.0, (8, 8, 8), 225),
            (948, "Butcher table", butcher_e, butcher_t, 5.0, (8, 8, 8), 225)):
        draw.text((x, 34), label, fill=(215, 220, 225))
        sheet.alpha_composite(render(elements, textures, scale, center, yaw), (x, 56))
    draw.text((14, 250), "Each machine at native view scale, enlarged view, and the fabrication bench for style comparison", fill=(240, 240, 235))
    for index, name in enumerate(names):
        front, side, top, shape = MACHINES[name]
        machine_model = model(name, front, side, top, shape)
        elements, textures = machine_model["elements"], machine_model["textures"]
        images = {key: Image.open(os.path.join(ROOT, "assets", NS, "textures", ref.removeprefix(f"{NS}:") + ".png")).convert("RGBA")
                  for key, ref in textures.items()}
        y = 270 + index * row_h
        draw.text((14, y), name, fill=(240, 240, 235))
        sheet.alpha_composite(render(elements, images, 3.4), (8, y + 20))
        sheet.alpha_composite(render(elements, images, 5.3), (196, y + 20))
        sheet.alpha_composite(render(bench_e, bench_t, 3.4), (384, y + 20))
        sheet.alpha_composite(render(elements, images, 3.4, yaw=45), (572, y + 20))
        draw.text((14, y + 195), "1x", fill=(180, 185, 190))
        draw.text((196, y + 195), "2x", fill=(180, 185, 190))
        draw.text((384, y + 195), "style peer", fill=(180, 185, 190))
        draw.text((572, y + 195), "opposite side", fill=(180, 185, 190))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.save(path)


def model(name, front, side, top, shape):
    textures = fabrication_textures()
    textures["panel"] = f"{NS}:block/{top}"
    if name == "electric_freezer":
        textures["freezer_enamel"] = f"{NS}:block/power_machine_freezer_enamel"
    return {"parent": "minecraft:block/block", "textures": textures,
            "elements": [element for element in disjoint_cuboids(machine_parts(name, shape))
                         if element["faces"]]}


def machine_shapes(name):
    if name == "electric_freezer":
        return [element["from"] + element["to"]
                for element in disjoint_cuboids(machine_parts(name, "cube"))]
    if name == "electric_furnace":
        return [[1, 0, 1, 15, 3, 15], [2, 2, 2, 14, 14, 14], [3, 12, 13, 13, 16, 16]]
    if name == "electric_workshop":
        return [[1, 0, 1, 4, 10, 15], [12, 0, 1, 15, 10, 15], [0, 10, 1, 16, 14, 15], [4, 13, 5, 12, 16, 12]]
    if name == "rf_converter":
        return [[1, 0, 1, 15, 14, 15], [2, 13, 3, 14, 16, 13], [3, 14, 0, 13, 16, 1]]
    if name == "steam_turbine_lv":
        return [[1, 0, 3, 3, 2, 13], [13, 0, 3, 15, 2, 13], [2, 1, 5, 14, 3, 12],
                [2, 4, 4, 14, 13, 12], [5, 7, 12, 11, 10, 15], [7, 12, 5, 9, 15, 11]]
    if name.startswith("combustion_generator_"):
        mv = name.endswith("_mv")
        return [[1, 0, 2, 3, 2, 14], [13, 0, 2, 15, 2, 14], [2, 1, 4, 14, 3, 12],
                [3, 3, 4, 13, 10 if mv else 9, 12], [4, 9 if mv else 8, 5, 12, 14, 11],
                [4, 11, 4, 12, 13, 6]]
    if name == "solar_panel_ulv":
        return [[3, 0, 3, 5, 1.5, 5], [11, 0, 3, 13, 1.5, 5], [4, 1, 4, 5, 6, 5],
                [11, 1, 4, 12, 6, 5], [5, 1, 10, 6, 9, 11], [10, 1, 10, 11, 9, 11],
                [2, 5, 2, 14, 6, 14], [2, 6, 5, 14, 7, 8], [2, 7, 8, 14, 8, 11],
                [2, 8, 11, 14, 9, 14]]
    return []


def facing_shapes(name):
    result = {}
    for facing, turns in (("north", 0), ("east", 1), ("south", 2), ("west", 3)):
        boxes = []
        for box in machine_shapes(name):
            x1, y1, z1, x2, y2, z2 = box
            for _ in range(turns):
                x1, z1, x2, z2 = 16 - z2, x1, 16 - z1, x2
            boxes.append([round(value / 16, 5) for value in (x1, y1, z1, x2, y2, z2)])
        result[facing] = boxes
    return {"properties": ["facing"], "values": result}


def electric_machine_shapes(name):
    result = {}
    directions = ("north", "east", "south", "west")
    for facing, turns in zip(directions, range(4)):
        boxes = []
        for box in machine_shapes(name):
            x1, y1, z1, x2, y2, z2 = box
            for _ in range(turns):
                x1, z1, x2, z2 = 16 - z2, x1, 16 - z1, x2
            boxes.append([round(value / 16, 5) for value in (x1, y1, z1, x2, y2, z2)])
        result[facing] = boxes
    if name in ("electric_freezer", "electric_furnace"):
        for facing, turn in (("up", 1), ("down", -1)):
            boxes = []
            for box in machine_shapes(name):
                x1, y1, z1, x2, y2, z2 = box
                if turn == 1:
                    y1, z1, y2, z2 = 16 - z2, y1, 16 - z1, y2
                else:
                    y1, z1, y2, z2 = z1, 16 - y2, z2, 16 - y1
                boxes.append([round(value / 16, 5) for value in (x1, y1, z1, x2, y2, z2)])
            result[facing] = boxes
    return {"properties": ["facing"], "values": result}


def main():
    args = sys.argv[1:]
    only = None
    sheet_path = None
    transformer_sheet_path = None
    generator_sheet_path = None
    electric_machine_sheet_path = None
    if len(args) == 2 and args[0] == "--sheet":
        only = None
        sheet_path = args[1]
    elif len(args) == 2 and args[0] == "--transformer-sheet":
        only = "transformer_ulv_lv"
        transformer_sheet_path = args[1]
    elif len(args) == 2 and args[0] == "--generator-sheet":
        only = "steam_turbine_lv"
        generator_sheet_path = args[1]
    elif len(args) == 2 and args[0] == "--472-sheet":
        only = "electric_freezer"
        electric_machine_sheet_path = args[1]
    elif len(args) == 2 and args[0] == "--only" and args[1] in MACHINES:
        only = args[1]
    elif args:
        raise SystemExit("usage: python -I tools/make_power_machine_models.py [--only NAME | --sheet PATH | --transformer-sheet PATH]")
    write_materials()
    for name, config in MACHINES.items():
        if only and only != name:
            continue
        block_model = model(name, *config)
        put(f"assets/{NS}/models/block/{name}.json", block_model)
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
        if name.startswith("transformer_"):
            shape = transformer_shapes(name)
            put(f"data/{NS}/sunrise/block/{name}.json", {
                "template": "minecraft:white_glazed_terracotta",
                "properties": {"hardness": 3.0, "explosion_resistance": 6.0, "sounds": "minecraft:iron_block"},
                "shapes": {"default": shape}, "collision_shapes": {"default": shape},
            })
        if name in ("steam_turbine_lv", "combustion_generator_lv", "combustion_generator_mv", "solar_panel_ulv"):
            shape = facing_shapes(name)
            put(f"data/{NS}/sunrise/block/{name}.json", {
                "template": "minecraft:white_glazed_terracotta",
                "properties": {"hardness": 3.5 if name == "steam_turbine_lv" else 3.0,
                               "explosion_resistance": 6.0, "sounds": "minecraft:iron_block"},
                "shapes": shape, "collision_shapes": shape,
            })
        if name in ("electric_freezer", "electric_furnace", "electric_workshop", "rf_converter"):
            shape = electric_machine_shapes(name) if name != "electric_workshop" else {"default": machine_shapes(name)}
            if name == "electric_workshop":
                shape = {"default": [[round(value / 16, 5) for value in box] for box in shape["default"]]}
            put(f"data/{NS}/sunrise/block/{name}.json", {
                "template": "minecraft:white_glazed_terracotta",
                "properties": {"hardness": 3.5, "explosion_resistance": 6.0, "sounds": "minecraft:iron_block"},
                "shapes": shape, "collision_shapes": shape,
            })
    if sheet_path:
        contact_sheet(sheet_path)
    if transformer_sheet_path:
        transformer_sheet(transformer_sheet_path)
    if generator_sheet_path:
        generator_sheet(generator_sheet_path)
    if electric_machine_sheet_path:
        electric_machine_sheet(electric_machine_sheet_path)


if __name__ == "__main__":
    main()
