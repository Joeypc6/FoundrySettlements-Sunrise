"""Writes Foundry Settlements' own blocks: declarations, models, item definitions, recipes, loot tables,
tags and their original 16x16 textures (drawn here, no outside art). Building blocks are full cubes;
the recreation furniture (chair, game tables, hoopstone ring, horseshoe pin) and the prison's blocks
(prisoner's cot, food trough, the warden's desk hut block) have their own shapes and element models;
the prisoner uniform (tunic, trousers) is two wearable items with one equipment asset.

Usage: python tools/make_blocks.py   (writes assets/ and data/ next to tools/)
"""

import json
import os
import random

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"


def put(path, value):
    out = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(value, indent=2) + "\n")


def shade(rgb, k):
    return tuple(max(0, min(255, int(c * k))) for c in rgb)


def timber_frame():
    """Cream plaster between dark oak beams: a frame round the edge and a brace corner to corner."""
    rnd = random.Random(7)
    plaster = (222, 207, 170)
    beam = (86, 60, 38)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            px[x, y] = shade(plaster, rnd.uniform(0.93, 1.04))
    def wood(x, y):
        # Grain runs along the beam; the darker rows read as its edges.
        px[x, y] = shade(beam, rnd.uniform(0.85, 1.1))
    # One pixel of beam on each edge: two blocks side by side show one two-pixel beam.
    for i in range(16):
        wood(i, 0)
        wood(i, 15)
        wood(0, i)
        wood(15, i)
    # The brace, two pixels wide, bottom left to top right.
    for i in range(1, 15):
        wood(i, 15 - i)
        if 14 - i >= 1:
            wood(i, 14 - i)
    # Pegs where the brace meets the frame.
    for x, y in ((1, 13), (13, 1)):
        px[x, y] = shade(beam, 0.6)
    return img


