"""ANIMALS H4: a symmetric wool-and-hemp animal cushion."""
import json
import os
import sys

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
MATERIALS = {
    "wood": f"{NS}:block/prison_wood",
    "iron": f"{NS}:block/prison_iron",
    "hemp": f"{NS}:block/prisoner_mattress",
    "wool": f"{NS}:block/prisoner_blanket",
    "particle": f"{NS}:block/prisoner_blanket",
}


def box(lo, hi, material):
    faces = {side: {"texture": f"#{material}"} for side in ("north", "south", "east", "west", "up", "down")}
    return {"from": list(lo), "to": list(hi), "faces": faces}


def elements():
    parts = [
        box((1, 0, 2), (15, 2, 14), "wood"),
        box((2, 0, 1), (14, 2, 15), "wood"),
        box((3, 2, 2), (13, 4, 14), "hemp"),
        box((2, 2, 3), (14, 4, 13), "hemp"),
        box((3, 4, 3), (13, 5, 13), "wool"),
        box((3, 4, 2), (13, 5, 5), "wool"),
        box((3, 4, 11), (13, 5, 14), "wool"),
        box((2, 4, 3), (5, 5, 13), "wool"),
        box((11, 4, 3), (14, 5, 13), "wool"),
        box((4, 5, 3), (12, 6, 6), "wool"),
        box((4, 5, 10), (12, 6, 13), "wool"),
        box((3, 5, 4), (6, 6, 12), "wool"),
        box((10, 5, 4), (13, 6, 12), "wool"),
        box((1, 2, 1), (4, 4, 4), "iron"),
        box((12, 2, 1), (15, 4, 4), "iron"),
        box((1, 2, 12), (4, 4, 15), "iron"),
        box((12, 2, 12), (15, 4, 15), "iron"),
    ]
    return parts


def render_preview(path):
    import importlib.util

    cot_path = os.path.join(ROOT, "tools", "make_prisoner_cot.py")
    spec = importlib.util.spec_from_file_location("prisoner_cot_preview", cot_path)
    cot = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cot)
    texture_paths = {
        "wood": "prison_wood",
        "iron": "prison_iron",
        "hemp": "prisoner_mattress",
        "wool": "prisoner_blanket",
    }
    tex_map = {}
    for key, name in texture_paths.items():
        tex_map[key] = Image.open(os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")).convert("RGBA")
    cushion = elements()
    cushion_textures = dict(tex_map)
    trough_model = json.load(open(os.path.join(ROOT, "assets", NS, "models", "block", "feed_trough.json"), encoding="utf-8"))
    trough_tex = {}
    for key, value in trough_model["textures"].items():
        name = value.rsplit("/", 1)[-1]
        image_path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")
        trough_tex[key] = Image.open(image_path).convert("RGBA")
    cot_tex = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(), "mattress": cot.draw_mattress(), "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    cot_parts = cot.head_elements(z_off=-8.0, allow_cull=False) + cot.foot_elements(z_off=8.0, allow_cull=False)

    sheet = Image.new("RGBA", (1440, 920), (34, 36, 42, 255))
    draw = ImageDraw.Draw(sheet)
    draw.text((32, 24), "Animal cushion scale study — same symmetric cushion geometry", fill=(242, 242, 246, 255))
    panels = [
        (24, 64, "1×1 · angle A", 1, 225, 9.0, 448),
        (496, 64, "1×1 · angle B", 1, 45, 9.0, 448),
        (968, 64, "1×1 beside trough", 1, 225, 9.0, 448),
        (24, 410, "2×2 beside prisoner's cot", 2, 225, 3.0, 660),
        (744, 410, "3×3 beside prisoner's cot", 3, 225, 3.0, 660),
    ]
    for x, y, title, n, yaw, scale, panel_width in panels:
        panel_height = 320 if y < 400 else 400
        panel_size = 280 if y < 400 else 360
        draw.rounded_rectangle((x, y, x + panel_width, y + panel_height), radius=12, fill=(48, 52, 60, 255), outline=(96, 102, 114, 255), width=2)
        draw.text((x + 18, y + 14), title, fill=(235, 237, 242, 255))
        scaled = [{**el, "from": [el["from"][0] * n, el["from"][1], el["from"][2] * n], "to": [el["to"][0] * n, el["to"][1], el["to"][2] * n]} for el in cushion]
        if n == 1 and title.endswith("trough"):
            trough = [{**el, "from": [el["from"][0] + 20, el["from"][1], el["from"][2]], "to": [el["to"][0] + 20, el["to"][1], el["to"][2]]} for el in trough_model["elements"]]
            image = cot.render_iso(scaled + trough, {**cushion_textures, **trough_tex}, size=panel_size, yaw_deg=yaw, pitch_deg=30, scale=scale, center=(18, 4, 8))
        elif n > 1:
            xoff = 26
            beside_cot = [{**el, "from": [el["from"][0] + xoff, el["from"][1], el["from"][2]], "to": [el["to"][0] + xoff, el["to"][1], el["to"][2]]} for el in scaled]
            image = cot.render_iso(beside_cot + cot_parts, {**cushion_textures, **cot_tex}, size=panel_size, yaw_deg=yaw, pitch_deg=30, scale=scale, center=(xoff + 8 * n, 8, 8 * n))
        else:
            image = cot.render_iso(scaled, cushion_textures, size=panel_size, yaw_deg=yaw, pitch_deg=30, scale=scale, center=(8, 4, 8))
        sheet.alpha_composite(image, (x + (panel_width - panel_size) // 2, y + 30))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.convert("RGB").save(path)
    print(f"Saved cushion review image: {path}")


def main():
    model = {
        "parent": "minecraft:block/block",
        "textures": MATERIALS,
        "elements": elements(),
    }
    path = os.path.join(ROOT, "assets", NS, "models", "block", "animal_bed.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(model, fh, indent=2)
        fh.write("\n")
    print(f"Wrote symmetric animal cushion model ({len(model['elements'])} parts), reusing cot materials.")


if __name__ == "__main__":
    main()
    if len(sys.argv) > 2 and sys.argv[1] == "--preview":
        render_preview(sys.argv[2])
