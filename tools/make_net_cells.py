#!/usr/bin/env python3
"""#480-#482: the 12 cold cells, their drive sprites, the freezer parts and the body bag (original pixel maps).

Run from the repo root: python tools/make_net_cells.py
"""
from PIL import Image

ITEM = "assets/foundry_settlements/textures/item/"
DRIVE = "assets/foundry_settlements/textures/block/drive/cells/"
SHEET = "docs/art/net-cells-481.png"

SIZES = ["1k", "4k", "16k", "64k"]

# name: (label, label shade, symbol)
GROUPS = {
    "food": ((196, 128, 44), (150, 92, 30), ["......", "...g..", "..g...", ".wwww.", ".wwww.", "..ww.."]),
    "organ": ((172, 54, 58), (126, 36, 42), ["......", ".w..w.", "wwwwww", ".wwww.", "..ww..", "......"]),
    "corpse": ((104, 118, 84), (76, 88, 62), ["......", ".wwww.", "w.ww.w", "wwwwww", ".w.w..", "......"]),
}

# A frosted canister: cap with two contacts, label window, a row of size marks.
CANISTER = [
    "................",
    "....oooooooo....",
    "....oMyMMyMo....",
    "...oooooooooo...",
    "...oHHHHHHHFo...",
    "...oHLLLLLLFo...",
    "...oHLLLLLLFo...",
    "...oHLLLLLLFo...",
    "...oHLLLLLLFo...",
    "...oHLLLLLLFo...",
    "...oHLLLLLLFo...",
    "...oHFFFFFFSo...",
    "...oHppppppSo...",
    "...oFSSSSSSSo...",
    "....oooooooo....",
    "................",
]

BANK = [
    "................",
    ".ooooooooooooo..",
    ".oHHHHHoHHHHHo..",
    ".oHFFFSoHFFFSo..",
    ".oHFaaSoHFaaSo..",
    ".oHFFFSoHFFFSo..",
    ".oSSSSSoSSSSSo..",
    ".ooooooooooooo..",
    ".oHHHHHoHHHHHo..",
    ".oHFFFSoHFFFSo..",
    ".oHFaaSoHFaaSo..",
    ".oHFFFSoHFFFSo..",
    ".oSSSSSoSSSSSo..",
    ".ooooooooooooo..",
    "................",
    "................",
]

ARRAY = [
    "................",
    "..oooooooooooo..",
    ".oMMMMMMMMMMMMo.",
    ".oMoooooooooomo.",
    ".oMoHaoHaoHaomo.",
    ".oMoFSoFSoFSomo.",
    ".oMoooooooooomo.",
    ".oMoHaoHaoHaomo.",
    ".oMoFSoFSoFSomo.",
    ".oMoooooooooomo.",
    ".oMoHaoHaoHaomo.",
    ".oMoFSoFSoFSomo.",
    ".oMoooooooooomo.",
    ".ommmmmmmmmmmmo.",
    "..oooooooooooo..",
    "................",
]

BAG = [
    "................",
    "................",
    "................",
    "......ooooo.....",
    ".....oTtttTo....",
    "....ooooooooo...",
    "...oBBBBBBBBBo..",
    "..oBbbzzzzzbbBo.",
    "..oBbbbbbbbbbdo.",
    "..oBbbbbbbbbbdo.",
    "..odbbbbbbbbddo.",
    "...oddddddddddo.",
    "....oooooooooo..",
    "................",
    "................",
    "................",
]

FULL_BAG = [
    "................",
    "..........oooo..",
    ".........oBBBbo.",
    "........oBbbbzdo",
    ".......ooBbbzbdo",
    "......oTTobzbbo.",
    ".....oBBTTzbbdo.",
    "....oBbbbzTTdo..",
    "...oBbbbzbbTTo..",
    "..oBbbbzbbbbo...",
    ".oBbbbzbbbddo...",
    ".oBbbzbbbddo....",
    ".oBbzbbbddo.....",
    ".odzbbdddo......",
    "..oddddoo.......",
    "...oooo.........",
]

PALETTE = {
    "o": (38, 42, 52),
    "H": (232, 242, 250),
    "F": (172, 200, 222),
    "S": (112, 140, 168),
    "M": (176, 178, 184),
    "m": (116, 118, 128),
    "y": (222, 184, 76),
    "a": (92, 214, 226),
    "B": (96, 100, 78),
    "b": (74, 78, 60),
    "d": (50, 54, 42),
    "z": (168, 166, 150),
    "T": (156, 122, 74),
    "t": (116, 88, 52),
    "w": (246, 240, 220),
    "g": (86, 160, 62),
}


def paint(rows, extra=None):
    colours = dict(PALETTE, **(extra or {}))
    assert len(rows) == 16 and all(len(r) == 16 for r in rows), rows
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        for x, c in enumerate(row):
            if c != ".":
                img.putpixel((x, y), colours[c] + (255,))
    return img


def cell(group, size):
    label, shade, symbol = GROUPS[group]
    img = paint(CANISTER, {"L": label, "p": PALETTE["F"]})
    for y in range(6):
        for x, c in enumerate(symbol[y]):
            if c != ".":
                img.putpixel((5 + x, 5 + y), PALETTE[c] + (255,))
    # One pip for 1k up to four for 64k.
    for k in range(size + 1):
        img.putpixel((4 + 2 * k, 12), shade + (255,))
    return img


def drive(group, size):
    label, shade, _ = GROUPS[group]
    img = Image.new("RGBA", (16, 16))
    for y in range(16):
        for x in range(16):
            n = ((x * 7 + y * 13) % 5) - 2
            base = shade if y >= 2 else label
            img.putpixel((x, y), tuple(max(0, min(255, c + n * 3)) for c in base) + (255,))
    # Front face is (0,0)-(5,2): a frost strip and the size marks below it.
    for x in range(5):
        img.putpixel((x, 0), PALETTE["F"] + (255,))
    for k in range(size + 1):
        img.putpixel((k + 1, 1), PALETTE["H"] + (255,))
    # The status light samples (5,2) and tints it.
    img.putpixel((5, 2), (255, 255, 255, 255))
    return img


def main():
    import os

    for folder in (ITEM, DRIVE, os.path.dirname(SHEET)):
        os.makedirs(folder, exist_ok=True)
    sheet = []
    for group in GROUPS:
        row = []
        for k, name in enumerate(SIZES):
            img = cell(group, k)
            img.save(f"{ITEM}{group}_storage_cell_{name}.png")
            row.append(img)
        for k, name in enumerate(SIZES):
            img = drive(group, k)
            img.save(f"{DRIVE}{group}_{name}.png")
            row.append(img)
        sheet.append(row)
    parts = []
    for name, rows in (("freezer_bank", BANK), ("freezer_array", ARRAY), ("body_bag", BAG), ("bagged_body", FULL_BAG)):
        img = paint(rows)
        img.save(f"{ITEM}{name}.png")
        parts.append(img)
    sheet.append(parts)

    out = Image.new("RGBA", (8 * 18 * 8, len(sheet) * 18 * 8), (60, 60, 60, 255))
    for y, row in enumerate(sheet):
        for x, img in enumerate(row):
            big = img.resize((128, 128), Image.NEAREST)
            out.alpha_composite(big, (x * 144 + 8, y * 144 + 8))
    out.save(SHEET)


if __name__ == "__main__":
    main()
