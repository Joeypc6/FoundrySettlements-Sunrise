"""Generate the original 1x2 sleeping spot and one- and two-wide beds for #498."""
import importlib.util
import json
import os
import random
import sys

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
ASSET_ROOT = os.path.join(ROOT, "assets", NS)
TEX = os.path.join(ASSET_ROOT, "textures", "block")
MODELS = os.path.join(ASSET_ROOT, "models", "block")
ITEMS = os.path.join(ASSET_ROOT, "models", "item")
ART_PROMPT = "Original hand-built Foundry sleeping furniture in the prisoner's cot family. Sleeping spot: thin, worn 1x2 floor mat. Single bed: 1x2, sturdy timber cot frame, soft green blanket, one linen pillow. Double bed: 2x2, full 32-unit depth, two side-by-side pillows, muted blue blanket. Soft pixel cloth weave, 2-3 pixel irregular clusters, muted fabric shades, distinct mattress and trim, no bevel or panel lines."
IMAGE_CREDITS = 0
MATERIALS = ("wood", "iron", "hemp", "linen", "green", "blue", "worn")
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


def cloth_texture(name, base, shades):
    image = Image.new("RGB", (16, 16), base)
    draw = ImageDraw.Draw(image)
    rng = random.Random(498 + sum(map(ord, name)))
    for _ in range(26):
        x, y = rng.randrange(16), rng.randrange(16)
        width, height = rng.choice((2, 2, 3)), rng.choice((2, 2, 3))
        color = rng.choice(shades)
        draw.rectangle((x, y, min(15, x + width - 1), min(15, y + height - 1)), fill=color)
    image.save(os.path.join(TEX, name + ".png"))
    return image


def blanket_texture(name, base, border, fold):
    image = Image.new("RGB", (16, 16), base)
    pixels = image.load()
    for y in range(16):
        for x in range(16):
            if x in (0, 15) or y in (0, 15):
                color = border
            elif y in (5, 10):
                color = fold
            else:
                tone = -2 if (x % 2) == (y % 2) else 2
                color = tuple(max(0, min(255, channel + tone)) for channel in base)
            pixels[x, y] = color
    image.save(os.path.join(TEX, name + ".png"))
    return image


