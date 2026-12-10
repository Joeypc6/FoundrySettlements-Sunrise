"""Generate full-length portable bedroll models and a textured #499 review sheet."""
import importlib.util
import json
import os
import random
import sys

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
TEX = os.path.join(ROOT, "assets", NS, "textures", "block")
MODELS = os.path.join(ROOT, "assets", NS, "models", "block")
ITEMS = os.path.join(ROOT, "assets", NS, "models", "item")
DISPLAY = {
    "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28] * 3},
    "thirdperson_lefthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28] * 3},
    "firstperson_righthand": {"rotation": [0, 45, 0], "translation": [0, 1.5, 0], "scale": [0.3] * 3},
    "firstperson_lefthand": {"rotation": [0, 225, 0], "translation": [0, 1.5, 0], "scale": [0.3] * 3},
    "ground": {"translation": [0, 3, 0], "scale": [0.2] * 3},
    "gui": {"rotation": [30, 225, 0], "translation": [0, 1.5, 0], "scale": [0.43] * 3},
    "fixed": {"rotation": [0, 90, 0], "translation": [0, 1, 0], "scale": [0.38] * 3},
    "on_shelf": {"rotation": [0, 180, 0], "scale": [0.5] * 3},
}


def save_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(data, stream, indent=2)
        stream.write("\n")


def box(a, b, material, omit_faces=()):
    face = {"texture": "#" + material}
    return {"from": list(a), "to": list(b), "faces": {side: dict(face) for side in ("down", "up", "north", "south", "west", "east") if side not in omit_faces}}


def bedroll_elements(width):
    model_width = 16 if width <= 16 else 32
    x0, x1 = (model_width - width) // 2, (model_width + width) // 2
    elements = [box((x0 + 1, 0, 0), (x1 - 1, 1.5, 32), "canvas"),
                box((x0, 0.25, 1), (x1, 1.25, 31), "canvas"),
                box((x0 + 1, 0.25, 28), (x1 - 1, 3, 31), "canvas"),
                box((x0, 0.75, 28.5), (x1, 2.5, 30.5), "canvas")]
    elements[0]["faces"]["up"] = {"texture": "#wool", "uv": [0, 0, (width - 2) / 2, 16]}
    elements.append(box((x0 + 1, 1.5, 7), (x1 - 1, 1.6, 9), "linen"))
    if width <= 16:
        elements.append(box((2, 1.5, 2), (13, 3.5, 7), "linen"))
    else:
        for pillow_x in (2, 18):
            elements.append(box((pillow_x, 1.5, 2), (pillow_x + 12, 3.5, 7), "linen"))
    if width > 16:
        elements.append(box((15.75, 1.5, 8), (16.25, 1.6, 28), "seam"))
    for x in (x0 + 3, x1 - 4):
        elements.extend([box((x, 3, 28), (x + 1, 3.15, 31), "leather"),
                         box((x, 0.3, 27.9), (x + 1, 3, 28), "leather"),
                         box((x, 0.3, 31), (x + 1, 3, 31.1), "leather")])
    return elements


def split_elements(elements, x_cell, z_cell):
    x0, z0 = x_cell * 16, z_cell * 16
    clipped = []
    for element in elements:
        a, b = element["from"], element["to"]
        lo_x, hi_x = max(a[0], x0), min(b[0], x0 + 16)
        lo_z, hi_z = max(a[2], z0), min(b[2], z0 + 16)
        if lo_x >= hi_x or lo_z >= hi_z:
            continue
        local_a = [lo_x - x0, a[1], lo_z - z0]
        local_b = [hi_x - x0, b[1], hi_z - z0]
        faces = {side: dict(face) for side, face in element["faces"].items()}
        if "uv" in faces.get("up", {}):
            u0, v0, u1, v1 = faces["up"]["uv"]
            faces["up"]["uv"] = [u0 + (u1 - u0) * (lo_x - a[0]) / (b[0] - a[0]),
                                 v0 + (v1 - v0) * (lo_z - a[2]) / (b[2] - a[2]),
                                 u0 + (u1 - u0) * (hi_x - a[0]) / (b[0] - a[0]),
                                 v0 + (v1 - v0) * (hi_z - a[2]) / (b[2] - a[2])]
        clipped.append({"from": local_a, "to": local_b, "faces": faces})
    return clipped


