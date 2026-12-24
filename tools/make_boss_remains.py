"""Generate original multipart boss remains models, materials and review sheet for #388."""
import json
import os
import sys
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
OUT = os.path.join(ROOT, "assets", NS)
SHEET = os.path.join(ROOT, "docs", "art", "boss-remains-388.png")
sys.path.insert(0, os.path.dirname(__file__))
import make_prisoner_cot as cot
MATERIALS = {
    "dragon_bone": ((164, 153, 130), (91, 83, 70), (192, 182, 156)),
    "dragon_shadow": ((67, 62, 55), (38, 37, 34), (94, 84, 70)),
    "wither_bone": ((101, 96, 91), (48, 48, 47), (133, 125, 113)),
    "wither_face": ((101, 96, 91), (34, 34, 33), (133, 125, 113)),
    "warden_shell": ((43, 64, 64), (22, 37, 40), (71, 112, 108)),
    "warden_accent": ((47, 91, 87), (31, 65, 63), (77, 125, 116)),
}


def texture(name, colors):
    base, dark, light = colors
    image = Image.new("RGB", (16, 16), base)
    px = image.load()
    for y in range(16):
        for x in range(16):
            if (x, y) in {(3, 4), (4, 5), (5, 6), (11, 9), (10, 10), (9, 11)}:
                px[x, y] = tuple((a * 3 + b) // 4 for a, b in zip(base, dark))
    if name == "wither_face":
        for y in range(4, 10):
            for x in list(range(2, 7)) + list(range(10, 15)):
                px[x, y] = dark if y in (4, 9) or x in (2, 6, 10, 14) else (37, 36, 35)
        for x in range(4, 12):
            px[x, 12] = dark if x % 2 == 0 else light
        for x in range(16):
            px[x, 2] = light if x % 3 else base
    if name == "warden_accent":
        for x in range(16):
            for y in range(16):
                if x in (7, 8) or y in (7, 8):
                    px[x, y] = light
    image.save(os.path.join(OUT, "textures", "block", f"{name}.png"))


def cuboid(bounds, material, shade=0):
    x1, y1, z1, x2, y2, z2 = bounds
    tones = {"bone": "#bone", "shell": "#shell", "ridge": "#ridge", "shadow": "#shadow", "accent": "#accent"}
    return {
        "from": [x1, y1, z1], "to": [x2, y2, z2],
        "faces": {side: {"texture": tones[material]} for side in ("north", "south", "east", "west", "up", "down")},
    }


def skull(bounds):
    part = cuboid(bounds, "bone")
    part["faces"]["north"] = {"texture": "#face", "uv": [0, 0, 16, 16]}
    return part


def model(name, tex_name, elements):
    textures = {"particle": f"{NS}:block/{tex_name}", "bone": f"{NS}:block/{tex_name}", "shell": f"{NS}:block/{tex_name}", "ridge": f"{NS}:block/{tex_name}"}
    if name == "dragon":
        textures["shadow"] = f"{NS}:block/dragon_shadow"
    elif name == "wither":
        textures["face"] = f"{NS}:block/wither_face"
    elif name == "warden":
        textures["accent"] = f"{NS}:block/warden_accent"
    data = {
        "textures": textures,
        "elements": elements,
    }
    path = os.path.join(OUT, "models", "block", f"boss_remains_{name}.json")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, indent=2)
        f.write("\n")


def designs():
    dragon = [
        cuboid((5, 2, 8, 11, 5, 13), "bone"),
        cuboid((6, 2, 2, 10, 4, 8), "bone"),
        cuboid((6, 1, 2, 10, 1.7, 10), "bone"),
        cuboid((6, 1.7, 2, 10, 2, 8), "shadow"),
        cuboid((5, 1, 10, 11, 2, 13), "bone"),
        cuboid((4.8, 3, 9, 5, 4.5, 11.5), "shadow"),
        cuboid((11, 3, 9, 11.2, 4.5, 11.5), "shadow"),
        cuboid((4, 2, 8, 4.8, 5, 9), "bone"), cuboid((11.2, 2, 8, 12, 5, 9), "bone"),
        cuboid((4, 5, 10, 6, 6, 13), "bone"), cuboid((10, 5, 10, 12, 6, 13), "bone"),
        cuboid((3.5, 5, 13, 5, 6, 15), "bone"), cuboid((11, 5, 13, 12.5, 6, 15), "bone"),
        cuboid((3, 5, 15, 4, 6, 16), "bone"), cuboid((12, 5, 15, 13, 6, 16), "bone"),
    ]
    wither = [
        cuboid((7, 0, 8, 9, 1, 15), "ridge"),
        skull((1, 1, 5, 5, 5, 9)), skull((5, 1, 3, 11, 7, 9)), skull((11, 1, 5, 15, 5, 9)),
        cuboid((3, 0, 10, 7, 1, 11), "bone"), cuboid((9, 0, 10, 13, 1, 11), "bone"),
        cuboid((4, 0, 13, 7, 1, 14), "bone"), cuboid((9, 0, 13, 12, 1, 14), "bone"),
    ]
    warden = [cuboid((7, 3, 3, 9, 4, 14), "shell")]
    for z, tip, height in ((4, 4, 2), (6, 2, 3), (8, 3, 2), (10, 2, 3), (12, 4, 2)):
        warden.extend((cuboid((5, height, z, 7, height + 1, z + 1), "shell"), cuboid((4, 1, z, 5, height + 1, z + 1), "shell"), cuboid((tip, 0, z, 4, 1, z + 1), "shell") if tip < 4 else cuboid((4, 0, z, 5, 1, z + 1), "shell"),
                       cuboid((9, height, z, 11, height + 1, z + 1), "shell"), cuboid((11, 1, z, 12, height + 1, z + 1), "shell"), cuboid((12, 0, z, 16 - tip, 1, z + 1), "shell") if tip < 4 else cuboid((11, 0, z, 12, 1, z + 1), "shell")))
    warden.extend((cuboid((7, 1, 3, 9, 2, 4), "accent"),
                   cuboid((3, 1, 2, 7, 2, 3), "shell"), cuboid((1, 2, 2, 3, 3, 3), "shell"), cuboid((1, 3, 2, 2, 5, 3), "shell"),
                   cuboid((9, 1, 2, 13, 2, 3), "shell"), cuboid((13, 2, 2, 15, 3, 3), "shell"), cuboid((14, 3, 2, 15, 5, 3), "shell")))
    return [("dragon", "dragon_bone", dragon), ("wither", "wither_bone", wither), ("warden", "warden_shell", warden)]


