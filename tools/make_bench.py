"""BN1: the fabrication bench (declaration, model, hand-drawn textures, recipe, loot table, tags, lang).

A steel workbench: a drawer cabinet and two iron legs under a brushed-steel top with a cutting mat, a
tool board at the back, a vise at the front, a jointed lamp and a half-built prosthetic on the mat.

Run after tools/make_blocks.py (its main() rewrites the creative tab and the mineable tags; this script
adds its block back and is safe to run again). Usage: python tools/make_bench.py
"""
import os
import sys

from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_blocks as mb  # noqa: E402
from make_sculptures import merged  # noqa: E402

NS, ROOT, put = mb.NS, mb.ROOT, mb.put
NAME = "fabrication_bench"

PALETTE = {
    # steel: highlight, light, base, shade, dark
    "H": (214, 220, 226), "L": (174, 182, 190), "S": (140, 148, 158), "D": (100, 108, 120), "K": (62, 68, 80),
    # outline / holes
    "O": (36, 40, 48),
    # cutting mat
    "G": (58, 104, 88), "g": (48, 88, 76), "t": (112, 160, 136),
    # tool board wood
    "W": (150, 108, 66), "w": (128, 90, 54), "x": (92, 62, 36),
    # red grips, brass, lamp light, blue power light
    "R": (176, 62, 48), "r": (126, 40, 32), "Y": (214, 172, 74), "y": (160, 122, 46),
    "F": (255, 244, 196), "f": (250, 214, 120), "B": (110, 196, 255), "b": (46, 122, 200),
}

TEXTURES = {
    # The top: a riveted steel plate framing a green cutting mat with a measuring grid.
    "top": """
        HHHHHHHHHHHHHHHL
        HOLLLLLLLLLLLLOD
        HLSSSSSSSSSSSSSD
        HLSOOOOOOOOOOSSD
        HLSOGGtGGGtGGOSD
        HLSOGGgGGGgGGOSD
        HLSOtgtgtgtgtOSD
        HLSOGGgGGGgGGOSD
        HLSOGGgGGGgGGOSD
        HLSOtgtgtgtgtOSD
        HLSOGGgGGGgGGOSD
        HLSOGGtGGGtGGOSD
        HLSOOOOOOOOOOSSD
        HLSSSSSSSSSSSSSD
        HOSSSSSSSSSSSSOD
        LDDDDDDDDDDDDDDK
    """,
    # Brushed steel with a seam and rivets: the top's edge, the cabinet's sides and the shelf.
    "steel": """
        HHHHHHHHHHHHHHHH
        LLLLLLLLLLLLLLLL
        SOSSSSSSSSSSSSOS
        SSSSLLSSSSSSSSSS
        SSSSSSSSSDDSSSSS
        DDDDDDDDDDDDDDDD
        KKKKKKKKKKKKKKKK
        LLLLLLLLLLLLLLLL
        SSSSSSSSSSSSSSSS
        SSLLLSSSSSSSDDSS
        SSSSSSSSLLSSSSSS
        SOSSSSSSSSSSSSOS
        SSSSDDDSSSSSSSSS
        SSSSSSSSSSLLSSSS
        DDDDDDDDDDDDDDDD
        KKKKKKKKKKKKKKKK
    """,
    # The cabinet's front: three drawers with brass handles.
    "drawers": """
        KKKKKKKKKKKKKKKK
        KHHHHHHHHHHHHHDK
        KLSSSYYYYYYSSSDK
        KLSSSyyyyyySSSDK
        KDDDDDDDDDDDDDDK
        KOOOOOOOOOOOOOOK
        KHHHHHHHHHHHHHDK
        KLSSSYYYYYYSSSDK
        KLSSSyyyyyySSSDK
        KDDDDDDDDDDDDDDK
        KOOOOOOOOOOOOOOK
        KHHHHHHHHHHHHHDK
        KLSSSYYYYYYSSSDK
        KLSSSyyyyyySSSDK
        KDDDDDDDDDDDDDDK
        KKKKKKKKKKKKKKKK
    """,
    # Dark iron: legs, vise, lamp arm.
    "iron": """
        SSDDDDDDDDDDDDKK
        SDDDDDKKDDDDDDDK
        DDDDDDDDDDDDDDDK
        DDSSDDDDDDDKDDDK
        DDDDDDDDDDDDDDDK
        DDDDDDDDSSDDDDDK
        DKDDDDDDDDDDDDDK
        DDDDDDDDDDDDDDDK
        DDDDDSSDDDDDKDDK
        DDDDDDDDDDDDDDDK
        DDDDDDDDDDDDDDDK
        DDKDDDDDDSSDDDDK
        DDDDDDDDDDDDDDDK
        DDDDDDKDDDDDDDDK
        DDDDDDDDDDDDDDDK
        KKKKKKKKKKKKKKKK
    """,
    # The tool board (8 rows used): a wrench, a hammer, pliers and a screwdriver on pegs.
    "board": """
        xxxxxxxxxxxxxxxx
        xHWHWSSSWRWOWOWx
        xHHHWSSSWRWWOWWx
        xWHWWWYWWRWWSWWx
        xWHWWWYWWHWRWRWx
        xWHWWWYWWHWRWRWx
        xHHHWWYWWHWrWrWx
        xxxxxxxxxxxxxxxx
        xWWWwWWWwWWWwWWx
        xWWWwWWWwWWWwWWx
        xWWWwWWWwWWWwWWx
        xWWWwWWWwWWWwWWx
        xWWWwWWWwWWWwWWx
        xWWWwWWWwWWWwWWx
        xWWWwWWWwWWWwWWx
        xxxxxxxxxxxxxxxx
    """,
    # The lamp's glass.
    "lamp": """
        ffffffffffffffff
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        fFFFFFFFFFFFFFFf
        ffffffffffffffff
    """,
    # The power light of the piece being built.
    "light": """
        bbbbbbbbbbbbbbbb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bBBBBBBBBBBBBBBb
        bbbbbbbbbbbbbbbb
    """,
}


