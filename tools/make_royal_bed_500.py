"""Generate the original padded royal double bed art for issue #500."""
import importlib.util
import json
import os
import sys

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
WIDTH = 32
LENGTH = 32
ART_PROMPT = "Original hand-built royal four-poster bed in the Foundry prisoner's cot family: 32 wide by 32 long, two side-by-side sleepers, dark warm timber, muted red bedding, a short dark-red cloth valance with a restrained gold edge under the upper canopy beams, four tall canopy posts with an open frame and no roof, exactly two clearly separate linen pillows at the head. Fine pixel weave, no bevel or panel lines."
IMAGE_CREDITS = 0
TEX_DIR = os.path.join(ROOT, "assets", NS, "textures", "block")
MODEL_DIR = os.path.join(ROOT, "assets", NS, "models", "block")
ITEM_DIR = os.path.join(ROOT, "assets", NS, "models", "item")


def box(a, b, material, uv=None):
    face = {"texture": "#" + material}
    if uv is not None:
        face["uv"] = uv
    return {"from": list(a), "to": list(b), "faces": {side: dict(face) for side in ("down", "up", "north", "south", "west", "east")}}


def elements():
    width = WIDTH
    length = LENGTH
    center = width // 2
    parts = [
        box((1, 2, 1), (width - 1, 4, length - 1), "wood"),
        box((2, 4, 2), (width - 2, 5, length - 2), "hemp"),
        box((3, 5, 3), (center - 2, 8, 10), "linen"),
        box((center + 2, 5, 3), (width - 3, 8, 10), "linen"),
        box((2, 5, 10), (width - 2, 6, length - 3), "wool"),
        box((2, 6, 11), (width - 2, 7, length - 3), "wool"),
        box((1, 1, 1), (3, 30, 3), "wood"),
        box((width - 3, 1, 1), (width - 1, 30, 3), "wood"),
        box((1, 1, length - 3), (3, 30, length - 1), "wood"),
        box((width - 3, 1, length - 3), (width - 1, 30, length - 1), "wood"),
        box((2, 4, 1), (width - 2, 6, 2), "wood"),
        box((2, 9, 1), (width - 2, 11, 2), "wood"),
        box((3, 6, 1), (width - 3, 9, 2), "wood"),
        box((2, 6, 2), (3, 9, 3), "iron"),
        box((width - 3, 6, 2), (width - 2, 9, 3), "iron"),
        box((center - 1, 7, 1), (center + 1, 9, 2), "iron"),
        box((1, 3, 2), (2, 4, length - 2), "wood"),
        box((width - 2, 3, 2), (width - 1, 4, length - 2), "wood"),
        box((2, 3, length - 2), (width - 2, 4, length - 1), "wood"),
        box((2, 27, 2), (width - 2, 29, 3), "wood"),
        box((2, 27, length - 3), (width - 2, 29, length - 2), "wood"),
        box((2, 27, 3), (3, 29, length - 3), "wood"),
        box((width - 3, 27, 3), (width - 2, 29, length - 3), "wood"),
        box((3.25, 24, 3.01), (width - 3.25, 27, 3.5), "valance"),
        box((3.25, 24, length - 3.5), (width - 3.25, 27, length - 3.01), "valance"),
        box((3.01, 24, 3.25), (3.5, 27, length - 3.25), "valance"),
        box((width - 3.5, 24, 3.25), (width - 3.01, 27, length - 3.25), "valance"),
        box((3.25, 23.5, 3.01), (width - 3.25, 24, 3.5), "gold"),
        box((3.25, 23.5, length - 3.5), (width - 3.25, 24, length - 3.01), "gold"),
        box((3.01, 23.5, 3.25), (3.5, 24, length - 3.25), "gold"),
        box((width - 3.5, 23.5, 3.25), (width - 3.01, 24, length - 3.25), "gold"),
        box((2, 26, 2), (4, 27, 4), "gold"),
        box((width - 4, 26, 2), (width - 2, 27, 4), "gold"),
        box((2, 26, length - 4), (4, 27, length - 2), "gold"),
        box((width - 4, 26, length - 4), (width - 2, 27, length - 2), "gold"),
    ]
    for x in (2, width - 3):
        parts.append(box((x, 2, length - 3), (x + 1, 5, length - 2), "iron"))
    return parts