def shingles():
    """Overlapping rows of wooden shingles, each row offset by half a shingle, a shadow under each."""
    rnd = random.Random(11)
    wood = (150, 84, 52)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    for row in range(4):
        y0 = row * 4
        offset = 0 if row % 2 == 0 else 2
        tones = [rnd.uniform(0.85, 1.12) for _ in range(5)]
        for y in range(y0, y0 + 4):
            for x in range(16):
                k = tones[((x + offset) // 4) % 5]
                k *= rnd.uniform(0.95, 1.03)
                if (x + offset) % 4 == 0:
                    k *= 0.62  # the gap between two shingles
                if y == y0 + 3:
                    k *= 0.55  # the row's shadow on the one below
                elif y == y0:
                    k *= 1.12  # the lit lower edge of the row above's overlap
                px[x, y] = shade(wood, k)
    return img


BLOCKS = {
    "timber_frame": {
        "en": "Timber Frame", "de": "Fachwerk",
        "texture": timber_frame,
        "pattern": ["PS", "SP"], "key": {"P": "minecraft:oak_planks", "S": "minecraft:stick"},
        "template": "minecraft:oak_planks",
    },
    "shingles": {
        "en": "Wooden Shingles", "de": "Holzschindeln",
        "texture": shingles,
        "pattern": ["##", "##"], "key": {"#": "minecraft:oak_slab"},
        "template": "minecraft:oak_planks",
    },
}



# ---------------------------------------------------------------- recreation furniture (R1)

WOOD = (128, 86, 52)


def canvas(fill, seed, jitter=(0.94, 1.05)):
    rnd = random.Random(seed)
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            px[x, y] = shade(fill, rnd.uniform(*jitter)) + (255,)
    return img, px, rnd


def furniture_wood():
    """Walnut-brown boards with darker grain lines running along them."""
    img, px, rnd = canvas(WOOD, 21)
    for y in range(16):
        for x in range(16):
            if (y + (x // 6)) % 5 == 0:
                px[x, y] = shade(WOOD, rnd.uniform(0.7, 0.8)) + (255,)
    for x in (5, 11):
        for y in range(16):
            px[x, y] = shade(WOOD, 0.58) + (255,)
    return img


def chair_seat():
    """A woven rush seat: tight straw strands crossing in a basket weave, a wooden rim."""
    straw = (200, 164, 96)
    img, px, rnd = canvas(straw, 22)
    for y in range(16):
        for x in range(16):
            cell = ((x // 2) + (y // 2)) % 2
            k = 1.06 if cell == 0 else 0.86
            if (x if cell == 0 else y) % 2 == 1:
                k *= 0.9
            px[x, y] = shade(straw, k * rnd.uniform(0.96, 1.03)) + (255,)
    for i in range(16):
        for x, y in ((i, 0), (i, 15), (0, i), (15, i)):
            px[x, y] = shade(WOOD, rnd.uniform(0.75, 0.95)) + (255,)
    return img


def felt_top(felt, seed):
    img, px, rnd = canvas(felt, seed, (0.95, 1.04))
    for i in range(16):
        for x, y in ((i, 0), (i, 15), (0, i), (15, i)):
            px[x, y] = shade(WOOD, rnd.uniform(0.8, 1.0)) + (255,)
        for x, y in ((i, 1), (i, 14), (1, i), (14, i)):
            if 1 <= i <= 14:
                px[x, y] = shade(felt, 0.7) + (255,)
    return img, px, rnd


def billiards_top():
    """Green cloth in a wooden rim, six black pockets, two balls and the white cue ball."""
    img, px, rnd = felt_top((40, 118, 64), 23)
    for x, y in ((1, 1), (14, 1), (1, 14), (14, 14), (1, 7), (14, 7), (1, 8), (14, 8)):
        px[x, y] = (16, 16, 16, 255)
    for (x, y), c in (((5, 5), (190, 30, 30)), ((9, 10), (230, 190, 30)), ((10, 4), (40, 60, 170)), ((6, 11), (245, 245, 238))):
        px[x, y] = c + (255,)
    # The head string, a faint chalk line.
    for x in range(3, 13):
        px[x, 12] = shade((40, 118, 64), 1.18) + (255,)
    return img


def billiards_side():
    """The table's apron: dark wood with a brass trim line and a pocket net at the corners."""
    img, px, rnd = canvas(shade(WOOD, 0.8), 24)
    for x in range(16):
        px[x, 0] = (40, 118, 64, 255)
        px[x, 1] = shade(WOOD, 0.55) + (255,)
        px[x, 3] = (196, 158, 60, 255)
    for y in range(4, 16):
        for x in (0, 15):
            px[x, y] = shade(WOOD, 0.55) + (255,)
    return img


def chess_top():
    """An 8x8 board of light and dark squares, two pixels each."""
    light, dark = (226, 208, 168), (74, 46, 30)
    img, px, rnd = canvas(light, 25)
    for y in range(16):
        for x in range(16):
            c = light if ((x // 2) + (y // 2)) % 2 == 0 else dark
            px[x, y] = shade(c, rnd.uniform(0.95, 1.04)) + (255,)
    return img


def poker_top():
    """Deep teal cloth: a stack of red and blue chips, two cards face down and one face up."""
    felt = (26, 98, 78)
    img, px, rnd = felt_top(felt, 26)
    for (x, y), c in (((4, 4), (190, 34, 34)), ((5, 4), (190, 34, 34)), ((4, 5), (150, 20, 20)), ((11, 11), (40, 70, 180)),
                      ((10, 11), (40, 70, 180)), ((11, 10), (230, 230, 230)), ((4, 11), (230, 230, 230))):
        px[x, y] = c + (255,)
    for x in range(8, 11):
        for y in range(3, 7):
            px[x, y] = (150, 30, 40, 255) if (x + y) % 2 else (120, 22, 34, 255)
    for x in range(6, 9):
        for y in range(8, 12):
            px[x, y] = (244, 240, 230, 255)
    px[7, 9] = (200, 20, 20, 255)
    px[7, 10] = (200, 20, 20, 255)
    return img


def ur_board():
    """The royal game's board, three rows: 4 + 2 squares, a bridge, and the middle row of 8, with
    rosettes on five squares. Lapis squares with shell dots in a dark wood frame."""
    frame = (84, 52, 32)
    img, px, rnd = canvas(frame, 27)
    lapis, shell, rose = (44, 74, 156), (232, 226, 206), (176, 52, 40)
    def square(cx, cy, kind):
        # Plain squares are lapis; patterned ones shell with a lapis eye; rosettes shell with red petals.
        base = lapis if kind == "plain" else shell
        for y in range(cy, cy + 2):
            for x in range(cx, cx + 2):
                px[x, y] = shade(base, rnd.uniform(0.94, 1.05)) + (255,)
        if kind == "rose":
            px[cx, cy] = rose + (255,)
            px[cx + 1, cy + 1] = rose + (255,)
        elif kind == "dots":
            px[cx + 1, cy] = lapis + (255,)
    # The board lies across z 4..12 of the block: rows at y 5, 7 and 9 of the texture.
    for col in range(8):
        x = col * 2
        for row, y in ((0, 5), (1, 7), (2, 9)):
            if row != 1 and col in (4, 5):
                continue  # the narrow bridge: only the middle row
            rosette = (row != 1 and col in (0, 6)) or (row == 1 and col == 3)
            square(x, y, "rose" if rosette else ("dots" if col in (2, 7) or (row == 1 and col == 6) else "plain"))
    return img


def hoop_stone():
    """Rough grey stone with chisel bands, for the hoopstone ring's post and hoop."""
    stone = (128, 126, 120)
    img, px, rnd = canvas(stone, 28, (0.85, 1.1))
    for x in range(16):
        for y in (4, 11):
            px[x, y] = shade(stone, 0.65) + (255,)
    for y in range(16):
        if y % 7 == 3:
            px[(y * 5) % 16, y] = shade(stone, 1.25) + (255,)
    return img


def horseshoe_pit():
    """Packed sandy clay round the pin, scuffed where the horseshoes land."""
    clay = (184, 156, 108)
    img, px, rnd = canvas(clay, 29, (0.88, 1.08))
    for x, y in ((3, 4), (4, 4), (11, 9), (12, 10), (6, 12), (7, 12)):
        px[x, y] = shade(clay, 0.7) + (255,)
    return img


def horseshoe_pin():
    """Forged iron: a bright edge, a dark side and hammer marks."""
    iron = (186, 188, 192)
    img, px, rnd = canvas(iron, 30, (0.9, 1.05))
    for y in range(16):
        px[0, y] = shade(iron, 1.15) + (255,)
        px[15, y] = shade(iron, 0.6) + (255,)
        if y % 4 == 1:
            px[7, y] = shade(iron, 0.75) + (255,)
    return img


# The small parts (game pieces, chips, cards, balls, horseshoes) take 2x2 swatches of one texture,
# a 4x4 grid of 4-pixel cells, each lit at its top left.
SWATCHES = {
    "ivory": (0, 0, (226, 214, 180)), "ebony": (1, 0, (44, 30, 24)), "red": (2, 0, (182, 32, 32)), "blue": (3, 0, (40, 72, 182)),
    "card": (0, 1, (244, 240, 230)), "back": (1, 1, (140, 26, 36)), "yellow": (2, 1, (230, 190, 30)), "black": (3, 1, (22, 22, 22)),
    "iron": (0, 2, (172, 174, 180)), "gold": (1, 2, (214, 170, 60)), "green": (2, 2, (40, 118, 64)), "dark": (3, 2, (70, 46, 28)),
    "stone": (0, 3, (128, 126, 120)), "white": (1, 3, (250, 250, 246)), "cue": (2, 3, (196, 160, 104)), "teal": (3, 3, (26, 98, 78)),
}


def pieces():
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for cx, cy, c in SWATCHES.values():
        for y in range(4):
            for x in range(4):
                k = 1.12 if x + y < 3 else (0.8 if x + y > 4 else 1.0)
                px[cx * 4 + x, cy * 4 + y] = shade(c, k) + (255,)
    return img


TEXTURES = {
    "furniture_pieces": pieces,
    "furniture_wood": furniture_wood,
    "chair_seat": chair_seat,
    "billiards_table_top": billiards_top,
    "billiards_table_side": billiards_side,
    "chess_table_top": chess_top,
    "poker_table_top": poker_top,
    "game_of_ur_board": ur_board,
    "hoopstone": hoop_stone,
    "horseshoe_pit": horseshoe_pit,
    "horseshoe_pin": horseshoe_pin,
}


def box(frm, to, tex, top=None):
    """One model element; `top` textures the up face differently."""
    faces = {f: {"texture": f"#{tex}"} for f in ("north", "south", "east", "west", "down")}
    faces["up"] = {"texture": f"#{top or tex}"}
    return {"from": list(frm), "to": list(to), "faces": faces}


def bit(frm, to, color):
    """A small part in one swatch colour of the pieces texture."""
    cx, cy, _ = SWATCHES[color]
    uv = [cx * 4 + 1, cy * 4 + 1, cx * 4 + 3, cy * 4 + 3]
    faces = {f: {"texture": "#pieces", "uv": uv} for f in ("north", "south", "east", "west", "up", "down")}
    return {"from": list(frm), "to": list(to), "faces": faces}


def chips(x, z, colors):
    """A stack of poker chips, 1.5 pixels across and half a pixel each, from the felt (y 13) up."""
    return [bit((x, 13 + 0.5 * k, z), (x + 1.5, 13.5 + 0.5 * k, z + 1.5), c) for k, c in enumerate(colors)]


def legs(h, inset=1, w=2):
    a, b = inset, 16 - inset - w
    return [box((x, 0, z), (x + w, h, z + w), "wood") for x in (a, b) for z in (a, b)]


def shape(*boxes):
    """Shape boxes from pixel coordinates to block units."""
    return [[round(v / 16, 4) for v in b] for b in boxes]


def rotate(b, quarter):
    """A pixel box turned `quarter` quarter-turns clockwise seen from above (blockstate y rotation)."""
    x1, y1, z1, x2, y2, z2 = b
    for _ in range(quarter):
        x1, z1, x2, z2 = 16 - z2, x1, 16 - z1, x2
    return [x1, y1, z1, x2, y2, z2]


# The chair faces north in its model: the sitter looks north, the back is on the south side.
CHAIR_BOXES = [[1, 0, 1, 15, 10, 15], [1, 10, 13, 15, 16, 15]]
FACINGS = {"north": 0, "east": 1, "south": 2, "west": 3}

FURNITURE = {
    "chair": {
        "en": "Chair", "de": "Stuhl",
        "template": "minecraft:white_glazed_terracotta",  # its horizontal `facing`, front toward the placer
        "sounds": "minecraft:oak_planks", "tool": "axe", "hardness": 2.0,
        "textures": {"wood": "furniture_wood", "seat": "chair_seat", "particle": "furniture_wood"},
        # Seat on four legs; a back of two posts, a top rail and two slats.
        "elements": legs(8) + [box((1, 8, 1), (15, 10, 15), "wood", "seat"),
                               box((1, 10, 13), (3, 20, 15), "wood"), box((13, 10, 13), (15, 20, 15), "wood"),
                               box((3, 16, 13.5), (13, 19, 14.5), "wood"),
                               box((5, 10, 13.5), (7, 16, 14.5), "wood"), box((9, 10, 13.5), (11, 16, 14.5), "wood")],
        "shapes": {"properties": ["facing"],
                   "values": {f: shape(*[rotate(b, q) for b in CHAIR_BOXES]) for f, q in FACINGS.items()}},
        "pattern": ["P  ", "PPP", "S S"], "key": {"P": "#minecraft:planks", "S": "minecraft:stick"}, "count": 2,
    },
    "billiards_table": {
        "en": "Billiards Table", "de": "Billardtisch",
        "template": "minecraft:oak_planks", "sounds": "minecraft:oak_planks", "tool": "axe", "hardness": 2.0,
        "textures": {"wood": "furniture_wood", "top": "billiards_table_top", "side": "billiards_table_side", "rail": "billiards_table_side", "pieces": "furniture_pieces", "particle": "billiards_table_side"},
        # Cloth in a raised wooden cushion rail, pockets at the corners and sides, the balls racked.
        "elements": legs(10) + [box((0, 10, 0), (16, 14, 16), "side", "top"),
                                box((1, 14, 0), (15, 15, 1), "rail"), box((1, 14, 15), (15, 15, 16), "rail"),
                                box((0, 14, 1), (1, 15, 7), "rail"), box((0, 14, 9), (1, 15, 15), "rail"),
                                box((15, 14, 1), (16, 15, 7), "rail"), box((15, 14, 9), (16, 15, 15), "rail"),
                                bit((4, 14, 11), (5, 15, 12), "white"), bit((9, 14, 5), (10, 15, 6), "red"),
                                bit((10, 14, 4), (11, 15, 5), "yellow"), bit((10, 14, 6), (11, 15, 7), "blue"),
                                bit((11, 14, 5), (12, 15, 6), "black"),
                                bit((2, 14.5, 13), (13, 15, 13.5), "cue")],
        "shapes": {"default": shape([0, 0, 0, 16, 14, 16])},
        "pattern": ["GGG", "###", "S S"], "key": {"G": "minecraft:green_carpet", "#": "#minecraft:wooden_slabs", "S": "minecraft:stick"}, "count": 1,
    },
    "chess_table": {
        "en": "Chess Table", "de": "Schachtisch",
        "template": "minecraft:oak_planks", "sounds": "minecraft:oak_planks", "tool": "axe", "hardness": 2.0,
        "textures": {"wood": "furniture_wood", "top": "chess_table_top", "pieces": "furniture_pieces", "particle": "furniture_wood"},
        # A pedestal table, a game under way: ivory against ebony, kings a pixel taller.
        "elements": [box((3, 0, 3), (13, 1, 13), "wood"), box((6, 1, 6), (10, 10, 10), "wood"), box((0, 10, 0), (16, 12, 16), "wood", "top"),
                     bit((2.5, 12, 12.5), (3.5, 13.5, 13.5), "ivory"), bit((6.5, 12, 12.5), (7.5, 13.5, 13.5), "ivory"),
                     bit((8.5, 12, 14.5), (9.5, 15, 15.5), "ivory"), bit((10.5, 12, 8.5), (11.5, 14, 9.5), "ivory"),
                     bit((4.5, 12, 10.5), (5.5, 13.5, 11.5), "ivory"),
                     bit((4.5, 12, 2.5), (5.5, 13.5, 3.5), "ebony"), bit((10.5, 12, 2.5), (11.5, 13.5, 3.5), "ebony"),
                     bit((8.5, 12, 0.5), (9.5, 15, 1.5), "ebony"), bit((6.5, 12, 6.5), (7.5, 14, 7.5), "ebony"),
                     bit((12.5, 12, 4.5), (13.5, 13.5, 5.5), "ebony")],
        "shapes": {"default": shape([0, 0, 0, 16, 12, 16])},
        "pattern": ["BW", "##", "SS"], "key": {"B": "minecraft:black_carpet", "W": "minecraft:white_carpet", "#": "#minecraft:wooden_slabs", "S": "minecraft:stick"}, "count": 1,
    },
    "poker_table": {
        "en": "Poker Table", "de": "Pokertisch",
        "template": "minecraft:oak_planks", "sounds": "minecraft:oak_planks", "tool": "axe", "hardness": 2.0,
        "textures": {"wood": "furniture_wood", "top": "poker_table_top", "pieces": "furniture_pieces", "particle": "furniture_wood"},
        # A hand dealt at each side (cards face down), chip stacks and the pot in the middle.
        "elements": legs(11, 2) + [box((0, 11, 0), (16, 13, 16), "wood", "top"),
                                   bit((6, 13, 1.5), (8, 13.2, 4), "back"), bit((8.5, 13, 1.5), (10.5, 13.2, 4), "back"),
                                   bit((6, 13, 12), (8, 13.2, 14.5), "back"), bit((8.5, 13, 12), (10.5, 13.2, 14.5), "card"),
                                   bit((1.5, 13, 6), (4, 13.2, 8), "back"), bit((12, 13, 8.5), (14.5, 13.2, 10.5), "back"),
                                   *chips(3, 2.5, ["red", "white", "red", "red"]), *chips(11.5, 12, ["blue", "blue", "white"]),
                                   *chips(12, 3.5, ["white", "red"]), *chips(3, 11.5, ["red", "blue", "red"]),
                                   *chips(7, 7, ["gold", "red", "blue", "gold", "white"]), *chips(8.5, 8, ["red", "red"])],
        "shapes": {"default": shape([0, 0, 0, 16, 13, 16])},
        "pattern": ["GP", "##", "SS"], "key": {"G": "minecraft:green_carpet", "P": "minecraft:paper", "#": "#minecraft:wooden_slabs", "S": "minecraft:stick"}, "count": 1,
    },
    "game_of_ur_board": {
        "en": "Game of Ur Board", "de": "Königliches Spiel von Ur",
        "template": "minecraft:oak_planks", "sounds": "minecraft:oak_planks", "tool": "axe", "hardness": 1.0,
        "textures": {"wood": "furniture_wood", "top": "game_of_ur_board", "pieces": "furniture_pieces", "particle": "game_of_ur_board"},
        # The board with a few pieces on it (ivory and ebony counters) and the four pyramid dice.
        "elements": [box((0, 0, 4), (16, 2, 12), "wood", "top"),
                     bit((2.5, 2, 5.5), (3.5, 2.5, 6.5), "ivory"), bit((8.5, 2, 7.5), (9.5, 2.5, 8.5), "ivory"),
                     bit((6.5, 2, 9.5), (7.5, 2.5, 10.5), "ebony"), bit((12.5, 2, 7.5), (13.5, 2.5, 8.5), "ebony"),
                     bit((8.5, 2, 5.5), (9.5, 3, 6.5), "ivory"), bit((10.5, 2, 5), (11.5, 3, 6), "ivory"),
                     bit((9.5, 2, 9.5), (10.5, 3, 10.5), "ivory")],
        "shapes": {"default": shape([0, 0, 4, 16, 2, 12])},
        "pattern": ["LBL"], "key": {"L": "minecraft:lapis_lazuli", "B": "#minecraft:wooden_slabs"}, "count": 1,
    },
    "hoopstone_ring": {
        "en": "Hoopstone Ring", "de": "Steinring",
        "template": "minecraft:stone", "sounds": "minecraft:stone", "tool": "pickaxe", "hardness": 1.5,
        "textures": {"stone": "hoopstone", "pieces": "furniture_pieces", "particle": "hoopstone"},
        # A post on a footing carrying an eight-sided stone hoop, stones lying round it.
        "elements": [box((4, 0, 4), (12, 2, 12), "stone"), box((7, 2, 7), (9, 9, 9), "stone"),
                     box((6, 9, 2), (10, 11, 3), "stone"), box((6, 9, 13), (10, 11, 14), "stone"),
                     box((2, 9, 6), (3, 11, 10), "stone"), box((13, 9, 6), (14, 11, 10), "stone"),
                     box((3, 9, 3), (6, 11, 4), "stone"), box((3, 9, 4), (4, 11, 6), "stone"),
                     box((10, 9, 3), (13, 11, 4), "stone"), box((12, 9, 4), (13, 11, 6), "stone"),
                     box((3, 9, 12), (6, 11, 13), "stone"), box((3, 9, 10), (4, 11, 12), "stone"),
                     box((10, 9, 12), (13, 11, 13), "stone"), box((12, 9, 10), (13, 11, 12), "stone"),
                     box((7, 8, 3), (9, 9, 7), "stone"), box((7, 8, 9), (9, 9, 13), "stone"),
                     bit((2, 0, 11), (3.5, 1, 12.5), "stone"), bit((12, 0, 2.5), (13, 1, 3.5), "stone")],
        "shapes": {"default": shape([4, 0, 4, 12, 2, 12], [7, 2, 7, 9, 9, 9], [2, 9, 2, 14, 11, 14])},
        "pattern": [" C ", "C C", " W "], "key": {"C": "minecraft:cobblestone", "W": "minecraft:cobblestone_wall"}, "count": 1,
    },
    "horseshoe_pin": {
        "en": "Horseshoe Pin", "de": "Hufeisenpflock",
        "template": "minecraft:stone", "sounds": "minecraft:iron_block", "tool": "pickaxe", "hardness": 1.5,
        "textures": {"pit": "horseshoe_pit", "pin": "horseshoe_pin", "pieces": "furniture_pieces", "particle": "horseshoe_pin"},
        # A ringer round the pin (a horseshoe lying open to the east) and one short in the pit.
        "elements": [box((2, 0, 2), (14, 1, 14), "pit"), box((7, 1, 7), (9, 10, 9), "pin"),
                     bit((5.5, 1, 5.5), (10, 1.5, 6.5), "iron"), bit((5.5, 1, 9.5), (10, 1.5, 10.5), "iron"),
                     bit((5.5, 1, 6.5), (6.5, 1.5, 9.5), "iron"),
                     bit((3, 1, 11), (4, 1.5, 13.5), "iron"), bit((6, 1, 11), (7, 1.5, 13.5), "iron"),
                     bit((3, 1, 13.5), (7, 1.5, 14), "iron")],
        "shapes": {"default": shape([2, 0, 2, 14, 1, 14], [7, 1, 7, 9, 10, 9])},
        "pattern": ["I", "I", "D"], "key": {"I": "minecraft:iron_ingot", "D": "minecraft:coarse_dirt"}, "count": 1,
    },
}



# ---------------------------------------------------------------- the prison (RC1)
# Drawn stand-ins; tools/ai_textures.py replaces them with the Higgsfield prison sheet's.

def plain(fill, seed, jitter=(0.88, 1.08)):
    return lambda: canvas(fill, seed, jitter)[0]


TEXTURES.update({
    "prison_iron": plain((70, 70, 74), 31),
    "prison_wood": plain((104, 70, 44), 32),
    "prisoner_blanket": plain((120, 120, 118), 33),
    "prisoner_mattress": plain((214, 200, 170), 34),
    "warden_desk_top": plain((60, 84, 52), 35),
    "warden_desk_front": plain((84, 56, 36), 36),
    "warden_ledger": plain((128, 64, 40), 37),
    "food_trough_side": plain((110, 76, 48), 38),
    "food_trough_gruel": plain((196, 188, 168), 39, (0.94, 1.05)),
})


def panel(frm, to, faces, default):
    """A box with its own texture on some faces; `faces` maps a face to (texture, full uv?)."""
    out = {}
    for f in ("north", "south", "east", "west", "up", "down"):
        tex, full = faces.get(f, (default, False))
        out[f] = {"texture": f"#{tex}", **({"uv": [0, 0, 16, 16]} if full else {})}
    return {"from": list(frm), "to": list(to), "faces": out}


def turned(*boxes):
    """Shapes for each facing of a model drawn facing north."""
    return {"properties": ["facing"], "values": {f: shape(*[rotate(b, q) for b in boxes]) for f, q in FACINGS.items()}}


COT_BOXES = [[1, 0, 0, 15, 9.5, 15], [1, 0, 15, 15, 12, 16]]
TROUGH_BOXES = [[1, 0, 3, 15, 7, 13]]
DESK_BOXES = [[0, 0, 1, 16, 14, 15]]

# The prison's blocks (every one turned by its `facing`, front toward the placer). The warden's desk is
# the prison's hut block (src/engine/huts.rs registers `hut_<work>` for every work).
PRISON = {
    "prisoner_cot": {
        "en": "Prisoner's Cot", "de": "Häftlingspritsche",
        "template": "minecraft:white_glazed_terracotta", "sounds": "minecraft:white_wool", "tool": "axe", "hardness": 1.0,
        "textures": {"wood": "prison_wood", "mattress": "prisoner_mattress", "blanket": "prisoner_blanket", "particle": "prisoner_blanket"},
        # A low plank frame on four legs, a straw mattress, a grey blanket over the foot (north), a
        # pillow and a headboard at the head (south).
        "elements": legs(4) + [box((1, 4, 0.5), (15, 6, 15.5), "wood"),
                               box((1.5, 6, 1), (14.5, 8, 15), "mattress"),
                               box((1.25, 6.5, 0.75), (14.75, 8.5, 10.5), "blanket"),
                               box((3, 8, 11.5), (13, 9.5, 14.5), "mattress"),
                               box((1, 4, 15), (15, 11, 16), "wood"),
                               box((1, 0, 15), (3, 12, 16), "wood"), box((13, 0, 15), (15, 12, 16), "wood")],
        "shapes": turned(*COT_BOXES),
        "pattern": ["WGG", "PPP"], "key": {"W": "minecraft:white_wool", "G": "minecraft:gray_wool", "P": "#minecraft:planks"}, "count": 1,
    },
    "food_trough": {
        "en": "Food Trough", "de": "Futtertrog",
        "template": "minecraft:white_glazed_terracotta", "sounds": "minecraft:oak_planks", "tool": "axe", "hardness": 2.0,
        "textures": {"side": "food_trough_side", "gruel": "food_trough_gruel", "iron": "prison_iron", "particle": "food_trough_side"},
        # A plank box bound by two iron bands, gruel inside, its long side east-west.
        "elements": [box((1, 0, 3), (15, 1, 13), "side"),
                     box((1, 1, 3), (15, 7, 4), "side"), box((1, 1, 12), (15, 7, 13), "side"),
                     box((1, 1, 4), (2, 7, 12), "side"), box((14, 1, 4), (15, 7, 12), "side"),
                     box((2, 1, 4), (14, 5, 12), "gruel"),
                     box((3, 0, 2.75), (4, 7.25, 3), "iron"), box((12, 0, 2.75), (13, 7.25, 3), "iron"),
                     box((3, 0, 13), (4, 7.25, 13.25), "iron"), box((12, 0, 13), (13, 7.25, 13.25), "iron")],
        "shapes": turned(*TROUGH_BOXES),
        "pattern": ["P P", "PIP"], "key": {"P": "#minecraft:planks", "I": "minecraft:iron_ingot"}, "count": 1,
    },
    "hut_warden": {
        "en": "Prison (Warden's Desk)", "de": "Gefängnis (Wärterpult)",
        "template": "minecraft:white_glazed_terracotta", "sounds": "minecraft:oak_planks", "tool": "axe", "hardness": 10.0,
        "explosion_resistance": 1200.0,
        "textures": {"wood": "prison_wood", "top": "warden_desk_top", "front": "warden_desk_front", "ledger": "warden_ledger",
                     "pieces": "furniture_pieces", "particle": "prison_wood"},
        # Two drawer pedestals under a blotter top, the drawers toward the visitor (north); on top the
        # prison ledger, an ink pot with a quill and the cell keys.
        "elements": [panel((1, 0, 2), (7, 12, 14), {"north": ("front", True)}, "wood"),
                     panel((9, 0, 2), (15, 12, 14), {"north": ("front", True)}, "wood"),
                     box((7, 4, 2), (9, 12, 3), "wood"),
                     panel((0, 12, 1), (16, 14, 15), {"up": ("top", True)}, "wood"),
                     panel((3, 14, 6), (8, 15, 11), {"up": ("ledger", True), "north": ("ledger", True)}, "ledger"),
                     bit((10, 14, 4), (11.5, 15.5, 5.5), "black"), bit((10.5, 15.5, 4.5), (11, 18, 5), "white"),
                     bit((11, 14, 9), (13, 14.3, 11), "iron"), bit((11.5, 14.3, 9.5), (12.5, 14.6, 10.5), "dark")],
        "shapes": turned(*DESK_BOXES),
        "pattern": ["XTX", "BIB", "XXX"], "key": {"X": "#minecraft:planks", "T": "minecraft:gold_ingot", "I": "minecraft:iron_bars", "B": "minecraft:stone_bricks"}, "count": 1,
    },
}

# Prisoner clothes: worn (chest, legs) through vanilla's equippable component and one equipment asset,
# so a prisoner colonist shows them (src/engine/citizens.rs draws worn armour from its asset).
UNIFORM = {
    "prisoner_tunic": {"en": "Prisoner's Tunic", "de": "Häftlingshemd", "slot": "chest", "armor": 1.0,
                       "pattern": ["O O", "WOW", "OWO"]},
    "prisoner_trousers": {"en": "Prisoner's Trousers", "de": "Häftlingshose", "slot": "legs", "armor": 1.0,
                          "pattern": ["OWO", "W W", "O O"]},
}
STRIPES = ((214, 112, 40), (226, 220, 204))


def uniform_layer(legs_only):
    """The equipment layer (64x32, the player skin's layout): orange and white stripes, two rows each."""
    img = Image.new("RGBA", (64, 32))
    px = img.load()
    rnd = random.Random(40)
    regions = [(0, 16, 16, 32), (16, 16, 40, 32)] + ([] if legs_only else [(40, 16, 56, 32)])
    for x0, y0, x1, y1 in regions:
        for y in range(y0, y1):
            for x in range(x0, x1):
                px[x, y] = shade(STRIPES[(y // 2) % 2], rnd.uniform(0.92, 1.05)) + (255,)
    return img


def uniform():
    for layer, legs_only in (("humanoid", False), ("humanoid_leggings", True)):
        path = os.path.join(ROOT, "assets", NS, "textures", "entity", "equipment", layer, "prisoner_uniform.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        uniform_layer(legs_only).save(path)
    put(f"assets/{NS}/equipment/prisoner_uniform.json",
        {"layers": {"humanoid": [{"texture": f"{NS}:prisoner_uniform"}], "humanoid_leggings": [{"texture": f"{NS}:prisoner_uniform"}]}})
    for name, u in UNIFORM.items():
        icon = os.path.join(ROOT, "assets", NS, "textures", "item", f"{name}.png")
        os.makedirs(os.path.dirname(icon), exist_ok=True)
        if not os.path.exists(icon):  # tools/ai_textures.py draws the real ones
            img, px, _ = canvas(STRIPES[0], 41)
            img.save(icon)
        put(f"data/{NS}/sunrise/item/{name}.json", {
            "template": "minecraft:paper", "max_stack_size": 1,
            "components": {
                "minecraft:equippable": {"slot": u["slot"], "asset_id": f"{NS}:prisoner_uniform",
                                         "equip_sound": "minecraft:item.armor.equip_leather"},
                "minecraft:attribute_modifiers": [{"type": "minecraft:armor", "amount": u["armor"], "operation": "add_value",
                                                   "id": f"{NS}:{name}", "slot": u["slot"]}],
            },
        })
        put(f"assets/{NS}/models/item/{name}.json", {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{name}"}})
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{name}"}})
        put(f"data/{NS}/recipe/{name}.json", {
            "type": "minecraft:crafting_shaped", "category": "equipment", "pattern": u["pattern"],
            "key": {"O": "minecraft:orange_wool", "W": "minecraft:white_wool"},
            "result": {"id": f"{NS}:{name}", "count": 1},
        })


def furniture():
    for tex, draw in TEXTURES.items():
        path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{tex}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        draw().save(path)
    for name, b in {**FURNITURE, **PRISON}.items():
        put(f"data/{NS}/sunrise/block/{name}.json", {
            "template": b["template"],
            "properties": {"hardness": b["hardness"], "explosion_resistance": b.get("explosion_resistance", 3.0), "sounds": b["sounds"],
                           "ignited_by_lava": b["tool"] == "axe", "occludes": False},
            "shapes": b["shapes"],
        })
        textures = {k: f"{NS}:block/{v}" for k, v in b["textures"].items()}
        put(f"assets/{NS}/models/block/{name}.json", {"parent": "minecraft:block/block", "textures": textures, "elements": b["elements"]})
        if b["shapes"].get("properties") == ["facing"]:
            put(f"assets/{NS}/blockstates/{name}.json",
                {"variants": {f"facing={f}": ({"model": f"{NS}:block/{name}", "y": 90 * q} if q else {"model": f"{NS}:block/{name}"}) for f, q in FACINGS.items()}})
        else:
            put(f"assets/{NS}/blockstates/{name}.json", {"variants": {"": {"model": f"{NS}:block/{name}"}}})
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
        put(f"data/{NS}/recipe/{name}.json", {
            "type": "minecraft:crafting_shaped", "category": "decorations",
            "pattern": b["pattern"], "key": b["key"],
            "result": {"id": f"{NS}:{name}", "count": b["count"]},
        })
        put(f"data/{NS}/loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                       "condition": {"type": "minecraft:survives_explosion"}}],
            "random_sequence": f"{NS}:blocks/{name}",
        })
    uniform()


def main():
    for name, b in BLOCKS.items():
        tex = os.path.join(ROOT, "assets", NS, "textures", "block", f"{name}.png")
        os.makedirs(os.path.dirname(tex), exist_ok=True)
        b["texture"]().save(tex)
        put(f"data/{NS}/sunrise/block/{name}.json", {
            "template": b["template"],
            "properties": {"hardness": 2.0, "explosion_resistance": 3.0, "sounds": "minecraft:oak_planks", "ignited_by_lava": True},
        })
        put(f"assets/{NS}/blockstates/{name}.json", {"variants": {"": {"model": f"{NS}:block/{name}"}}})
        put(f"assets/{NS}/models/block/{name}.json", {"parent": "minecraft:block/cube_all", "textures": {"all": f"{NS}:block/{name}"}})
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
        put(f"data/{NS}/recipe/{name}.json", {
            "type": "minecraft:crafting_shaped", "category": "building",
            "pattern": b["pattern"], "key": b["key"],
            "result": {"id": f"{NS}:{name}", "count": 4},
        })
        put(f"data/{NS}/loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                       "condition": {"type": "minecraft:survives_explosion"}}],
            "random_sequence": f"{NS}:blocks/{name}",
        })
    furniture()
    # The hut blocks `tools/import_huts.py` wrote stay in the tag and the tab.
    huts = sorted(f[:-5] for f in os.listdir(os.path.join(ROOT, "data", NS, "sunrise", "block"))
                  if f.startswith(("hut_", "town_hall")))
    huts.sort(key=lambda n: n != "town_hall")
    prison = [n for n in PRISON if n not in huts]
    axe = huts + list(BLOCKS) + [n for n, b in {**FURNITURE, **PRISON}.items() if b["tool"] == "axe" and n not in huts]
    put("data/minecraft/tags/block/mineable/axe.json", {"replace": False, "values": [f"{NS}:{n}" for n in axe]})
    put("data/minecraft/tags/block/mineable/pickaxe.json",
        {"replace": False, "values": [f"{NS}:{n}" for n, b in FURNITURE.items() if b["tool"] == "pickaxe"]})
    put(f"data/{NS}/sunrise/creative_tab/main.json",
        {"title": f"itemGroup.{NS}", "icon": f"{NS}:{huts[0] if huts else 'timber_frame'}",
         "items": [f"{NS}:{n}" for n in huts + list(BLOCKS) + list(FURNITURE) + prison + list(UNIFORM)]})
    for lang, key in (("en_us", "en"), ("de_de", "de")):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        text[f"itemGroup.{NS}"] = "Foundry Settlements"
        for name, b in list(BLOCKS.items()) + list(FURNITURE.items()) + list(PRISON.items()):
            text[f"block.{NS}.{name}"] = b[key]
        for name, u in UNIFORM.items():
            text[f"item.{NS}.{name}"] = u[key]
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
