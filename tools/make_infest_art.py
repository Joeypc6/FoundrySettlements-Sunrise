"""Build the organic insect hive model, its scripted textures and review sheet."""
import argparse
import json
import io
import os
import subprocess
import sys
import zipfile
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
ASSETS = os.path.join(ROOT, "assets", NS)
SHEET = r"Z:\AE2Converter-build\tmp\art-sheets\hive-400.png"
PEERS = r"Z:\AE2Converter-build\tmp\art-sheets\animals-mobs-hive.png"
HUT_PEERS = r"Z:\AE2Converter-build\tmp\art-sheets\huts-front-back.png"
MINECRAFT_JAR = os.path.join(os.environ["APPDATA"], ".minecraft", "versions", "1.21.5", "1.21.5.jar")
MAX_HIVE_ELEMENTS = 80
CELL = (1, 2, 1)
TIER_RADII = (4.6, 6.1, 6.9, 6.9, 6.3, 5.45, 4.4, 2.85)
BROAD_BULGES = ()
sys.path.insert(0, os.path.dirname(__file__))
import make_prisoner_cot as cot


def put_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    newline = "\r\n" if os.path.exists(path) and b"\r\n" in open(path, "rb").read() else "\n"
    with open(path, "w", encoding="utf-8", newline=newline) as f:
        f.write(json.dumps(data, indent=2) + "\n")


def wax_texture():
    img = Image.new("RGB", (16, 16), (155, 119, 72))
    draw = ImageDraw.Draw(img)
    dark = (121, 88, 51)
    shade = (137, 103, 61)
    light = (174, 137, 85)
    amber = (188, 147, 87)
    for y in range(0, 16, 2):
        draw.line((0, y, 15, y), fill=light)
        draw.line((0, y + 1, 15, y + 1), fill=shade)
    for x, y, color in (
        (1, 0, shade), (2, 0, shade), (5, 1, dark), (6, 1, dark),
        (10, 0, amber), (11, 0, amber), (10, 1, light), (14, 1, dark),
        (2, 2, amber), (3, 2, amber), (3, 3, light), (7, 3, dark),
        (8, 3, dark), (12, 2, shade), (13, 2, shade),
        (0, 5, dark), (1, 5, dark), (5, 4, amber), (6, 4, amber),
        (6, 5, light), (10, 5, dark), (11, 5, dark), (14, 4, shade),
        (1, 6, amber), (2, 6, amber), (4, 7, dark), (5, 7, dark),
        (8, 6, amber), (9, 6, amber), (10, 7, light), (13, 7, dark),
        (1, 9, dark), (2, 9, dark), (5, 8, shade), (6, 8, amber),
        (7, 8, amber), (8, 9, light), (11, 8, amber), (12, 8, amber),
        (13, 9, light), (15, 9, dark), (3, 10, amber), (4, 10, amber),
        (7, 11, dark), (8, 11, dark), (12, 10, shade), (13, 10, shade),
        (0, 13, dark), (1, 13, dark), (5, 12, amber), (6, 12, amber),
        (6, 13, light), (10, 13, dark), (11, 13, dark), (14, 12, amber),
        (2, 14, shade), (3, 14, shade), (7, 15, dark), (8, 15, dark),
        (11, 14, amber), (12, 14, amber), (13, 15, light),
    ):
        draw.point((x, y), fill=color)
    return img


def entry_texture():
    img = Image.new("RGB", (16, 16), (23, 21, 19))
    draw = ImageDraw.Draw(img)
    draw.rectangle((2, 1, 13, 14), fill=(31, 26, 22))
    draw.rectangle((4, 3, 11, 12), fill=(19, 19, 18))
    draw.rectangle((6, 5, 9, 10), fill=(13, 15, 16))
    draw.rectangle((3, 4, 4, 4), fill=(54, 40, 28))
    draw.rectangle((11, 10, 12, 10), fill=(48, 36, 26))
    return img


