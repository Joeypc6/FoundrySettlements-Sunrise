"""Cuts the Higgsfield furniture sheet (art/higgsfield/furniture-sheet-1.png, a 4x4 grid) into the
recreation furniture's 16x16 textures, and the prison sheet (prison-sheet-1.png) into the prison's
block textures, the prisoner uniform's item icons and its equipment layers. Organic faces (wood, apron, felt, stone, clay, iron) are
box-downscaled and quantized; faces whose pattern must land on the pixel grid (chess squares, pockets,
the Ur board, the rush weave) are drawn here in colours sampled from their cells.

Run after tools/make_blocks.py (which writes the drawn originals): python -I tools/ai_textures.py
"""

import os

from PIL import Image, ImageEnhance

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "block")
SHEET = os.path.join(ROOT, "art", "higgsfield", "furniture-sheet-1.png")
PRISON_SHEET = os.path.join(ROOT, "art", "higgsfield", "prison-sheet-1.png")
ITEMS = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "item")
EQUIPMENT = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "equipment")


def cells(im):
    """The 16 cells, inside their gutters (the grid splits found by the darkest columns/rows)."""
    g = im.convert("L")
    w, h = g.size
    px = g.load()

    def splits(n, along_x):
        size = w if along_x else h
        cut = [0]
        for k in range(1, 4):
            c = size * k // 4
            band = range(c - size // 20, c + size // 20)
            line = lambda i: sum(px[i, j] if along_x else px[j, i] for j in range(0, size, 8))
            cut.append(min(band, key=line))
        return cut + [size]

    xs, ys = splits(4, True), splits(4, False)
    out = []
    for r in range(4):
        for c in range(4):
            m = (xs[c + 1] - xs[c]) * 0.035
            out.append(im.crop((int(xs[c] + m), int(ys[r] + m), int(xs[c + 1] - m), int(ys[r + 1] - m))))
    return out


def down(cell, colors=14):
    small = cell.resize((16, 16), Image.BOX)
    return small.quantize(colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).convert("RGBA")


def sample(cell, fx, fy, r=0.03):
    """Mean colour of a small patch at a fraction of the cell."""
    w, h = cell.size
    box = (int((fx - r) * w), int((fy - r) * h), int((fx + r) * w), int((fy + r) * h))
    p = cell.crop(box).resize((1, 1), Image.BOX).getpixel((0, 0))
    return tuple(p[:3])


def mean_where(cell, keep):
    """Mean colour of the cell's pixels that pass `keep` (r, g, b)."""
    px = [p for p in cell.resize((128, 128), Image.BOX).get_flattened_data() if keep(*p[:3])]
    if not px:
        return (128, 128, 128)
    return tuple(sum(p[i] for p in px) // len(px) for i in range(3))


def shade(c, k):
    return tuple(max(0, min(255, int(v * k)))) if False else tuple(max(0, min(255, int(v * k))) for v in c)


def checker(cell, light_at, dark_at, rim=None):
    light, dark = sample(cell, *light_at), sample(cell, *dark_at)
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            c = light if ((x // 2) + (y // 2)) % 2 == 0 else dark
            k = 1.06 if (x % 2 == 0 and y % 2 == 0) else (0.94 if (x % 2 and y % 2) else 1.0)
            px[x, y] = shade(c, k) + (255,)
    return img


def billiards(cell):
    img = down(cell, 12)
    px = img.load()
    rim, cloth = sample(cell, 0.045, 0.3, 0.01), sample(cell, 0.5, 0.5)
    for i in range(16):
        for x, y in ((i, 0), (i, 15), (0, i), (15, i)):
            px[x, y] = shade(rim, 1.0 if (i % 3) else 0.85) + (255,)
    for y in range(1, 15):
        for x in range(1, 15):
            edge = x in (1, 14) or y in (1, 14)
            px[x, y] = shade(cloth, 0.72 if edge else 1.0) + (255,)
    # Two pixels of black in each corner and at the middle of the long sides.
    for x, y in ((1, 1), (2, 1), (1, 2), (14, 1), (13, 1), (14, 2), (1, 14), (2, 14), (1, 13), (14, 14), (13, 14), (14, 13),
                 (1, 7), (1, 8), (14, 7), (14, 8)):
        px[x, y] = (14, 14, 14, 255)
    # The head string in chalk.
    for x in range(3, 13):
        px[x, 11] = shade(cloth, 1.2) + (255,)
    return img


def ur(cell, wood_cell):
    """The board across z 4..12: three rows of 2x2 squares at y 5, 7, 9 (4 + bridge + 2 / 8 / 4 + 2)."""
    img = ImageEnhance.Brightness(down(wood_cell, 10)).enhance(1.3)
    px = img.load()
    lapis = mean_where(cell, lambda r, g, b: b > r + 50 and b > 90)
    shell = mean_where(cell, lambda r, g, b: r > 190 and g > 180 and b > 150)
    rose = mean_where(cell, lambda r, g, b: r > 140 and g < 70 and b < 70)
    edge = sample(cell, 0.5, 0.325, 0.01)
    for x in range(16):
        px[x, 4] = shade(edge, 0.9) + (255,)
        px[x, 11] = shade(edge, 0.9) + (255,)
    for col in range(8):
        for row, y in ((0, 5), (1, 7), (2, 9)):
            if row != 1 and col in (4, 5):
                continue
            rosette = (row != 1 and col in (0, 6)) or (row == 1 and col == 3)
            base = shell if rosette or col in (2, 7) else lapis
            for dy in range(2):
                for dx in range(2):
                    px[col * 2 + dx, y + dy] = shade(base, 1.05 if dx == dy == 0 else 0.95) + (255,)
            if rosette:
                px[col * 2, y] = rose + (255,)
                px[col * 2 + 1, y + 1] = rose + (255,)
            elif base == shell:
                px[col * 2 + 1, y] = lapis + (255,)
    return img


def weave(cell):
    straw_hi, straw_lo, rim = sample(cell, 0.42, 0.45, 0.01), sample(cell, 0.47, 0.5, 0.01), sample(cell, 0.5, 0.03)
    straw = tuple((a + b) // 2 for a, b in zip(straw_hi, straw_lo))
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            cell2 = ((x // 2) + (y // 2)) % 2
            k = 1.12 if cell2 == 0 else 0.82
            if (x if cell2 == 0 else y) % 2 == 1:
                k *= 0.9
            px[x, y] = shade(straw, k) + (255,)
    for i in range(16):
        for x, y in ((i, 0), (i, 15), (0, i), (15, i)):
            px[x, y] = shade(rim, 1.0 if i % 4 else 0.8) + (255,)
    return img


def part(cell, x0, y0, x1, y1):
    """A fraction of a cell."""
    w, h = cell.size
    return cell.crop((int(x0 * w), int(y0 * h), int(x1 * w), int(y1 * h)))


def striped_icon(cell, colors):
    """An item icon from a garment drawn on black: the sheet's silhouette at 16x16, filled with one-pixel
    stripes of the cloth's colours and outlined in dark orange; the background transparent."""
    small = cell.resize((16, 16), Image.BOX).convert("RGB")
    src = small.load()
    inside = {(x, y) for y in range(16) for x in range(16) if sum(src[x, y]) >= 90}
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for x, y in inside:
        edge = any((x + dx, y + dy) not in inside for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))
        px[x, y] = shade(colors[0], 0.45) + (255,) if edge else shade(colors[y % 2], 1.0 if x % 4 else 0.94) + (255,)
    return img


def stripes(cell):
    """The two stripe colours of the prison cloth cell (orange, off-white)."""
    orange = mean_where(cell, lambda r, g, b: r > 150 and 60 < g < 140 and b < 80)
    white = mean_where(cell, lambda r, g, b: r > 170 and g > 160 and b > 140)
    return orange, white


def uniform_layer(colors, legs_only):
    """The prisoner uniform's equipment layer (64x32, skin layout): two-pixel stripes on the body, arms
    and legs (the leggings layer: legs and waist)."""
    img = Image.new("RGBA", (64, 32))
    px = img.load()
    regions = [(0, 16, 16, 32), (16, 16, 40, 32)] + ([] if legs_only else [(40, 16, 56, 32)])
    for x0, y0, x1, y1 in regions:
        for y in range(y0, y1):
            for x in range(x0, x1):
                k = 1.06 if (x + y) % 5 == 0 else (0.93 if (x * 3 + y) % 7 == 0 else 1.0)
                px[x, y] = shade(colors[(y // 2) % 2], k) + (255,)
    return img


def prison():
    """The prison's blocks and the uniform from the prison sheet (4x4: iron, cell door plate, blanket,
    mattress / desk top, desk front, trough side, gruel / prison cloth, tunic, trousers, keys / floor,
    bunk frame, ledger, bars)."""
    c = cells(Image.open(PRISON_SHEET).convert("RGB"))
    out = {
        "prison_iron": down(c[0], 8),
        "prisoner_blanket": down(c[2], 10),
        "prisoner_mattress": down(c[3], 10),
        "warden_desk_top": down(c[4], 14),
        "warden_desk_front": down(c[5], 12),
        "food_trough_side": down(part(c[6], 0.0, 0.07, 1.0, 1.0), 12),
        # Gruel inside the bowl's rim; plain planks between the trough's iron bands.
        "food_trough_gruel": down(part(c[7], 0.2, 0.2, 0.8, 0.8), 8),
        "prison_wood": down(part(c[6], 0.12, 0.1, 0.88, 0.9), 10),
        "warden_ledger": down(part(c[14], 0.1, 0.05, 0.85, 0.95), 12),
    }
    for name, img in out.items():
        img.save(os.path.join(OUT, f"{name}.png"))
    colors = stripes(c[8])
    icons = {"prisoner_tunic": striped_icon(c[9], colors), "prisoner_trousers": striped_icon(c[10], colors)}
    os.makedirs(ITEMS, exist_ok=True)
    for name, img in icons.items():
        img.save(os.path.join(ITEMS, f"{name}.png"))
    for layer, legs_only in (("humanoid", False), ("humanoid_leggings", True)):
        os.makedirs(os.path.join(EQUIPMENT, layer), exist_ok=True)
        uniform_layer(colors, legs_only).save(os.path.join(EQUIPMENT, layer, "prisoner_uniform.png"))
    shown = list(out.values()) + list(icons.values())
    sheet = Image.new("RGBA", (len(shown) * 136, 136), (40, 40, 40, 255))
    for i, img in enumerate(shown):
        big = img.resize((128, 128), Image.NEAREST)
        sheet.paste(big, (i * 136 + 4, 4), big)
    sheet.save(os.path.join(ROOT, "art", "higgsfield", "prison-preview.png"))


# ---- Part and bionic item icons (spec ART-part-icons) ----

PARTS_SHEET = os.path.join(ROOT, "art", "higgsfield", "parts-sheet-1.png")
BIONICS_SHEET = os.path.join(ROOT, "art", "higgsfield", "bionics-sheet-1.png")
OUTLINE = (0x2A, 0x20, 0x18)
BLUE = (0x4F, 0xA3, 0xFF)
GOLD = (0xD8, 0xB0, 0x4A)


def hexc(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


CASE = {
    "organ": (hexc("#B89A68"), hexc("#D2B886")),
    "limb": (hexc("#7A4F2E"), hexc("#9A6A40")),
    "sense": (hexc("#7F9480"), hexc("#9CB09C")),
    "steel": (hexc("#8A929B"), hexc("#B4BCC4")),
}
# natural kinds in body::NATURAL_KINDS order -> (case family, glyph)
NATURAL = [
    ("heart", "organ", "heart"), ("lung", "organ", "dots2"), ("kidney", "organ", "diag"), ("liver", "organ", "tri"),
    ("stomach", "organ", "ring"), ("eye", "sense", "eye"), ("ear", "sense", "arc"), ("jaw", "limb", "u"),
    ("arm", "limb", "l"), ("hand", "limb", "row4"), ("leg", "limb", "vbar"), ("foot", "limb", "hbar"),
    ("finger", "limb", "dot"), ("toe", "limb", "sq"),
]
# bionics::DEFS order -> (id, family, glyph, blue light, gold edge)
BIONIC = [
    ("peg_leg", "peg", None, False, False), ("wooden_hand", "hand", None, False, False),
    ("simple_prosthetic_arm", "steel", "l", False, False), ("simple_prosthetic_leg", "steel", "vbar", False, False),
    ("cochlear_implant", "steel", "arc", False, False), ("bionic_arm", "steel", "l", True, False),
    ("bionic_leg", "steel", "vbar", True, False), ("bionic_eye", "steel", "eye", True, False),
    ("bionic_ear", "steel", "arc", True, False), ("bionic_spine", "steel", "stack3", True, False),
    ("bionic_heart", "steel", "heart", True, False), ("bionic_stomach", "steel", "ring", True, False),
    ("advanced_bionic_arm", "steel", "l", True, True), ("advanced_bionic_leg", "steel", "vbar", True, True),
    ("advanced_bionic_eye", "steel", "eye", True, True),
]
# 3x3 glyphs on the lid's top face (1 = pixel); abstract pictograms, no anatomy
GLYPHS = {
    "heart": ["101", "111", "010"], "dots2": ["000", "101", "000"], "diag": ["100", "000", "001"], "tri": ["010", "111", "000"],
    "ring": ["111", "101", "111"], "eye": ["01110", "10101", "01110"], "arc": ["010", "100", "010"], "u": ["101", "101", "111"],
    "l": ["100", "100", "111"], "row4": ["0000000", "1010101", "0000000"], "vbar": ["010", "010", "010"], "hbar": ["000", "111", "000"],
    "dot": ["000", "010", "000"], "sq": ["000", "010", "000"], "stack3": ["010", "010", "010"],
}


def case_icon(family, glyph, light=False, gold=False, colors=None):
    """The procedural 16x16 two-layer sealed case at a 3/4 angle: a lid (top face + front + right side sliver) over a
    narrower base, 1px dark outline, light from the top-left. Used for every icon the sheet cannot supply."""
    base, lid = colors or CASE[family]
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()

    def put(x, y, c):
        px[x, y] = tuple(c) + (255,)

    def box(x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                put(x, y, c)

    # base: outline x2..13, y9..15; front fill x3..11, side sliver x12 (right)
    box(2, 9, 13, 15, OUTLINE)
    box(3, 10, 11, 14, base)
    box(12, 10, 12, 14, shade(base, 0.78))
    box(3, 10, 11, 10, shade(base, 0.85))  # shadow under the lid
    # lid: outline x1..14, y2..9; top face y3..5, front y6..8, side sliver x13
    box(1, 2, 14, 9, OUTLINE)
    box(2, 3, 12, 5, shade(lid, 1.12))
    box(2, 6, 12, 8, lid)
    box(13, 3, 13, 8, shade(lid, 0.78))
    put(2, 3, shade(lid, 1.3))
    put(3, 3, shade(lid, 1.25))
    for x in range(2, 13):
        put(x, 8, shade(lid, 0.9))
    if gold:
        for x in range(2, 14):
            put(x, 6, GOLD)
        put(13, 6, shade(GOLD, 0.8))
    if glyph:
        mark = shade(lid, 0.52)
        for gy, row in enumerate(GLYPHS[glyph]):
            for gx, ch in enumerate(row):
                if ch == "1":
                    put(7 - len(row) // 2 + gx, 3 + gy, mark)
    if light:
        put(10, 7, BLUE)
        put(11, 7, BLUE)
        put(10, 6 if not gold else 7, BLUE)
    return img


def rod_icon(kind):
    """The wooden prostheses: a plain rod, no case. Peg leg straight with a flat foot cap, hand a rod with a block."""
    light, dark, edge = hexc("#A87B4A"), hexc("#7A5632"), OUTLINE
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y in range(1, 13):
        px[6, y] = edge + (255,)
        px[7, y] = light + (255,)
        px[8, y] = light + (255,)
        px[9, y] = dark + (255,)
        px[10, y] = edge + (255,)
    for x in range(6, 11):
        px[x, 0] = edge + (255,)
    if kind == "peg":
        for x in range(4, 13):
            px[x, 13] = edge + (255,)
            px[x, 14] = edge + (255,)
            px[x, 15] = edge + (255,)
        for x in range(5, 12):
            px[x, 14] = (light if x < 9 else dark) + (255,)
    else:
        for y in range(1, 6):
            for x in range(4, 13):
                px[x, y] = edge + (255,) if (x in (4, 12) or y in (1, 5)) else (light if x < 9 else dark) + (255,)
        for x in range(4, 13):
            px[x, 0] = edge + (255,)
        for x in range(4, 13):
            px[x, 13] = (0, 0, 0, 0)
        for x in range(6, 11):
            px[x, 13] = edge + (255,)
    return img


def fallback_icon(spec):
    """spec = (id, family, glyph, light, gold); family 'peg'/'hand' draws the wooden rod."""
    _id, family, glyph, light, gold = spec
    if family in ("peg", "hand"):
        return rod_icon(family)
    return case_icon(family, glyph, light, gold)


def case_colors(cell, family, gold=False):
    """(base, lid) of a case drawn from its sheet cell: the sampled lid top and base front, blended 1:3 with the
    spec table's colours so the family stays inside its colour band."""
    lid = sample(cell, 0.3, 0.38, 0.03)
    base = sample(cell, 0.5, 0.78 if gold else 0.72, 0.02 if gold else 0.03)
    tb, tl = CASE[family]
    mix = lambda a, b: tuple((x + 3 * y) // 4 for x, y in zip(a, b))
    return mix(base, tb), mix(lid, tl)


def sheet_or_fallback(path, specs, family_of):
    """Returns {id: (img, source)}. With the sheet present, a case icon is drawn crisply (case_icon) in the colours
    sampled from its cell ("sheet"); a cell that is missing or off-palette (sampled colour more than 60 from the
    table, e.g. a misaligned grid) uses the table colours ("procedural"). The 16x16 box-downscale of the AI cells
    smears the lid glyphs and the blue light, so the sheet is the palette source, not the pixel source."""
    out, cs = {}, None
    if os.path.exists(path):
        cs = cells(Image.open(path).convert("RGB"))
    for i, spec in enumerate(specs):
        full = spec if len(spec) == 5 else (spec[0], spec[1], spec[2], False, False)
        fam = family_of(spec)
        src = "procedural"
        if fam in ("peg", "hand"):
            img = rod_icon(fam)
        else:
            img = None
            if cs is not None:
                base, lid = case_colors(cs[i], fam, full[4])
                tb, tl = CASE[fam]
                if all(abs(a - b) <= 60 for a, b in zip(lid, tl)) and all(abs(a - b) <= 60 for a, b in zip(base, tb)):
                    img = case_icon(fam, full[2], full[3], full[4], colors=(base, lid))
                    src = "sheet"
            if img is None:
                img = fallback_icon(full)
        out[spec[0]] = (img, src)
    return out


def parts():
    """The 14 natural part icons (part_<kind>.png) from parts-sheet-1.png, procedural where a cell fails."""
    specs = [("part_" + k, fam, g) for k, fam, g in NATURAL]
    return sheet_or_fallback(PARTS_SHEET, specs, lambda s: s[1])


def bionics():
    """The 15 prosthetic/bionic icons from bionics-sheet-1.png, procedural where a cell fails."""
    return sheet_or_fallback(BIONICS_SHEET, BIONIC, lambda s: s[1])


def part_icons():
    os.makedirs(ITEMS, exist_ok=True)
    allicons = {}
    allicons.update(parts())
    allicons.update(bionics())
    for name, (img, _src) in allicons.items():
        suffix = "" if name in ("peg_leg", "wooden_hand") else "_clean"  # censored set; the gore set is tools/make_part_icons.py
        img.save(os.path.join(ITEMS, f"{name}{suffix}.png"))
    names = list(allicons)
    sheet = Image.new("RGBA", (8 * 136, 4 * 136), (60, 60, 60, 255))
    for i, name in enumerate(names):
        big = allicons[name][0].resize((128, 128), Image.NEAREST)
        sheet.paste(big, ((i % 8) * 136 + 4, (i // 8) * 136 + 4), big)
    sheet.save(os.path.join(ROOT, "art", "higgsfield", "parts-preview.png"))
    for name, (_img, src) in allicons.items():
        print(f"{name}: {src}")


def main():
    prison()
    part_icons()
    c = cells(Image.open(SHEET).convert("RGB"))
    out = {
        "furniture_wood": ImageEnhance.Brightness(down(c[0], 10)).enhance(1.3),
        "chair_seat": weave(c[1]),
        "chess_table_top": checker(c[2], (0.08, 0.08), (0.2, 0.08)),
        "poker_table_top": down(c[3], 10),
        "billiards_table_top": billiards(c[4]),
        "billiards_table_side": ImageEnhance.Brightness(down(c[5], 10)).enhance(1.25),
        "game_of_ur_board": ur(c[6], c[0]),
        "hoopstone": down(c[7], 10),
        "horseshoe_pit": down(c[8], 12),
        "horseshoe_pin": down(c[9], 10),
    }
    for name, img in out.items():
        img.save(os.path.join(OUT, f"{name}.png"))
    sheet = Image.new("RGBA", (len(out) * 136, 136), (40, 40, 40, 255))
    for i, img in enumerate(out.values()):
        sheet.paste(img.resize((128, 128), Image.NEAREST), (i * 136 + 4, 4))
    sheet.save(os.path.join(ROOT, "art", "higgsfield", "preview.png"))


if __name__ == "__main__":
    main()