def textures():
    spec = importlib.util.spec_from_file_location("beds498", os.path.join(ROOT, "tools", "make_beds_498.py"))
    beds = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(beds)
    materials = {
        "wood": beds.texture("royal_bed_wood", (82, 57, 38), (54, 37, 25), "wood"),
        "iron": beds.texture("royal_bed_iron", (68, 72, 78), (45, 48, 53), "iron"),
        "hemp": beds.texture("royal_bed_hemp", (188, 174, 144), (132, 118, 94), "cloth"),
        "linen": beds.texture("royal_bed_linen", (212, 204, 188), (168, 158, 142), "cloth"),
        "wool": beds.texture("royal_bed_wool", (112, 48, 55), (76, 34, 40), "cloth"),
        "gold": beds.texture("royal_bed_gold", (151, 119, 63), (101, 78, 43), "iron"),
    }
    valance = Image.new("RGB", (16, 16), (103, 39, 47))
    pixels = valance.load()
    for y in range(16):
        for x in range(16):
            if x in (0, 15) or y in (0, 15):
                pixels[x, y] = (75, 29, 36)
            elif (x + y) % 2 == 0:
                pixels[x, y] = (109, 43, 50)
    materials["valance"] = valance
    valance.save(os.path.join(TEX_DIR, "royal_bed_valance.png"))
    materials["wool"].save(os.path.join(TEX_DIR, "royal_bed_wool.png"))
    return materials


