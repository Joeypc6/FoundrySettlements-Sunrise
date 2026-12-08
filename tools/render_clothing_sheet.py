"""Renders the #200 contact sheet `docs/art/clothing-200.png`: every garment icon and worn layer beside
vanilla leather armor. Run: python tools/render_clothing_sheet.py <vanilla assets/minecraft folder>
"""
import argparse
import os
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEX = os.path.join(ROOT, "assets", "foundry_settlements", "textures")

KINDS = ["thermals", "shirt", "trousers", "jacket", "duster", "parka", "hat", "cap"]
MATERIALS = ["cloth", "wool", "leather"]

# Exact tint RGBs from `src/engine/citizens.rs::tint` (Normal quality, untainted)
TINTS = {
    "cloth": {
        "thermals": (232, 226, 206), "shirt": (232, 226, 206), "trousers": (212, 198, 164),
        "jacket": (232, 226, 206), "duster": (214, 202, 170), "parka": (232, 226, 206),
        "hat": (232, 226, 206), "cap": (232, 226, 206),
    },
    "wool": {
        "thermals": (222, 184, 150), "shirt": (200, 110, 70), "trousers": (140, 112, 88),
        "jacket": (168, 86, 60), "duster": (150, 112, 72), "parka": (190, 70, 56),
        "hat": (196, 84, 64), "cap": (110, 124, 150),
    },
    "leather": {
        "thermals": (135, 88, 54), "shirt": (150, 98, 60), "trousers": (128, 83, 51),
        "jacket": (120, 78, 48), "duster": (135, 88, 54), "parka": (150, 98, 60),
        "hat": (143, 93, 57), "cap": (113, 74, 45),
    },
}