ENTRY_LEFT = 7
ENTRY_RIGHT = 12
ENTRY_BACK = 5
ENTRY_CELLS = {(x, y, z) for x in range(ENTRY_LEFT, ENTRY_RIGHT) for y in (3, 4) for z in range(ENTRY_BACK)}


def occupancy():
    cells = set()
    center_shift = ((0.25, -0.1), (-0.2, 0.35), (-0.3, -0.1), (0.3, -0.2), (0.1, 0.3), (-0.35, -0.1), (0.1, -0.15), (0.25, 0.1))
    for iy, radius in enumerate(TIER_RADII):
        cy = iy * CELL[1] + CELL[1] / 2
        shift_x, shift_z = center_shift[iy]
        for ix in range(16 // CELL[0]):
            for iz in range(16 // CELL[2]):
                x, z = ix * CELL[0] + CELL[0] / 2, iz * CELL[2] + CELL[2] / 2
                dx, dz = (x - 8) / 1.04 - shift_x, (z - 8) / 0.91 - shift_z
                if dx * dx + dz * dz <= radius ** 2:
                    cells.add((ix, iy, iz))
                else:
                    for bx, by, bz, rx, ry, rz in BROAD_BULGES:
                        if ((x - bx) / rx) ** 2 + ((cy - by) / ry) ** 2 + ((z - bz) / rz) ** 2 <= 1:
                            cells.add((ix, iy, iz))
                            break
    cells.difference_update(ENTRY_CELLS)
    return cells


def hive_elements():
    cells = occupancy()
    elements = []
    for iy in range(len(TIER_RADII)):
        remaining = {(x, z) for x, y, z in cells if y == iy}
        while remaining:
            x0, z0 = min(remaining, key=lambda p: (p[1], p[0]))
            x1 = x0 + 1
            while (x1, z0) in remaining:
                x1 += 1
            z1 = z0 + 1
            while all((x, z1) in remaining for x in range(x0, x1)):
                z1 += 1
            for z in range(z0, z1):
                for x in range(x0, x1):
                    remaining.remove((x, z))
            lo = [x0, 2*iy, z0]
            hi = [x1, 2*iy+2, z1]
            faces = {
                "north": {"texture": "#wax", "uv": [lo[0], 16-hi[1], hi[0], 16-lo[1]]},
                "south": {"texture": "#wax", "uv": [lo[0], 16-hi[1], hi[0], 16-lo[1]]},
                "west": {"texture": "#wax", "uv": [lo[2], 16-hi[1], hi[2], 16-lo[1]]},
                "east": {"texture": "#wax", "uv": [lo[2], 16-hi[1], hi[2], 16-lo[1]]},
                "up": {"texture": "#wax", "uv": [lo[0], lo[2], hi[0], hi[2]]},
                "down": {"texture": "#wax", "uv": [lo[0], lo[2], hi[0], hi[2]]},
            }
            neighbors = {
                "north": ((x, iy, z0-1) for x in range(x0, x1)),
                "south": ((x, iy, z1) for x in range(x0, x1)),
                "west": ((x0-1, iy, z) for z in range(z0, z1)),
                "east": ((x1, iy, z) for z in range(z0, z1)),
                "down": ((x, iy-1, z) for x in range(x0, x1) for z in range(z0, z1)),
                "up": ((x, iy+1, z) for x in range(x0, x1) for z in range(z0, z1)),
            }
            neighbors = {side: tuple(points) for side, points in neighbors.items()}
            faces = {side: face for side, face in faces.items() if not all(c in cells for c in neighbors[side])}
            for side, face in faces.items():
                if all(c in ENTRY_CELLS for c in neighbors[side]):
                    face["texture"] = "#entry"
            if faces:
                elements.append({"from": lo, "to": hi, "faces": faces})
    elements.append({"from": [ENTRY_LEFT, 6, ENTRY_BACK - 0.001], "to": [ENTRY_RIGHT, 10, ENTRY_BACK],
                     "faces": {"north": {"texture": "#entry", "uv": [0, 0, 16, 16]}}})
    assert len(elements) <= MAX_HIVE_ELEMENTS, f"Hive model has {len(elements)} elements; maximum is {MAX_HIVE_ELEMENTS}"
    return elements


def write_assets(elements):
    textures = os.path.join(ASSETS, "textures", "block")
    os.makedirs(textures, exist_ok=True)
    wax_texture().save(os.path.join(textures, "hive_wax.png"))
    entry_texture().save(os.path.join(textures, "hive_entry.png"))
    put_json(os.path.join(ASSETS, "models", "block", "hive.json"), {
        "parent": "minecraft:block/block",
        "textures": {
            "particle": f"{NS}:block/hive_wax",
            "wax": f"{NS}:block/hive_wax",
            "entry": f"{NS}:block/hive_entry",
        },
        "elements": elements,
    })


def old_hive_elements(comparison_ref):
    model_path = "assets/foundry_settlements/models/block/hive.json"
    source = subprocess.check_output(["git", "show", f"{comparison_ref}:{model_path}"], cwd=ROOT, text=True)
    model = json.loads(source)
    if len(model["elements"]) != 516:
        raise ValueError(f"Expected the {comparison_ref} hive model to have 516 elements")
    return model["elements"]


def local_bee_nest():
    texture_files = {
        "front": "bee_nest_front", "side": "bee_nest_side",
        "top": "bee_nest_top", "bottom": "bee_nest_bottom",
    }
    with zipfile.ZipFile(MINECRAFT_JAR) as archive:
        textures = {
            key: Image.open(io.BytesIO(archive.read(f"assets/minecraft/textures/block/{name}.png"))).convert("RGBA")
            for key, name in texture_files.items()
        }
    element = {
        "from": [0, 0, 0], "to": [16, 16, 16],
        "faces": {
            "north": {"texture": "#front", "uv": [0, 0, 16, 16]},
            "south": {"texture": "#side", "uv": [0, 0, 16, 16]},
            "east": {"texture": "#side", "uv": [0, 0, 16, 16]},
            "west": {"texture": "#side", "uv": [0, 0, 16, 16]},
            "up": {"texture": "#top", "uv": [0, 0, 16, 16]},
            "down": {"texture": "#bottom", "uv": [0, 0, 16, 16]},
        },
    }
    return [element], textures


def composite_render(elements, textures, size, scale, yaw=135):
    rendered = cot.render_iso(elements, textures, size=size, yaw_deg=yaw, pitch_deg=30,
                              scale=scale, center=(8, 8, 8))
    background = Image.new("RGBA", rendered.size, (139, 139, 139, 255))
    background.alpha_composite(rendered)
    return background


def foundry_peer_crops():
    sheet = Image.open(PEERS).convert("RGB")
    if sheet.size != (2600, 500):
        raise ValueError(f"Unexpected Foundry peer sheet size {sheet.size}")
    peers = [sheet.crop((x, 260, x + 260, 470)) for x in (1820, 2080, 2340)]
    hut_sheet = Image.open(HUT_PEERS).convert("RGB")
    if hut_sheet.size != (1000, 620):
        raise ValueError(f"Unexpected hut peer sheet size {hut_sheet.size}")
    peers.insert(1, hut_sheet.crop((96, 142, 232, 272)))
    return peers


def build_sheet(elements, old_elements):
    tex_map = {"wax": wax_texture(), "entry": entry_texture()}
    bee_elements, bee_textures = local_bee_nest()
    sheet = Image.new("RGB", (1120, 1450), (42, 44, 48))
    draw = ImageDraw.Draw(sheet)
    draw.text((28, 18), "Insect hive | organic wax and recessed entry", fill=(235, 235, 230))
    for i, yaw in enumerate((135, 315)):
        x = 28 + i * 354
        draw.text((x, 50), "Front 3/4" if i == 0 else "Rear 3/4", fill=(220, 220, 214))
        draw.rectangle((x, 74, x + 330, 404), fill=(139, 139, 139))
        rendered = cot.render_iso(elements, tex_map, size=320, yaw_deg=yaw, pitch_deg=30, scale=17.0, center=(8, 8, 8))
        bg = Image.new("RGBA", rendered.size, (139, 139, 139, 255))
        bg.alpha_composite(rendered)
        sheet.paste(bg.convert("RGB"), (x + 5, 79))
    draw.text((28, 426), f"Direct comparison | old {len(old_elements)} elements -> revised {len(elements)} elements", fill=(235, 235, 230))
    for i, (label, model_elements) in enumerate((("Before | 74089848 | 516 elements", old_elements), (f"After | {len(elements)} elements", elements))):
        x = 28 + i * 354
        draw.text((x, 452), label, fill=(220, 220, 214))
        draw.rectangle((x, 474, x + 270, 744), fill=(139, 139, 139))
        rendered = cot.render_iso(model_elements, tex_map, size=260, yaw_deg=135, pitch_deg=30, scale=14.0, center=(8, 8, 8))
        bg = Image.new("RGBA", rendered.size, (139, 139, 139, 255))
        bg.alpha_composite(rendered)
        sheet.paste(bg.convert("RGB"), (x + 5, 479))
    draw.text((28, 765), "Game-size and 4x check | local Minecraft bee nest reference", fill=(235, 235, 230))
    draw.text((28, 790), "Game size (1x)", fill=(220, 220, 214))
    sheet.paste(composite_render(elements, tex_map, 64, 2.0), (28, 812))
    sheet.paste(composite_render(bee_elements, bee_textures, 64, 2.0), (100, 812))
    draw.text((32, 879), "Hive", fill=(220, 220, 214))
    draw.text((104, 879), "Bee nest", fill=(220, 220, 214))
    draw.text((292, 790), "4x", fill=(220, 220, 214))
    draw.rectangle((292, 812, 552, 1072), fill=(139, 139, 139))
    draw.rectangle((564, 812, 824, 1072), fill=(139, 139, 139))
    sheet.paste(composite_render(elements, tex_map, 256, 8.0), (294, 814))
    sheet.paste(composite_render(bee_elements, bee_textures, 256, 8.0), (566, 814))
    draw.text((840, 812), "Minecraft 1.21.5\nBee nest\n\nRemaining weakness: the\n2 px tier edges still read\nangular at game size.", fill=(220, 220, 214), spacing=4)
    draw.text((28, 1086), "Foundry neighbours: prisoner's cot, barracks hut, fabrication bench, butcher table", fill=(235, 235, 230))
    peer_names = ("Prisoner's cot", "Barracks hut", "Fabrication bench", "Butcher table")
    for i, (name, peer) in enumerate(zip(peer_names, foundry_peer_crops())):
        x = 28 + i * 272
        draw.text((x, 1110), name, fill=(220, 220, 214))
        draw.rectangle((x, 1132, x + 250, 1400), fill=(139, 139, 139))
        peer.thumbnail((240, 250), Image.Resampling.LANCZOS)
        sheet.paste(peer, (x + 5 + (240 - peer.width) // 2, 1138 + (250 - peer.height) // 2))
    os.makedirs(os.path.dirname(SHEET), exist_ok=True)
    sheet.save(SHEET)
    print(f"Saved review sheet: {SHEET}")


def main():
    elements = hive_elements()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compare-ref", help="Git ref with the 516-element hive for an optional contact sheet")
    args = parser.parse_args()
    write_assets(elements)
    if args.compare_ref:
        build_sheet(elements, old_hive_elements(args.compare_ref))
    print(f"Generated hive model with {len(elements)} elements (maximum {MAX_HIVE_ELEMENTS}); jelly assets were left unchanged.")


if __name__ == "__main__":
    main()