def models():
    definitions = {"bedroll": bedroll_elements(14), "double_bedroll": bedroll_elements(30)}
    for name, elements in definitions.items():
        textures = {key: f"{NS}:block/bedroll_{key}" for key in ("canvas", "leather", "seam")}
        textures["wool"] = f"{NS}:block/bedroll_{'double_wool' if name == 'double_bedroll' else 'wool'}"
        textures["linen"] = f"{NS}:block/bed_linen"
        textures["particle"] = textures["canvas"]
        full = {"parent": "minecraft:block/block", "textures": textures, "elements": elements}
        save_json(os.path.join(ITEMS, name + ".json"), {**full, "display": DISPLAY})
        width = 2 if name == "double_bedroll" else 1
        for x in range(width):
            for z in range(2):
                suffix = ("left" if x == 0 else "right") + ("head" if z == 0 else "foot") if width == 2 else ("head" if z == 0 else "foot")
                local = {"parent": "minecraft:block/block", "textures": textures,
                         "elements": split_elements(elements, x, z)}
                save_json(os.path.join(MODELS, f"{name}_{suffix}.json"), local)
    return definitions


def leather_texture():
    image = Image.new("RGB", (16, 16), (104, 75, 51))
    pixels = image.load()
    rng = random.Random(499)
    shades = ((94, 67, 46), (111, 82, 57), (119, 88, 60))
    for y in range(16):
        for x in range(16):
            shade = rng.choice(shades) if rng.random() < 0.12 else (104, 75, 51)
            pixels[x, y] = shade
    for x in (0, 15):
        for y in (3, 12):
            pixels[x, y] = (75, 57, 43)
    return image


def cloth_texture(name, base, dark, light):
    image = Image.new("RGB", (16, 16))
    pixels = image.load()
    rng = random.Random(499 + sum(map(ord, name)))
    for y in range(16):
        for x in range(16):
            color = rng.choices((base, dark, light), (0.88, 0.06, 0.06))[0]
            pixels[x, y] = tuple(max(0, min(255, channel + rng.randint(-2, 2))) for channel in color)
    return image


def blanket_texture(width):
    image = Image.new("RGB", (32, 32))
    pixels = image.load()
    for y in range(32):
        for x in range(32):
            base = (187, 164, 136) if x not in (0, width - 1) and y not in (0, 31) else (125, 102, 79)
            if 0 < x < width - 1 and y in (10, 21):
                base = (170, 129, 106)
            delta = 2 if (x + y) % 2 else -2
            pixels[x, y] = tuple(channel + delta for channel in base)
    return image


def main():
    os.makedirs(TEX, exist_ok=True)
    spec = importlib.util.spec_from_file_location("cot", os.path.join(ROOT, "tools", "make_prisoner_cot.py"))
    cot = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cot)
    textures = {"canvas": cloth_texture("canvas", (112, 106, 78), (106, 100, 73), (118, 112, 84)),
                "wool": blanket_texture(12),
                "double_wool": blanket_texture(28),
                "seam": Image.new("RGB", (16, 16), (139, 105, 84)),
                "leather": leather_texture()}
    for key, image in textures.items():
        image.save(os.path.join(TEX, f"bedroll_{key}.png"))
    textures["linen"] = Image.open(os.path.join(TEX, "bed_linen.png")).convert("RGB")
    definitions = models()
    cot_textures = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(),
                    "mattress": cot.draw_mattress(), "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    cot_elements = cot.head_elements(-8, False) + cot.foot_elements(8, False)
    peers = [("Single bedroll 1x2", definitions["bedroll"], textures, (8, 2, 16)),
             ("Double bedroll 2x2", definitions["double_bedroll"], textures, (16, 2, 16)),
             ("Prisoner's cot", cot_elements, cot_textures, (8, 5.5, 8))]
    sheet = Image.new("RGB", (1500, 650), (139, 139, 139))
    draw = ImageDraw.Draw(sheet)
    draw.text((24, 16), "Foundry bedrolls · textured model review", fill=(239, 235, 225))
    for index, (label, elements, material_map, center) in enumerate(peers):
        x = 20 + index * 490
        draw.text((x + 8, 52), f"{label} | {len(elements)} parts", fill=(239, 235, 225))
        render = cot.render_iso(elements, material_map, size=430, scale=8.2 if index < 2 else 7.0, center=center)
        sheet.paste(render, (x, 105), render)
    output = sys.argv[1] if len(sys.argv) > 1 else r"Z:\AE2Converter-build\tmp\art-sheets\beds-499-v2.png"
    os.makedirs(os.path.dirname(os.path.abspath(output)), exist_ok=True)
    sheet.save(output)
    print("Saved", output)


if __name__ == "__main__":
    main()