def draw(grid):
    rows = [r.strip() for r in grid.strip().splitlines()]
    assert len(rows) == 16 and all(len(r) == 16 for r in rows), [len(r) for r in rows]
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for y, row in enumerate(rows):
        for x, c in enumerate(row):
            px[x, y] = PALETTE[c] + (255,)
    return img


def span(a, b):
    """A face's texture extent for a box from `a` to `b` on one axis, kept inside the 16 pixels."""
    size = b - a
    start = a if 0 <= a and b <= 16 else 0
    return start, start + size


def part(frm, to, tex, **faces):
    """One cuboid; `faces` names a different texture for a face (`up="top"`)."""
    x, y, z = (span(frm[i], to[i]) for i in range(3))
    # v runs downwards, so a face's top row is the box's top.
    down = (16 - y[1], 16 - y[0])
    uv = {
        "north": [x[0], down[0], x[1], down[1]], "south": [x[0], down[0], x[1], down[1]],
        "east": [z[0], down[0], z[1], down[1]], "west": [z[0], down[0], z[1], down[1]],
        "up": [x[0], z[0], x[1], z[1]], "down": [x[0], z[0], x[1], z[1]],
    }
    out = {f: {"texture": f"#{faces.get(f, tex)}", "uv": uv[f]} for f in uv}
    return {"from": list(frm), "to": list(to), "faces": out}


def board():
    """The tool board: its front shows the whole row of tools."""
    e = part((0, 14, 14), (16, 22, 16), "iron", north="board", south="steel")
    e["faces"]["north"]["uv"] = [0, 0, 16, 8]
    return e


ELEMENTS = [
    # The drawer cabinet, the two right legs and the shelf between them.
    part((1, 0, 2), (7, 12, 15), "steel", north="drawers"),
    part((13, 0, 2), (15, 12, 4), "iron"),
    part((13, 0, 13), (15, 12, 15), "iron"),
    part((7, 2, 3), (15, 3, 14), "steel"),
    # The top.
    part((0, 12, 1), (16, 14, 16), "steel", up="top"),
    board(),
    # The vise: base, two jaws, the screw and its bar.
    part((11, 14, 2), (15, 15, 6), "iron"),
    part((11, 15, 2), (15, 17, 3), "iron", up="steel"),
    part((11, 15, 4), (15, 17, 5), "iron", up="steel"),
    part((12.5, 15, 0), (13.5, 16, 2), "steel"),
    part((11.5, 15.25, 0), (14.5, 15.75, 0.5), "iron"),
    # The lamp: foot, post, arm, shade and glass.
    part((1, 14, 11), (4, 15, 14), "iron"),
    part((2, 15, 12), (3, 21, 13), "iron"),
    part((3, 20, 12), (6, 21, 13), "iron"),
    part((4, 18, 10), (8, 20, 14), "iron"),
    part((4.5, 17.5, 10.5), (7.5, 18, 13.5), "lamp"),
    # A bionic arm being built on the mat: forearm, joint, hand and its light.
    part((3, 14, 5), (7, 16, 7), "steel"),
    part((7, 14, 5.25), (8, 15.5, 6.75), "iron"),
    part((8, 14, 5), (10, 15.5, 7), "steel"),
    part((4.5, 16, 5.5), (5.5, 16.25, 6.5), "light"),
]

SHAPE_BOXES = [[0, 0, 1, 16, 14, 16], [0, 14, 14, 16, 22, 16]]


def main():
    for tex, grid in TEXTURES.items():
        path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{NAME}_{tex}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        draw(grid).save(path)
    put(f"data/{NS}/sunrise/block/{NAME}.json", {
        "template": "minecraft:white_glazed_terracotta",
        "properties": {"hardness": 3.0, "explosion_resistance": 6.0, "sounds": "minecraft:iron_block", "occludes": False},
        "shapes": mb.turned(*SHAPE_BOXES),
    })
    textures = {k: f"{NS}:block/{NAME}_{k}" for k in TEXTURES}
    textures["particle"] = f"{NS}:block/{NAME}_steel"
    put(f"assets/{NS}/models/block/{NAME}.json", {"parent": "minecraft:block/block", "textures": textures, "elements": ELEMENTS})
    put(f"assets/{NS}/blockstates/{NAME}.json",
        {"variants": {f"facing={f}": ({"model": f"{NS}:block/{NAME}", "y": 90 * q} if q else {"model": f"{NS}:block/{NAME}"}) for f, q in mb.FACINGS.items()}})
    put(f"assets/{NS}/items/{NAME}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{NAME}"}})
    # Iron block x1, iron ingot x4, redstone x2, smithing table x1.
    put(f"data/{NS}/recipe/{NAME}.json", {
        "type": "minecraft:crafting_shaped", "category": "decorations",
        "pattern": ["R R", "ISI", "IBI"],
        "key": {"R": "minecraft:redstone", "I": "minecraft:iron_ingot", "S": "minecraft:smithing_table", "B": "minecraft:iron_block"},
        "result": {"id": f"{NS}:{NAME}", "count": 1},
    })
    put(f"data/{NS}/loot_table/blocks/{NAME}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{NAME}"}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{NAME}",
    })
    merged("data/minecraft/tags/block/mineable/pickaxe.json", "values", [f"{NS}:{NAME}"])
    merged(f"data/{NS}/sunrise/creative_tab/main.json", "items", [f"{NS}:{NAME}"])


if __name__ == "__main__":
    main()
