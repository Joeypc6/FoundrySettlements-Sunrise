"""Generate the single-block animal bed model and its external scale review."""
import json
import os
import sys

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
MATERIALS = {
    "wood": f"{NS}:block/prison_wood",
    "hemp": f"{NS}:block/prisoner_mattress",
    "wool": f"{NS}:block/prisoner_blanket",
    "linen": f"{NS}:block/prisoner_pillow",
    "stitch": f"{NS}:block/animal_bed_stitch",
    "particle": f"{NS}:block/prisoner_blanket",
}


def box(lo, hi, material):
    faces = {side: {"texture": f"#{material}"} for side in ("north", "south", "east", "west", "up", "down")}
    return {"from": list(lo), "to": list(hi), "faces": faces}


def elements(n=1):
    """Return one continuous bed; n is only used to stage larger review mockups."""
    edge, far = 1.0, 16.0 * n - 1
    rim = {1: 3.0, 2: 4.0, 3: 5.0}[n]
    low, high = edge + rim, far - rim
    top_y = 5 + n
    shoulder_y = top_y - 0.75
    parts = [
        box((edge, 0, edge + 2), (far, 1.5, far - 2), "wood"),
        box((edge + 2, 0, edge), (far - 2, 1.5, far), "wood"),
        box((edge + 2, 1.5, edge), (far - 2, shoulder_y, low), "wool"),
        box((edge + 2, 1.5, high), (far - 2, shoulder_y, far), "wool"),
        box((edge, 1.5, edge + 2), (low, shoulder_y, far - 2), "wool"),
        box((high, 1.5, edge + 2), (far, shoulder_y, far - 2), "wool"),
        box((edge + 2.5, shoulder_y, edge + 0.75), (far - 2.5, top_y, low - 0.25), "wool"),
        box((edge + 2.5, shoulder_y, high + 0.25), (far - 2.5, top_y, far - 0.75), "wool"),
        box((edge + 0.75, shoulder_y, edge + 2.5), (low - 0.25, top_y, far - 2.5), "wool"),
        box((high + 0.25, shoulder_y, edge + 2.5), (far - 0.75, top_y, far - 2.5), "wool"),
        box((low, 1.5, low), (high, 3.5, high), "hemp"),
        box((low, 0, low), (high, 1.5, high), "wood"),
    ]
    for pos in range(int(low + 2), int(high - 1), 4):
        inner_edge = edge + 1.25
        opposite_edge = 16 * n - inner_edge - 0.75
        for end in (inner_edge, opposite_edge):
            parts.append(box((pos, top_y, end), (pos + 0.5, top_y + 0.0625, end + 0.75), "stitch"))
            parts.append(box((end, top_y, pos), (end + 0.75, top_y + 0.0625, pos + 0.5), "stitch"))
    button_centers = [8] if n == 1 else range(int(low + 4), int(high - 3), 8)
    for x in button_centers:
        for z in button_centers:
            parts.append(box((x - 0.5, 3.5, z - 0.5), (x + 0.5, 3.625, z + 0.5), "linen"))
    return parts