def tint_image(img, rgb):
    out = img.convert("RGBA").copy()
    px = out.load()
    for y in range(out.height):
        for x in range(out.width):
            r, g, b, a = px[x, y]
            if a:
                px[x, y] = (r * rgb[0] // 255, g * rgb[1] // 255, b * rgb[2] // 255, a)
    return out


def render_worn_front(layers, scale=4):
    """Composites front-facing humanoid UV regions onto a 20x36 mannequin canvas."""
    man = Image.new("RGBA", (20, 36), (0, 0, 0, 0))
    d = ImageDraw.Draw(man)
    # Neutral wooden mannequin silhouette underneath
    d.rectangle([6, 2, 13, 9], fill=(178, 146, 118, 255))    # head
    d.rectangle([6, 10, 13, 21], fill=(164, 132, 104, 255))  # body
    d.rectangle([2, 10, 5, 21], fill=(156, 124, 96, 255))    # right arm
    d.rectangle([14, 10, 17, 21], fill=(156, 124, 96, 255))  # left arm
    d.rectangle([6, 22, 9, 33], fill=(150, 118, 92, 255))    # right leg
    d.rectangle([10, 22, 13, 33], fill=(150, 118, 92, 255))  # left leg
    # Simple eyes so head reads clearly
    d.point([(8, 6), (11, 6)], fill=(64, 52, 44, 255))

    for tex, rgb, parts in layers:
        im = tint_image(tex, rgb) if rgb is not None else tex.convert("RGBA")
        if "head" in parts:
            man.alpha_composite(im.crop((8, 8, 16, 16)), (6, 2))
        if "brim" in parts:
            # Show hat brim front strip across the brow
            brim = im.crop((12, 44, 24, 45))
            man.alpha_composite(brim, (4, 5))
        if "visor" in parts:
            visor = im.crop((3, 51, 11, 52))
            man.alpha_composite(visor, (6, 5))
        if "body" in parts:
            man.alpha_composite(im.crop((20, 20, 28, 32)), (6, 10))
        if "arms" in parts:
            arm = im.crop((44, 20, 48, 32))
            man.alpha_composite(arm, (2, 10))
            man.alpha_composite(arm.transpose(Image.FLIP_LEFT_RIGHT), (14, 10))
        if "legs" in parts:
            leg = im.crop((4, 20, 8, 32))
            man.alpha_composite(leg, (6, 22))
            man.alpha_composite(leg.transpose(Image.FLIP_LEFT_RIGHT), (10, 22))
    return man.resize((20 * scale, 36 * scale), Image.NEAREST)


def build_sheet(out_path, vanilla_root):
    w = 900
    h = 660
    sheet = Image.new("RGBA", (w, h), (34, 36, 42, 255))
    draw = ImageDraw.Draw(sheet)

    draw.text((16, 10), "Foundry Clothing (#200) vs Vanilla Leather Armor", fill=(238, 240, 246, 255))

    y = 36
    draw.text((16, y), "Vanilla Leather Armor (for comparison, default dye):", fill=(210, 214, 224, 255))
    y += 18
    v_rgb = (0xA0, 0x65, 0x40)
    for i, piece in enumerate(["helmet", "chestplate", "leggings", "boots"]):
        b = tint_image(Image.open(os.path.join(vanilla_root, "item", f"leather_{piece}.png")), v_rgb)
        ov_p = os.path.join(vanilla_root, "item", f"leather_{piece}_overlay.png")
        if os.path.exists(ov_p):
            b.alpha_composite(Image.open(ov_p).convert("RGBA"))
        sx = 16 + i * 64
        draw.rectangle([sx - 2, y - 2, sx + 50, y + 50], fill=(82, 84, 92, 255), outline=(56, 58, 66, 255))
        sheet.alpha_composite(b.resize((48, 48), Image.NEAREST), (sx, y))
        draw.text((sx, y + 54), piece[:7], fill=(185, 190, 200, 255))

    # Vanilla worn leather preview
    vl1 = tint_image(Image.open(os.path.join(vanilla_root, "entity", "equipment", "humanoid", "leather.png")), v_rgb)
    vl1_ov = os.path.join(vanilla_root, "entity", "equipment", "humanoid", "leather_overlay.png")
    if os.path.exists(vl1_ov):
        vl1.alpha_composite(Image.open(vl1_ov).convert("RGBA"))
    vl2 = tint_image(Image.open(os.path.join(vanilla_root, "entity", "equipment", "humanoid_leggings", "leather.png")), v_rgb)
    vl2_ov = os.path.join(vanilla_root, "entity", "equipment", "humanoid_leggings", "leather_overlay.png")
    if os.path.exists(vl2_ov):
        vl2.alpha_composite(Image.open(vl2_ov).convert("RGBA"))
    y += 82

    # 3 rows of Foundry garments (Leather, Wool, Cloth) + column headers
    for col, k in enumerate(KINDS):
        draw.text((96 + col * 66, y), k, fill=(200, 205, 215, 255))
    y += 16

    for mat in ["leather", "wool", "cloth"]:
        draw.text((16, y + 18), mat.capitalize(), fill=(228, 232, 240, 255))
        for col, k in enumerate(KINDS):
            sx = 94 + col * 66
            draw.rectangle([sx - 2, y - 2, sx + 50, y + 50], fill=(82, 84, 92, 255), outline=(56, 58, 66, 255))
            im = Image.open(os.path.join(TEX, "item", f"{mat}_{k}.png")).convert("RGBA")
            sheet.alpha_composite(im.resize((48, 48), Image.NEAREST), (sx, y))
        y += 60

    # Extra row: Prisoner uniform + cloth bolt
    draw.text((16, y + 18), "Other", fill=(228, 232, 240, 255))
    extras = [("prisoner_tunic", "p.tunic"), ("prisoner_trousers", "p.pants"), ("cloth_bolt", "bolt")]
    for idx, (fname, lbl) in enumerate(extras):
        sx = 94 + idx * 66
        draw.rectangle([sx - 2, y - 2, sx + 50, y + 50], fill=(82, 84, 92, 255), outline=(56, 58, 66, 255))
        im = Image.open(os.path.join(TEX, "item", f"{fname}.png")).convert("RGBA")
        sheet.alpha_composite(im.resize((48, 48), Image.NEAREST), (sx, y))
        draw.text((sx, y + 52), lbl, fill=(185, 190, 200, 255))
    y += 78

    # Worn outfit previews on colonist mannequins
    draw.text((16, y), "Worn Layer Previews (tinted via citizens::tint, front view):", fill=(210, 214, 224, 255))
    y += 20

    def gtex(k):
        return Image.open(os.path.join(TEX, "entity", "citizen", f"garment_{k}.png"))

    outfits = [
        ("Vanilla Leather", [(vl2, None, {"body", "legs"}), (vl1, None, {"head", "body", "arms", "legs"})]),
        ("Leather Set", [
            (gtex("trousers"), TINTS["leather"]["trousers"], {"legs"}),
            (gtex("jacket"), TINTS["leather"]["jacket"], {"body", "arms"}),
            (gtex("hat"), TINTS["leather"]["hat"], {"head", "brim"}),
        ]),
        ("Wool Parka", [
            (gtex("trousers"), TINTS["wool"]["trousers"], {"legs"}),
            (gtex("parka"), TINTS["wool"]["parka"], {"body", "arms", "legs"}),
            (gtex("cap"), TINTS["wool"]["cap"], {"head", "visor"}),
        ]),
        ("Cloth Worker", [
            (gtex("trousers"), TINTS["cloth"]["trousers"], {"legs"}),
            (gtex("shirt"), TINTS["cloth"]["shirt"], {"body", "arms"}),
            (gtex("cap"), TINTS["cloth"]["cap"], {"head", "visor"}),
        ]),
        ("Leather Duster", [
            (gtex("trousers"), TINTS["leather"]["trousers"], {"legs"}),
            (gtex("duster"), TINTS["leather"]["duster"], {"body", "arms", "legs"}),
            (gtex("hat"), TINTS["leather"]["hat"], {"head", "brim"}),
        ]),
        ("Wool Shirt", [
            (gtex("thermals"), TINTS["wool"]["thermals"], {"body", "arms", "legs"}),
            (gtex("shirt"), TINTS["wool"]["shirt"], {"body", "arms"}),
            (gtex("hat"), TINTS["wool"]["hat"], {"head", "brim"}),
        ]),
        ("Prisoner", [
            (Image.open(os.path.join(TEX, "entity", "equipment", "humanoid_leggings", "prisoner_uniform.png")), None, {"body", "legs"}),
            (Image.open(os.path.join(TEX, "entity", "equipment", "humanoid", "prisoner_uniform.png")), None, {"body", "arms"}),
        ]),
    ]
    for idx, (label, layers) in enumerate(outfits):
        ox = 20 + idx * 124
        draw.rectangle([ox - 4, y - 4, ox + 104, y + 150], fill=(48, 52, 60, 255), outline=(80, 86, 98, 255))
        man = render_worn_front(layers, scale=4)
        sheet.alpha_composite(man, (ox + 10, y + 2))
        draw.text((ox + 6, y + 154), label, fill=(200, 206, 218, 255))

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    sheet.save(out_path)
    print(f"Saved contact sheet: {out_path}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("vanilla_assets", help="the vanilla assets/minecraft folder")
    args = ap.parse_args()
    build_sheet(os.path.join(ROOT, "docs", "art", "clothing-200.png"), os.path.join(args.vanilla_assets, "textures"))


if __name__ == "__main__":
    main()
