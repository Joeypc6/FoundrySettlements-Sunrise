"""Generate the hospital bed model and matching 16x16 textures for #501."""
import importlib.util
import json
import os
import sys

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
TEX_DIR = os.path.join(ROOT, "assets", NS, "textures", "block")
MODEL_DIR = os.path.join(ROOT, "assets", NS, "models", "block")
ITEM_DIR = os.path.join(ROOT, "assets", NS, "models", "item")
ART_PROMPT = "Original 1x2 hospital bed matching Foundry prisoner's cot furniture: light iron tubular frame and raised head section, white linen mattress and folded sheet, restrained muted iron, grounded feet, clearly clinical treatment stance, hand-built stepped geometry."
IMAGE_CREDITS = 0


def save_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(data, stream, indent=2)
        stream.write("\n")


def box(a, b, material, uv=None):
    face = {"texture": "#" + material}
    if uv:
        face["uv"] = uv
    return {"from": list(a), "to": list(b), "faces": {side: dict(face) for side in ("down", "up", "north", "south", "west", "east")}}


def textures():
    spec = importlib.util.spec_from_file_location("beds498", os.path.join(ROOT, "tools", "make_beds_498.py"))
    beds = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(beds)
    materials = {
        "iron": beds.texture("hospital_bed_iron", (68, 72, 78), (48, 51, 56), "iron"),
        "linen": beds.texture("hospital_bed_linen", (212, 204, 188), (168, 158, 142), "cloth"),
        "hemp": beds.texture("hospital_bed_hemp", (188, 174, 144), (132, 118, 94), "cloth"),
    }
    return materials


def elements():
    parts = [
        box((2, 1, 1), (14, 2, 31), "iron"),
        box((2, 0, 2), (3, 4, 3), "iron"), box((13, 0, 2), (14, 4, 3), "iron"),
        box((2, 0, 29), (3, 4, 30), "iron"), box((13, 0, 29), (14, 4, 30), "iron"),
        box((2, 3, 2), (3, 7, 3), "iron"), box((13, 3, 2), (14, 7, 3), "iron"),
        box((2, 3, 29), (3, 7, 30), "iron"), box((13, 3, 29), (14, 7, 30), "iron"),
        box((2, 4, 2), (14, 5, 30), "iron"),
        box((3, 5, 3), (13, 7, 29), "hemp"),
        box((3, 7, 3), (13, 8, 29), "linen"),
        box((3, 8, 3), (13, 9, 11), "linen"),
        box((3, 9, 3), (13, 13, 6), "linen"),
        box((3, 8, 11), (13, 9, 29), "linen"),
        box((1, 5, 3), (2, 8, 11), "iron"), box((14, 5, 3), (15, 8, 11), "iron"),
        box((1, 5, 11), (2, 7, 29), "iron"), box((14, 5, 11), (15, 7, 29), "iron"),
        box((1, 7, 3), (2, 8, 7), "iron"), box((14, 7, 3), (15, 8, 7), "iron"),
        box((3, 4, 1), (13, 5, 2), "iron"),
        box((3, 4, 30), (13, 5, 31), "iron"),
    ]
    for x in (3, 12):
        for z in (5, 25):
            parts.append(box((x, 2, z), (x + 1, 4, z + 1), "iron"))
    return parts


def write_models(parts):
    tex = {name: f"{NS}:block/hospital_bed_{name}" for name in ("iron", "linen", "hemp")}
    tex["particle"] = tex["linen"]
    item = {"parent": "minecraft:block/block", "textures": tex, "elements": parts,
            "display": {"thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28] * 3},
                        "thirdperson_lefthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28] * 3},
                        "firstperson_righthand": {"rotation": [0, 45, 0], "translation": [0, 1.5, 0], "scale": [0.3] * 3},
                        "firstperson_lefthand": {"rotation": [0, 225, 0], "translation": [0, 1.5, 0], "scale": [0.3] * 3},
                        "ground": {"translation": [0, 3, 0], "scale": [0.2] * 3},
                        "gui": {"rotation": [30, 225, 0], "translation": [0, 1.5, 0], "scale": [0.43] * 3},
                        "fixed": {"rotation": [0, 90, 0], "translation": [0, 1, 0], "scale": [0.38] * 3},
                        "on_shelf": {"rotation": [0, 180, 0], "scale": [0.5] * 3}}}
    save_json(os.path.join(ITEM_DIR, "hospital_bed.json"), item)
    for segment, z_cell in (("head", 0), ("foot", 1)):
        model = {"parent": "minecraft:block/block", "textures": tex,
                 "elements": split_elements(parts, 0, z_cell)}
        save_json(os.path.join(MODEL_DIR, f"hospital_bed_{segment}.json"), model)