def sheet(items):
    os.makedirs(os.path.dirname(SHEET), exist_ok=True)
    canvas = Image.new("RGB", (1200, 790), (43, 44, 47))
    draw = ImageDraw.Draw(canvas)
    for i, (name, tex, parts) in enumerate(items):
        x, y = 20 + (i % 2) * 600, 22 + (i // 2) * 370
        draw.text((x + 8, y + 5), name.title(), fill=(235, 235, 235))
        draw.rectangle((x, y + 28, x + 580, y + 350), fill=(139, 139, 139))
        material = Image.open(os.path.join(OUT, "textures", "block", f"{tex}.png")).convert("RGBA")
        shadow_tex = Image.open(os.path.join(OUT, "textures", "block", f"{'dragon_shadow' if name == 'dragon' else tex}.png")).convert("RGBA")
        tex_map = {key: material for key in ("bone", "shell", "ridge", "particle")}
        tex_map["shadow"] = shadow_tex
        tex_map["face"] = Image.open(os.path.join(OUT, "textures", "block", f"{'wither_face' if name == 'wither' else tex}.png")).convert("RGBA")
        tex_map["accent"] = Image.open(os.path.join(OUT, "textures", "block", f"{'warden_accent' if name == 'warden' else tex}.png")).convert("RGBA")
        for view, yaw in enumerate((225, 45)):
            render = cot.render_iso(parts, tex_map, size=260, yaw_deg=yaw, pitch_deg=30, scale=9.5, center=(8, 4.5, 8))
            slot = Image.new("RGBA", render.size, (139, 139, 139, 255))
            slot.alpha_composite(render)
            px = x + 12 + view * 280
            canvas.paste(slot.convert("RGB"), (px, y + 48))
            draw.text((px + 4, y + 318), "Front 3/4" if view == 0 else "Rear 3/4", fill=(235, 235, 235))
    # Render an existing Foundry peer once, using the cot's own materials and geometry.
    px, py = 910, 440
    draw.text((px, py), "Prisoner's cot (Foundry peer)", fill=(235, 235, 235))
    draw.rectangle((px, py + 24, px + 260, py + 290), fill=(139, 139, 139))
    peer_tex = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(), "mattress": cot.draw_mattress(), "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    peer = cot.head_elements(z_off=-8) + cot.foot_elements(z_off=8)
    peer_render = cot.render_iso(peer, peer_tex, size=250, yaw_deg=225, pitch_deg=30, scale=4.2, center=(8, 5.5, 8))
    peer_bg = Image.new("RGBA", peer_render.size, (139, 139, 139, 255))
    peer_bg.alpha_composite(peer_render)
    canvas.paste(peer_bg.convert("RGB"), (px + 5, py + 28))
    # The guano icon of the same issue, at 8x.
    guano = Image.open(os.path.join(OUT, "textures", "item", "guano.png")).convert("RGBA")
    draw.text((660, 440), "Guano (item)", fill=(235, 235, 235))
    draw.rectangle((660, 464, 820, 624), fill=(139, 139, 139))
    big = guano.resize((128, 128), Image.NEAREST)
    canvas.paste(big, (676, 480), big)
    canvas.save(SHEET, optimize=True)


if __name__ == "__main__":
    for n, colors in MATERIALS.items():
        texture(n, colors)
    items = designs()
    for name, tex, parts in items:
        model(name, tex, parts)
    sheet(items)
    print(SHEET)