def texture(name, base, seam, mode):
    rng = random.Random(498 + sum(map(ord, name)))
    image = Image.new("RGB", (16, 16))
    pixels = image.load()
    for y in range(16):
        for x in range(16):
            if mode == "wood":
                color = seam if y in (0, 8, 15) else base
                factor = 1 + (0.035 if (x + y // 8) % 3 == 0 else -0.025)
            elif mode == "iron":
                color = base
                factor = 1.13 if x in (1, 14) or y in (1, 14) else (0.76 if (x, y) in ((3, 3), (12, 3), (3, 12), (12, 12)) else 1)
            else:
                color = seam if x in (0, 15) or y in (0, 15) else base
                factor = 1 + (0.025 if (x + y) % 2 else -0.025)
            pixels[x, y] = tuple(max(0, min(255, round(channel * factor * rng.uniform(0.97, 1.03)))) for channel in color)
    image.save(os.path.join(TEX, name + ".png"))
    return image


def box(a, b, material, uv=None):
    face = {"texture": "#" + material}
    if uv:
        face["uv"] = uv
    return {"from": list(a), "to": list(b), "faces": {side: dict(face) for side in ("down", "up", "north", "south", "west", "east")}}


def spot_elements():
    return [box((1, 0, 1), (15, 0.75, 31), "worn"),
            box((2, 0.75, 2), (14, 1, 30), "straw"),
            box((3, 1, 2), (13, 2, 7), "linen")]


def bed_elements(width, blanket, double=False):
    edge = width - 1
    parts = [box((1, 2, 1), (edge, 4, 31), "wood"),
             box((2, 4, 2), (edge - 1, 5, 30), "hemp"),
             box((2, 1, 1), (4, 8, 3), "wood"),
             box((edge - 3, 1, 1), (edge - 1, 8, 3), "wood"),
             box((2, 1, 29), (4, 9, 31), "wood"),
             box((edge - 3, 1, 29), (edge - 1, 9, 31), "wood"),
             box((2, 4, 29.5), (edge - 1, 8.5, 30.5), "wood"),
             box((2, 6.25, 3), (edge - 2, 8.25, 8), "linen")]
    if double:
        parts[-1:] = [box((2, 5, 3), (14, 7, 8), "linen"),
                      box((18, 5, 3), (30, 7, 8), "linen")]
        parts[-2:] = [box((2, 6.25, 3), (14, 8.25, 8), "linen"),
                      box((18, 6.25, 3), (30, 8.25, 8), "linen")]
    parts.extend([box((2, 5.25, 8), (edge - 2, 6.25, 29), blanket),
                  box((2, 3, 2), (edge - 2, 4, 3), "wood"),
                  box((2, 7, 1), (edge - 2, 8, 2), "wood"),
                  box((2, 4, 1), (edge - 2, 7, 2), "wood")])
    for x in (2, edge - 3):
        parts.append(box((x, 3, 2), (x + 1, 4, 3), "iron"))
    return parts


def texture_refs():
    return {key: f"{NS}:block/bed_{key}" for key in (*MATERIALS, "straw")} | {"particle": f"{NS}:block/bed_hemp"}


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
        clipped.append({"from": local_a, "to": local_b, "faces": element["faces"]})
    return clipped


def write_models(named):
    tex = texture_refs()
    for name, parts in named.items():
        full = {"parent": "minecraft:block/block", "textures": tex, "elements": parts}
        save_json(os.path.join(ITEMS, name + ".json"), {**full, "display": DISPLAY})
        width = 2 if name == "double_bed" else 1
        for x in range(width):
            for z in range(2):
                suffix = ("left" if x == 0 else "right") + ("head" if z == 0 else "foot") if width == 2 else ("head" if z == 0 else "foot")
                cell = {"parent": "minecraft:block/block", "textures": tex,
                        "elements": split_elements(parts, x, z)}
                save_json(os.path.join(MODELS, f"{name}_{suffix}.json"), cell)


def load_cot():
    spec = importlib.util.spec_from_file_location("prisoner_cot", os.path.join(ROOT, "tools", "make_prisoner_cot.py"))
    cot = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cot)
    textures = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(),
                "hemp": cot.draw_mattress(), "linen": cot.draw_pillow(),
                "green": blanket_texture("bed_green", (79, 104, 73), (53, 76, 49), (70, 93, 64)),
                "blue": blanket_texture("bed_blue", (76, 101, 126), (50, 72, 94), (67, 90, 113)),
                "worn": cloth_texture("bed_worn", (139, 126, 104), ((120, 108, 89), (151, 138, 115), (165, 150, 126)))}
    straw = Image.new("RGB", (32, 32), (185, 168, 129))
    draw = ImageDraw.Draw(straw)
    for x in range(1, 31, 2):
        for y in range(2 + (x % 4), 30, 5):
            draw.line((x, y, x, min(y + 2, 29)), fill=(166, 150, 113))
            draw.point((x + 1, min(y + 2, 29)), fill=(197, 180, 140))
    for x in range(32):
        for y in (0, 31):
            straw.putpixel((x, y), (150, 136, 105) if x % 2 else (174, 158, 120))
    for y in range(1, 31):
        for x in (0, 31):
            straw.putpixel((x, y), (150, 136, 105) if y % 2 else (174, 158, 120))
    textures["straw"] = straw
    return cot, textures


def contact_sheet(cot, textures, models, output):
    bg = (139, 139, 139)
    out = Image.new("RGB", (1120, 820), bg)
    draw = ImageDraw.Draw(out)
    draw.text((22, 16), "Foundry sleeping spot and beds - #498", fill=(24, 25, 26))
    render = cot.render_iso
    panels = [("Sleeping spot - 1x2", models["sleeping_spot"], textures, (8, 1, 16)),
              ("Single bed - 1x2", models["single_bed"], textures, (8, 5, 16)),
              ("Double bed - 2x2", models["double_bed"], textures, (16, 5, 16))]
    for index, (label, geometry, tex, center) in enumerate(panels):
        col, row = index % 2, index // 2
        x, y = 22 + col * 550, 48 + row * 385
        draw.text((x, y), f"{label} - {len(geometry)} parts", fill=(24, 25, 26))
        image = render(geometry, tex, size=360, scale=8.0, center=center)
        out.paste(image, (x + 70, y + 18), image)
    os.makedirs(os.path.dirname(os.path.abspath(output)), exist_ok=True)
    out.save(output)
    print("Saved", output)


def main():
    os.makedirs(TEX, exist_ok=True)
    cot, textures = load_cot()
    for name, image in textures.items():
        image.save(os.path.join(TEX, f"bed_{name}.png"))
    models = {"sleeping_spot": spot_elements(), "single_bed": bed_elements(16, "green"),
              "double_bed": bed_elements(32, "blue", double=True)}
    write_models(models)
    if len(sys.argv) > 1:
        contact_sheet(cot, textures, models, sys.argv[1])
    print("Generated three 1x2/2x2 art models, 8 local split block models, and 16x16 bed textures.")


if __name__ == "__main__":
    main()