def split_elements(parts, x_cell, z_cell):
    x0, z0 = x_cell * 16, z_cell * 16
    clipped = []
    for element in parts:
        a, b = element["from"], element["to"]
        lo_x, hi_x = max(a[0], x0), min(b[0], x0 + 16)
        lo_z, hi_z = max(a[2], z0), min(b[2], z0 + 16)
        if lo_x >= hi_x or lo_z >= hi_z:
            continue
        clipped.append({"from": [lo_x - x0, a[1], lo_z - z0],
                        "to": [hi_x - x0, b[1], hi_z - z0], "faces": element["faces"]})
    return clipped


def contact_sheet(parts, material_map, cot, output):
    cot_textures = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(), "mattress": cot.draw_mattress(),
                    "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    cot_parts = cot.head_elements(-8, False) + cot.foot_elements(8, False)
    out = Image.new("RGB", (1320, 700), (139, 139, 139))
    draw = ImageDraw.Draw(out)
    draw.text((20, 12), "Hospital bed #501 art review", fill=(24, 25, 26))
    render = cot.render_iso
    examples = [("Hospital bed", parts, material_map, (8, 6, 16)),
                ("Prisoner's cot", cot_parts, cot_textures, (8, 5.5, 8))]
    for label, filename in (("Double bed #498", "double_bed"), ("Royal bed #500", "royal_bed"), ("Animal bed", "animal_bed")):
        path = os.path.join(ROOT, "assets", NS, "models", "block", filename + ".json")
        if not os.path.exists(path):
            continue
        with open(path, encoding="utf-8") as stream:
            peer = json.load(stream)
        maps = {key: Image.open(os.path.join(TEX_DIR, value.split("/")[-1] + ".png")).convert("RGBA")
                for key, value in peer["textures"].items() if key != "particle"}
        geometry = [{**part, "faces": {side: {**face, "texture": face["texture"].lstrip("#")} for side, face in part["faces"].items()}}
                    for part in peer["elements"]]
        examples.append((label, geometry, maps, (16, 5, 16) if filename == "double_bed" else (8, 5, 8)))
    for i, (label, geometry, maps, center) in enumerate(examples):
        col, row = i % 3, i // 3
        x, y = 24 + col * 430, 42 + row * 320
        draw.text((x, y), label, fill=(24, 25, 26))
        size, scale = (250, 7.0) if i == 0 else (150, 5.2)
        image = render(geometry, maps, size=size, scale=scale, center=center)
        out.paste(image, (x, y + 20), image)
        draw.rectangle((x, y + 20, x + size - 1, y + 20 + size - 1), outline=(45, 45, 45), width=2)
        if i == 0:
            draw.text((x, y + 275), "250px", fill=(24, 25, 26))
    os.makedirs(os.path.dirname(os.path.abspath(output)), exist_ok=True)
    out.save(output)
    print("Saved", output)


def main():
    material_map = textures()
    parts = elements()
    write_models(parts)
    if len(sys.argv) > 1:
        spec = importlib.util.spec_from_file_location("cot", os.path.join(ROOT, "tools", "make_prisoner_cot.py"))
        cot = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cot)
        contact_sheet(parts, material_map, cot, sys.argv[1])
    print("Generated hospital bed textures, split 1x2 block models, and the item model.")


if __name__ == "__main__":
    main()