def write_models(parts):
    tex = {name: f"{NS}:block/royal_bed_{name}" for name in ("wood", "iron", "hemp", "linen", "wool", "gold", "valance")}
    tex["particle"] = tex["wool"]
    model = {"parent": "minecraft:block/block", "textures": tex, "elements": parts}
    for folder, data in ((MODEL_DIR, model), (ITEM_DIR, {**model, "display": {
        "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28] * 3},
        "thirdperson_lefthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.28] * 3},
        "firstperson_righthand": {"rotation": [0, 45, 0], "translation": [0, 1.5, 0], "scale": [0.3] * 3},
        "firstperson_lefthand": {"rotation": [0, 225, 0], "translation": [0, 1.5, 0], "scale": [0.3] * 3},
        "ground": {"translation": [0, 3, 0], "scale": [0.2] * 3},
        "gui": {"rotation": [30, 225, 0], "translation": [0, 1.5, 0], "scale": [0.43] * 3},
        "fixed": {"rotation": [0, 90, 0], "translation": [0, 1, 0], "scale": [0.38] * 3},
        "on_shelf": {"rotation": [0, 180, 0], "scale": [0.5] * 3},
    }}),):
        path = os.path.join(folder, "royal_bed.json")
        os.makedirs(folder, exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as stream:
            json.dump(data, stream, indent=2)
            stream.write("\n")
    spec = importlib.util.spec_from_file_location("beds498", os.path.join(ROOT, "tools", "make_beds_498.py"))
    beds = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(beds)
    for x in range(2):
        for z in range(2):
            suffix = ("left" if x == 0 else "right") + ("head" if z == 0 else "foot")
            cell = {"parent": "minecraft:block/block", "textures": tex,
                    "elements": beds.split_elements(parts, x, z)}
            path = os.path.join(MODEL_DIR, f"royal_bed_{suffix}.json")
            with open(path, "w", encoding="utf-8", newline="\n") as stream:
                json.dump(cell, stream, indent=2)
                stream.write("\n")


def contact_sheet(parts, material_map, cot):
    cot_textures = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(), "mattress": cot.draw_mattress(),
                    "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    cot_parts = cot.head_elements(-8, False) + cot.foot_elements(8, False)
    beds_root = os.path.join(ROOT, "assets", NS)
    policy_peers = []
    for label, filename in (("Double bed #498", "double_bed"), ("Animal bed", "animal_bed")):
        model_path = os.path.join(beds_root, "models", "block", filename + ".json")
        if os.path.exists(model_path):
            with open(model_path, encoding="utf-8") as stream:
                peer = json.load(stream)
            textures = {key: Image.open(os.path.join(beds_root, "textures", "block", value.split("/")[-1] + ".png")).convert("RGBA")
                        for key, value in peer["textures"].items() if key != "particle"}
            elements = [{**part, "faces": {side: {**face, "texture": face["texture"].lstrip("#")} for side, face in part["faces"].items()}}
                        for part in peer["elements"]]
        elif filename == "double_bed":
            spec = importlib.util.spec_from_file_location("beds498", os.path.join(ROOT, "tools", "make_beds_498.py"))
            beds = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(beds)
            elements = beds.bed_elements(32, "blue", double=True)
            textures = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(),
                        "hemp": cot.draw_mattress(), "linen": cot.draw_pillow(),
                        "green": beds.cloth_texture("bed_green", (83, 111, 77), ((72, 98, 69), (91, 119, 84), (101, 128, 91))),
                        "blue": beds.cloth_texture("bed_blue", (79, 105, 133), ((68, 91, 118), (88, 116, 144), (97, 123, 151))),
                        "worn": beds.cloth_texture("bed_worn", (139, 126, 104), ((120, 108, 89), (151, 138, 115), (165, 150, 126)))}
        else:
            continue
        policy_peers.append((label, elements, textures))
    peers = [("Royal double bed #500", parts, material_map), ("Prisoner's cot", cot_parts, cot_textures), *policy_peers]
    out = Image.new("RGB", (1500, 760), (139, 139, 139))
    draw = ImageDraw.Draw(out)
    draw.text((24, 12), "Foundry royal double bed — #500 art review", fill=(25, 25, 25))
    render = cot.render_iso
    for i, (label, geometry, maps) in enumerate(peers):
        if i == 0:
            x, y = 20, 48
            draw.text((x + 8, y), f"{label} - {len(geometry)} parts", fill=(25, 25, 25))
            for size, scale, pos, tag in ((200, 4.2, (x, y + 30), "1x"), (400, 8.4, (x + 230, y + 24), "4x")):
                image = render(geometry, maps, size=size, scale=scale, center=(16, 5, 8))
                out.paste(image, pos, image)
                draw.rectangle((pos[0], pos[1], pos[0] + size - 1, pos[1] + size - 1), outline=(45, 45, 45), width=2)
                draw.text((pos[0] + 4, pos[1] + size + 3), tag, fill=(25, 25, 25))
        else:
            col, row = (i - 1) % 2, (i - 1) // 2
            x, y = 700 + col * 390, 48 + row * 350
            draw.text((x + 8, y), f"{label} - {len(geometry)} parts", fill=(25, 25, 25))
            center = (8, 5.5, 8) if i == 1 else (16, 5, 8)
            for size, scale, pos, tag in ((96, 2.8, (x, y + 26), "1x"), (220, 4.8, (x + 130, y + 20), "4x")):
                image = render(geometry, maps, size=size, scale=scale, center=center)
                out.paste(image, pos, image)
                draw.rectangle((pos[0], pos[1], pos[0] + size - 1, pos[1] + size - 1), outline=(45, 45, 45), width=2)
                draw.text((pos[0] + 4, pos[1] + size + 3), tag, fill=(25, 25, 25))
    output = sys.argv[1] if len(sys.argv) > 1 else r"Z:\AE2Converter-build\tmp\art-sheets\beds-500-full-length.png"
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
        contact_sheet(parts, material_map, cot)
    print(f"Generated royal double bed art ({WIDTH} x {LENGTH}, four canopy posts).")


if __name__ == "__main__":
    main()
