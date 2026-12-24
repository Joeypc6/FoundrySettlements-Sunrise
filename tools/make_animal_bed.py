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


def fleece_texture(base, pinch_spacing=None):
    """Draw an original 16x16 fleece weave with irregular small wool clumps."""
    image = Image.new("RGBA", (16, 16), (*base, 255))
    draw = ImageDraw.Draw(image)
    shades = [tuple(max(0, min(255, c + delta)) for c in base) for delta in (-8, -3, 3, 7)]
    clumps = [
        (0, 0, 2, 2, 2), (4, 0, 6, 1, 1), (9, 0, 11, 2, 3), (13, 0, 15, 2, 0),
        (1, 4, 3, 6, 1), (5, 3, 7, 5, 3), (9, 4, 11, 6, 0), (13, 4, 15, 5, 2),
        (0, 8, 2, 10, 3), (4, 8, 6, 10, 0), (8, 8, 10, 10, 2), (12, 8, 15, 9, 1),
        (1, 12, 3, 15, 2), (5, 12, 7, 14, 1), (9, 12, 11, 15, 3), (13, 12, 15, 14, 0),
    ]
    for x0, y0, x1, y1, shade in clumps:
        draw.rectangle((x0, y0, x1, y1), fill=(*shades[shade], 255))
    if pinch_spacing:
        interval = max(2, round(6 / (0.8 * pinch_spacing)))
        for cy in (1, 7, 13):
            for cx in range(interval // 2, 16, interval):
                draw.rectangle((cx - 1, cy - 1, cx + 1, cy + 1), fill=(*shades[1], 255))
                draw.point((cx, cy), fill=(*shades[0], 255))
    return image


def cushion_elements(n, rim_key, cloth_key):
    """Build an open raised fleece rim around a level inset cloth center."""
    if n == 1:
        outer_min, outer_max = 1, 15
        inner_min, inner_max = 3, 13
        elements = []

        def add_ring(y0, y1, ring_min, ring_max, width, top=False):
            def add_piece(x0, z0, x1, z1):
                part = box((x0, y0, z0), (x1, y1, z1), rim_key)
                if top:
                    part["faces"]["up"]["texture"] = "#rim_top"
                    part["faces"]["up"]["uv"] = [0, 0, min(16, x1 - x0), min(16, z1 - z0)]
                elements.append(part)

            add_piece(ring_min + width, ring_min, ring_max - width, ring_min + width)
            add_piece(ring_min + width, ring_max - width, ring_max - width, ring_max)
            add_piece(ring_min, ring_min + width, ring_min + width, ring_max - width)
            add_piece(ring_max - width, ring_min + width, ring_max, ring_max - width)
            if width == 2:
                for x_side, z_side in ((0, 0), (0, 1), (1, 0), (1, 1)):
                    x_cells = range(ring_min, ring_min + 2) if x_side == 0 else range(ring_max - 2, ring_max)
                    z_cells = range(ring_min, ring_min + 2) if z_side == 0 else range(ring_max - 2, ring_max)
                    outside_x = ring_min if x_side == 0 else ring_max - 1
                    outside_z = ring_min if z_side == 0 else ring_max - 1
                    for x0 in x_cells:
                        for z0 in z_cells:
                            if (x0, z0) != (outside_x, outside_z):
                                add_piece(x0, z0, x0 + 1, z0 + 1)

        add_ring(0, 3, outer_min, outer_max, 2)
        add_ring(3, 5, outer_min + 1, outer_max - 1, 1, top=True)
        center = box((inner_min, 0, inner_min), (inner_max, 3, inner_max), cloth_key)
        center["faces"]["up"]["uv"] = [0, 0, inner_max - inner_min, inner_max - inner_min]
        elements.append(center)
        assert min(part["from"][1] for part in elements) == 0
        assert max(part["to"][1] for part in elements) == 5
        assert (inner_max - inner_min, inner_max - inner_min) == (10, 10)
        assert min(part["from"][1] for part in elements if part["faces"]["up"]["texture"] == f"#{cloth_key}") == 0
        assert max(part["to"][1] for part in elements if part["faces"]["up"]["texture"] == f"#{cloth_key}") == 3
        assert max(part["to"][1] for part in elements if part["faces"]["up"]["texture"] in {f"#{rim_key}", "#rim_top"}) - 3 == 2
        for index, first in enumerate(elements):
            for second in elements[index + 1:]:
                assert any(first["to"][axis] <= second["from"][axis] or second["to"][axis] <= first["from"][axis]
                           for axis in range(3)), "1x1 model parts must not overlap"
        return elements

    width = n + 2
    bottom_width, middle_width, top_width = width - 1, width, width - 1
    assert (bottom_width, middle_width, top_width) == (n + 1, n + 2, n + 1)
    outer_min, outer_max = 1, 16 * n - 1
    inner_min, inner_max = outer_min + middle_width, outer_max - middle_width
    elements = []

    def ring_layer(y0, y1, ring_width, outer_inset, top=False):
        layer_min, layer_max = outer_min + outer_inset, outer_max - outer_inset

        def add_piece(x0, z0, x1, z1):
            if x1 <= x0 or z1 <= z0:
                return
            part = box((x0, y0, z0), (x1, y1, z1), rim_key)
            if top:
                part["faces"]["up"]["texture"] = "#rim_top"
                part["faces"]["up"]["uv"] = [0, 0, min(16, x1 - x0), min(16, z1 - z0)]
            elements.append(part)

        add_piece(layer_min + ring_width, layer_min, layer_max - ring_width, layer_min + ring_width)
        add_piece(layer_min + ring_width, layer_max - ring_width, layer_max - ring_width, layer_max)
        add_piece(layer_min, layer_min + ring_width, layer_min + ring_width, layer_max - ring_width)
        add_piece(layer_max - ring_width, layer_min + ring_width, layer_max, layer_max - ring_width)
        for depth in range(min(2, ring_width)):
            cut = 2 - depth
            add_piece(layer_min + cut, layer_min + depth, layer_min + ring_width, layer_min + depth + 1)
            add_piece(layer_max - ring_width, layer_min + depth, layer_max - cut, layer_min + depth + 1)
            add_piece(layer_min + cut, layer_max - depth - 1, layer_min + ring_width, layer_max - depth)
            add_piece(layer_max - ring_width, layer_max - depth - 1, layer_max - cut, layer_max - depth)
        if ring_width > 2:
            add_piece(layer_min, layer_min + 2, layer_min + ring_width, layer_min + ring_width)
            add_piece(layer_max - ring_width, layer_min + 2, layer_max, layer_min + ring_width)
            add_piece(layer_min, layer_max - ring_width, layer_min + ring_width, layer_max - 2)
            add_piece(layer_max - ring_width, layer_max - ring_width, layer_max, layer_max - 2)

    ring_layer(0, 3.0, bottom_width, 1)
    ring_layer(3.0, 4.7, middle_width, 0)
    ring_layer(4.7, 5.5, top_width, 1, top=True)
    center = box((inner_min, 0, inner_min), (inner_max, 2.0, inner_max), cloth_key)
    center["faces"]["up"]["uv"] = [0, 0, min(16, inner_max - inner_min), min(16, inner_max - inner_min)]
    elements.append(center)
    center_top = center["to"][1]
    rim_top = max(el["to"][1] for el in elements if el["faces"]["up"]["texture"] in {f"#{rim_key}", "#rim_top"})
    assert center_top == 2.0 and rim_top > center_top, "cushion center must stay at y=2 below the raised rim"
    return elements


def front_offset(front, index, n):
    """Cell offset of `index` from the origin cell; mirrors core/bed_place.rs with extend = opposite(front)."""
    right, forward = index % n, index // n
    return {"south": (right, -forward), "west": (forward, -right),
            "north": (-right, forward), "east": (-forward, right)}[front]


def cell_position(front, index, n):
    dx, dz = front_offset(front, index, n)
    cells = [front_offset(front, i, n) for i in range(n * n)]
    return dx - min(c[0] for c in cells), dz - min(c[1] for c in cells)


def slice_cell(parts, col, row):
    """The part of a whole-bed model inside one block, in that block's coordinates."""
    out = []
    for part in parts:
        lo, hi = list(part["from"]), list(part["to"])
        cut = {}
        for axis, base, low_side, high_side in ((0, col * 16, "west", "east"), (2, row * 16, "north", "south")):
            cut[low_side] = lo[axis] < base
            cut[high_side] = hi[axis] > base + 16
            lo[axis] = max(lo[axis], base) - base
            hi[axis] = min(hi[axis], base + 16) - base
        if lo[0] >= hi[0] or lo[2] >= hi[2]:
            continue
        faces = {side: {"texture": spec["texture"]} for side, spec in part["faces"].items() if not cut.get(side)}
        out.append({"from": lo, "to": hi, "faces": faces})
    return out


def shrink(parts, n):
    """The whole bed scaled into one block, for the item model."""
    out = []
    for part in parts:
        lo, hi = list(part["from"]), list(part["to"])
        for axis in (0, 2):
            lo[axis] = round(lo[axis] / n, 4)
            hi[axis] = round(hi[axis] / n, 4)
        faces = {side: {"texture": spec["texture"]} for side, spec in part["faces"].items()}
        out.append({"from": lo, "to": hi, "faces": faces})
    return out


def save_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(data, fh, indent=2)
        fh.write("\n")


FRONTS = ("north", "east", "south", "west")
SIZES = {
    "medium": (2, {"pattern": ["WPW", "WWW", "PPP"], "key": {"W": "#minecraft:wool", "P": "#minecraft:planks"}}),
    "large": (3, {"pattern": ["WWW", "WWW", "LLL"], "key": {"W": "#minecraft:wool", "L": "#minecraft:logs"}}),
}


def write_big(name, n, recipe, textures):
    block_id = f"{name}_animal_bed"
    whole = cushion_elements(n, "rim", "cloth")
    assets = os.path.join(ROOT, "assets", NS)
    data = os.path.join(ROOT, "data", NS)
    models = {}
    for row in range(n):
        for col in range(n):
            model = f"{block_id}_{col}_{row}"
            models[(col, row)] = model
            save_json(os.path.join(assets, "models", "block", f"{model}.json"),
                      {"parent": "minecraft:block/block", "textures": textures, "elements": slice_cell(whole, col, row)})
    variants, shapes = {}, {}
    for front in FRONTS:
        for index in range(n * n):
            cell = cell_position(front, index, n)
            variants[f"facing={front},index={index}"] = {"model": f"{NS}:block/{models[cell]}"}
            shapes[f"{front},{index}"] = [[v / 16 for v in (*p["from"], *p["to"])] for p in slice_cell(whole, *cell)]
    save_json(os.path.join(assets, "blockstates", f"{block_id}.json"), {"variants": variants})
    save_json(os.path.join(assets, "models", "item", f"{block_id}.json"),
              {"parent": "minecraft:block/block", "textures": textures, "elements": shrink(whole, n)})
    save_json(os.path.join(assets, "items", f"{block_id}.json"),
              {"model": {"type": "minecraft:model", "model": f"{NS}:item/{block_id}"}})
    save_json(os.path.join(data, "sunrise", "block", f"{block_id}.json"), {
        "template": "minecraft:white_glazed_terracotta",
        "properties": {"hardness": 2.0, "explosion_resistance": 3.0, "sounds": "minecraft:white_wool",
                       "occludes": False, "push_reaction": "POPPED"},
        "state_properties": {"index": {"type": "enum", "values": [str(i) for i in range(n * n)]}},
        "default_state": {"index": "0"},
        "shapes": {"properties": ["facing", "index"], "values": shapes},
    })
    save_json(os.path.join(data, "recipe", f"{block_id}.json"), {
        "type": "minecraft:crafting_shaped", "category": "decorations", **recipe,
        "result": {"id": f"{NS}:{block_id}", "count": 1}})
    save_json(os.path.join(data, "loot_table", "blocks", f"{block_id}.json"), {
        "type": "minecraft:block",
        "pools": [{
            "rolls": 1,
            "entries": [{
                "type": "minecraft:item", "name": f"{NS}:{block_id}",
                "condition": {"type": "minecraft:match_block", "blocks": f"{NS}:{block_id}", "state": {"index": "0"}},
            }],
            "condition": {"type": "minecraft:survives_explosion"},
        }],
        "random_sequence": f"{NS}:blocks/{block_id}",
    })


def render_sizes(path):
    """1x1, 2x2 and 3x3 side by side at one scale."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("cot_preview", os.path.join(ROOT, "tools", "make_prisoner_cot.py"))
    cot = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cot)
    load = lambda name: Image.open(os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")).convert("RGBA")
    textures = {"rim": load("animal_bed_rim"), "rim_top": load("animal_bed_rim_top"), "cloth": load("animal_bed_center")}
    sheet = Image.new("RGBA", (1300, 420), (139, 139, 139, 255))
    draw = ImageDraw.Draw(sheet)
    x = 10
    for n, label, width in ((1, "animal bed 1x1", 240), (2, "medium animal bed 2x2", 420), (3, "large animal bed 3x3", 600)):
        draw.text((x + 8, 10), label, fill=(20, 20, 20, 255))
        image = cot.render_iso(cushion_elements(n, "rim", "cloth"), textures, size=width, yaw_deg=225, pitch_deg=35,
                               scale=8.0, center=(8 * n, 3.0, 8 * n))
        sheet.alpha_composite(image, (x, (420 - width) // 2 if width < 420 else -90))
        x += width + 10
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.convert("RGB").save(path, optimize=True)


def render_cushion_options(path):
    import importlib.util
    cot_path = os.path.join(ROOT, "tools", "make_prisoner_cot.py")
    spec = importlib.util.spec_from_file_location("cot_preview", cot_path)
    cot = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cot)

    palette = ("Selected palette A · cream fleece rim / warm brown center", ((222, 210, 186), (150, 112, 82)))
    trough_model = json.load(open(os.path.join(ROOT, "assets", NS, "models", "block", "feed_trough.json"), encoding="utf-8"))
    trough_tex = {}
    for key, value in trough_model["textures"].items():
        name = value.rsplit("/", 1)[-1]
        trough_tex[key] = Image.open(os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")).convert("RGBA")
    iron = Image.open(os.path.join(ROOT, "assets", NS, "textures", "block", "prison_iron.png")).convert("RGBA")
    iron_block = [box((0, 0, 0), (16, 16, 16), "iron")]
    gray = (139, 139, 139, 255)
    sheet = Image.new("RGBA", (2020, 420), gray)
    draw = ImageDraw.Draw(sheet)
    draw.text((20, 10), "Animal cushion | selected palette A | cream fleece rim / warm brown center", fill=(24, 24, 24, 255))
    draw.text((20, 25), "1x1, 2x2 and 3x3 at the same block scale | gray background RGB 139", fill=(24, 24, 24, 255))

    for row, (label, (rim_rgb, cloth_rgb)) in enumerate((palette,)):
        y0 = 42 + row * 370
        draw.text((20, y0), label, fill=(24, 24, 24, 255))
        texmap = {"rim": fleece_texture(rim_rgb), "rim_top": fleece_texture(rim_rgb, pinch_spacing=1),
                  "cloth": fleece_texture(cloth_rgb),
                  "wood": Image.new("RGBA", (16, 16), (106, 78, 52, 255)),
                  "iron": iron}
        columns = [("1x1 angle A", 1, 225), ("1x1 angle B", 1, 45),
                   ("2x2", 2, 225), ("3x3", 3, 225), ("Trough ref", 0, 225),
                   ("Iron ref", -1, 225)]
        x_positions = [18, 350, 682, 1014, 1346, 1678]
        for (title, n, yaw), x in zip(columns, x_positions):
            draw.text((x + 4, y0 + 18), title, fill=(24, 24, 24, 255))
            if n > 0:
                elements = cushion_elements(n, "rim", "cloth")
                size = 320
                scale = 4.5
                center = (8 * n, 5.0, 8 * n)
                tex = dict(texmap, rim_top=fleece_texture(rim_rgb, pinch_spacing=n))
            elif n == 0:
                elements = trough_model["elements"]
                size, scale, center, tex = 320, 4.5, (8, 5, 8), trough_tex
            else:
                elements = iron_block
                size, scale, center, tex = 320, 4.5, (8, 8, 8), {"iron": iron}
            image = cot.render_iso(elements, tex, size=size, yaw_deg=yaw, pitch_deg=30,
                                   scale=scale, center=center)
            sheet.alpha_composite(image, (x, y0 + 28))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.convert("RGB").save(path)


def main():
    palette_a = {"rim": "animal_bed_rim", "rim_top": "animal_bed_rim_top", "cloth": "animal_bed_center"}
    model = {
        "parent": "minecraft:block/block",
        "textures": {
            "rim": f"{NS}:block/{palette_a['rim']}",
            "rim_top": f"{NS}:block/{palette_a['rim_top']}",
            "cloth": f"{NS}:block/{palette_a['cloth']}",
            "particle": f"{NS}:block/{palette_a['rim']}",
        },
        "elements": cushion_elements(1, "rim", "cloth"),
    }
    path = os.path.join(ROOT, "assets", NS, "models", "block", "animal_bed.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    texture_dir = os.path.join(ROOT, "assets", NS, "textures", "block")
    os.makedirs(texture_dir, exist_ok=True)
    fleece_texture((222, 210, 186)).save(os.path.join(texture_dir, f"{palette_a['rim']}.png"))
    fleece_texture((222, 210, 186), pinch_spacing=1).save(os.path.join(texture_dir, f"{palette_a['rim_top']}.png"))
    fleece_texture((150, 112, 82)).save(os.path.join(texture_dir, f"{palette_a['cloth']}.png"))
    with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(model, fh, indent=2)
        fh.write("\n")

    block_path = os.path.join(ROOT, "data", NS, "sunrise", "block", "animal_bed.json")
    with open(block_path, encoding="utf-8") as fh:
        block = json.load(fh)
    block["shapes"]["default"] = [
        [value / 16 for value in (*part["from"], *part["to"])] for part in model["elements"]
    ]
    with open(block_path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(block, fh, indent=2)
        fh.write("\n")

    for name, (n, recipe) in SIZES.items():
        write_big(name, n, recipe, model["textures"])
    render_sizes(os.path.join(ROOT, "docs", "art", "animal-beds-600.png"))


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--options-preview":
        render_cushion_options(sys.argv[2])
    else:
        main()
    if len(sys.argv) > 2 and sys.argv[1] == "--preview":
        render_preview(sys.argv[2])
