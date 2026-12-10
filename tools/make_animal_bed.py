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
    "stitch": f"{NS}:block/prisoner_blanket",
    "particle": f"{NS}:block/prisoner_blanket",
}


def box(lo, hi, material):
    faces = {side: {"texture": f"#{material}"} for side in ("north", "south", "east", "west", "up", "down")}
    return {"from": list(lo), "to": list(hi), "faces": faces}


def elements(n=1):
    """Return one continuous bed; n is only used to stage larger review mockups."""
    edge = float(n)
    rim = 3.0 if n == 1 else 4.5
    low = edge + rim
    high = 16 * n - low
    far = 16 * edge - edge
    top_y = 6 if n == 1 else (7 if n == 2 else 8)
    roll_y = 5.25 if n == 1 else top_y - 1
    parts = [
        box((edge, 0, 2*edge), (far, 1.5, 14*edge), "wood"),
        box((2*edge, 0, edge), (14*edge, 1.5, far), "wood"),
        box((low, 1.5, edge), (high, roll_y, low), "wool"),
        box((low, 1.5, high), (high, roll_y, far), "wool"),
        box((edge, 1.5, low), (low, roll_y, high), "wool"),
        box((high, 1.5, low), (far, roll_y, high), "wool"),
        box((low + 1, roll_y, 2*edge), (high - 1, top_y, low), "wool"),
        box((low + 1, roll_y, high), (high - 1, top_y, 14*edge), "wool"),
        box((2*edge, roll_y, low + 1), (low, top_y, high - 1), "wool"),
        box((high, roll_y, low + 1), (14*edge, top_y, high - 1), "wool"),
        box((low, 1.5, low), (high, 3.5, high), "hemp"),
    ]
    if n == 1:
        # Small dark stitches sit on the inner roll at regular intervals.
        for pos in (5, 9, 13):
            parts.extend((
                box((pos, 5.75, 2.5), (pos + 0.75, 6, 3.5), "stitch"),
                box((pos, 5.75, 12.5), (pos + 0.75, 6, 13.5), "stitch"),
                box((2.5, 5.75, pos), (3.5, 6, pos + 0.75), "stitch"),
                box((12.5, 5.75, pos), (13.5, 6, pos + 0.75), "stitch"),
            ))
        parts.append(box((7.25, 3.5, 7.25), (8.75, 3.75, 8.75), "linen"))
    else:
        # Preview-only stitch and button marks repeat across the larger uninterrupted cushion.
        for p in range(int(low + 2), int(high - 2), 5):
            parts.extend((box((p, top_y - .25, edge + 1.5), (p + .75, top_y, edge + 2.5), "stitch"),
                          box((p, top_y - .25, far - 2.5), (p + .75, top_y, far - 1.5), "stitch")))
        for x in range(int(low + 3), int(high - 2), 8):
            for z in range(int(low + 3), int(high - 2), 8):
                parts.append(box((x, 3.5, z), (x + 1, 3.75, z + 1), "linen"))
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
        scale = 4.4
        model = elements(n)
        animal = [
            box((5*n, 3.5, 6*n), (10*n, 6.5, 10*n), "animal"),
            box((9*n, 4.5, 6*n), (12*n, 7.5, 9*n), "animal"),
            box((6*n, 2, 6*n), (7*n, 3.5, 7*n), "animal"),
            box((9*n, 2, 6*n), (10*n, 3.5, 7*n), "animal"),
            box((6*n, 2, 9*n), (7*n, 3.5, 10*n), "animal"),
            box((9*n, 2, 9*n), (10*n, 3.5, 10*n), "animal"),
            box((11*n, 7, 7*n), (11.5*n, 9*n, 7.5*n), "animal"),
        ]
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
    with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(model, fh, indent=2)
        fh.write("\n")


if __name__ == "__main__":
    main()
    if len(sys.argv) > 2 and sys.argv[1] == "--preview":
        render_preview(sys.argv[2])