def render_preview(path):
    import importlib.util
    cot_path = os.path.join(ROOT, "tools", "make_prisoner_cot.py")
    spec = importlib.util.spec_from_file_location("cot_preview", cot_path)
    cot = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cot)
    texture_names = {"wood": "prison_wood", "hemp": "prisoner_mattress", "wool": "prisoner_blanket",
                     "linen": "prisoner_pillow", "stitch": "prisoner_blanket"}
    textures = {k: Image.open(os.path.join(ROOT, "assets", NS, "textures", "block", f"{v}.png")).convert("RGBA")
                for k, v in texture_names.items()}
    textures["stitch"] = Image.new("RGBA", (16, 16), (66, 70, 75, 255))
    cot_textures = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(), "mattress": cot.draw_mattress(),
                    "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    cot_parts = cot.head_elements(z_off=-8.0, allow_cull=False) + cot.foot_elements(z_off=8.0, allow_cull=False)
    bg = (139, 139, 139, 255)
    sheet = Image.new("RGBA", (1600, 940), bg)
    draw = ImageDraw.Draw(sheet)
    draw.text((28, 20), "Animal bed scale study", fill=(20, 20, 20, 255))
    cards = [(24, 56, "1x1 - wolf", 1, 420), (548, 56, "2x2 - cow", 2, 420), (1072, 56, "3x3 - ravager", 3, 420)]
    for x, y, label, n, size in cards:
        draw.text((x + 12, y), label, fill=(20, 20, 20, 255))
        scale = 7.0
        model = elements(n)
        center = 8 * n
        animal = [box((center - 3 * n, 3.5, center - 2.5 * n),
                      (center + 3 * n, 3.5 + 2 * n, center + 2.5 * n), "animal")]
        coats = {1: (105, 100, 88, 255), 2: (156, 135, 92, 255), 3: (92, 91, 86, 255)}
        animal_tex = dict(textures, animal=Image.new("RGBA", (16, 16), coats[n]))
        img = cot.render_iso(model + animal, animal_tex, size=size, yaw_deg=225, pitch_deg=30, scale=scale,
                             center=(8*n, 4, 8*n))
        sheet.alpha_composite(img, (x + (420-size)//2, y + 28))
    # Cot shown at matching footprint scale as a furniture peer.
    draw.text((28, 496), "Cot peer", fill=(20, 20, 20, 255))
    cot_img = cot.render_iso(cot_parts, cot_textures, size=390, yaw_deg=225, pitch_deg=30, scale=7.5, center=(8, 6, 8))
    sheet.alpha_composite(cot_img, (38, 526))
    trough_model = json.load(open(os.path.join(ROOT, "assets", NS, "models", "block", "feed_trough.json"), encoding="utf-8"))
    trough_tex = {}
    for key, value in trough_model["textures"].items():
        name = value.rsplit("/", 1)[-1]
        trough_tex[key] = Image.open(os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")).convert("RGBA")
    draw.text((500, 496), "1x1 beside trough / angle A", fill=(20, 20, 20, 255))
    draw.text((1050, 496), "1x1 beside trough / angle B", fill=(20, 20, 20, 255))
    trough = [{**el, "from": [el["from"][0] + 20, el["from"][1], el["from"][2]],
               "to": [el["to"][0] + 20, el["to"][1], el["to"][2]]} for el in trough_model["elements"]]
    for x, yaw in ((500, 225), (1050, 45)):
        img = cot.render_iso(elements() + trough, dict(textures, **trough_tex), size=480, yaw_deg=yaw, pitch_deg=30,
                             scale=13, center=(18, 4, 8))
        sheet.alpha_composite(img, (x, 526))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.convert("RGB").save(path)


def main():
    model = {"parent": "minecraft:block/block", "textures": MATERIALS, "elements": elements()}
    path = os.path.join(ROOT, "assets", NS, "models", "block", "animal_bed.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    texture = os.path.join(ROOT, "assets", NS, "textures", "block", "animal_bed_stitch.png")
    Image.new("RGBA", (16, 16), (66, 70, 75, 255)).save(texture)
    with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(model, fh, indent=2)
        fh.write("\n")

    block_path = os.path.join(ROOT, "data", NS, "sunrise", "block", "animal_bed.json")
    with open(block_path, encoding="utf-8") as fh:
        block = json.load(fh)
    block["shapes"]["default"] = [
        [value / 16 for value in (*part["from"], *part["to"])]
        for part in model["elements"] if part["faces"]["up"]["texture"] in {"#wood", "#wool", "#hemp"}
    ]
    with open(block_path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(block, fh, indent=2)
        fh.write("\n")


if __name__ == "__main__":
    main()
    if len(sys.argv) > 2 and sys.argv[1] == "--preview":
        render_preview(sys.argv[2])
