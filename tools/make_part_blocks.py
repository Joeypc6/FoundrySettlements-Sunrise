"""TS4 placed body-part blocks: `foundry_settlements:placed_part_<kind>` for the 15 natural part items.

A part is carried as an item and placed as a block (10/16 high, 12x12 footprint). Two looks, picked per client by the
player's gore option (the blockstate's `sunrise:select`; the block, its properties and shape are the same for all):
  gore OFF (the fallback): the sealed case of ART-part-icons in 3D (a 7 px base and a 3 px lid one pixel wider each
                           side); no red or flesh pixels (tools/check_gore_blocks.py)
  gore ON:                 the raw part, a cuboid cluster per kind on a 1 px steel tray (TS4 section 5), inside the
                           same 10 px height; stale and rotten recolour it, frozen rims it with frost

Writes, safe to run again:
  data/foundry_settlements/sunrise/block/placed_part_<kind>.json   template minecraft:snow (needs a full top face below,
                                                                   pops when it goes), facing/stage/frozen properties,
                                                                   immovable by pistons, no waterlogging
  data/foundry_settlements/loot_table/blocks/placed_part_<kind>.json   empty (the server drops the item with its rot)
  assets/foundry_settlements/blockstates/placed_part_<kind>.json   4 facings x 3 stages x 2 frost = 24 states
  assets/foundry_settlements/models/block/placed_part_case_base.json + placed_part_<kind>_<stage>[_f].json
  assets/foundry_settlements/textures/block/placed_part_<kind>_<stage>[_f]_{top,side}.png
  assets/foundry_settlements/models/block/placed_part_<kind>_raw.json (the shape) + ..._raw_<stage>[_f].json
  assets/foundry_settlements/textures/block/placed_part_<kind>_raw_<stage>[_f].png
  data/foundry_settlements/sunrise/item/part_<kind>.json           gains "block" (the item places its block)
  lang en_us / de_de block names
Usage: python tools/make_part_blocks.py"""
import json
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
KINDS = ["heart", "lung", "kidney", "liver", "stomach", "eye", "ear", "jaw", "arm", "hand", "leg", "foot", "finger",
         "toe", "nose"]
NAMES = {  # en, de
    "heart": ("Heart", "Herz"), "lung": ("Lung", "Lunge"), "kidney": ("Kidney", "Niere"), "liver": ("Liver", "Leber"),
    "stomach": ("Stomach", "Magen"), "eye": ("Eye", "Auge"), "ear": ("Ear", "Ohr"), "jaw": ("Jaw", "Kiefer"),
    "arm": ("Arm", "Arm"), "hand": ("Hand", "Hand"), "leg": ("Leg", "Bein"), "foot": ("Foot", "Fuß"),
    "finger": ("Finger", "Finger"), "toe": ("Toe", "Zeh"), "nose": ("Nose", "Nase"),
}
# category colours (ART-part-icons): base, lid
ORGAN = ((0xB8, 0x9A, 0x68), (0xD2, 0xB8, 0x86))
LIMB = ((0x7A, 0x4F, 0x2E), (0x9A, 0x6A, 0x40))
SENSE = ((0x7F, 0x94, 0x80), (0x9C, 0xB0, 0x9C))
CATEGORY = {"heart": ORGAN, "lung": ORGAN, "kidney": ORGAN, "liver": ORGAN, "stomach": ORGAN,
            "arm": LIMB, "hand": LIMB, "leg": LIMB, "foot": LIMB, "finger": LIMB, "toe": LIMB, "jaw": LIMB,
            "eye": SENSE, "ear": SENSE, "nose": SENSE}
OUTLINE = (0x2A, 0x20, 0x18)
AMBER = (0xC8, 0xA0, 0x40)
OLIVE = (0x6B, 0x6B, 0x2E)
FROST = (0xCF, 0xE8, 0xF5)
GLYPH_INK = (0x2A, 0x20, 0x18)
# 3x3 lid glyphs (the same family as the item icons: heart, ring, U ...)
GLYPHS = {
    "heart": ["x.x", "xxx", ".x."], "lung": ["x.x", "xxx", "x.x"], "kidney": ["xx.", "x.x", ".xx"],
    "liver": ["xxx", "xx.", "x.."], "stomach": ["xx.", "xxx", ".xx"], "eye": ["xxx", "x.x", "xxx"],
    "ear": [".xx", "x.x", "x.."], "jaw": ["x.x", "x.x", "xxx"], "arm": ["...", "xxx", "..."],
    "hand": ["x.x", "xxx", ".x."], "leg": [".x.", ".x.", ".x."], "foot": [".x.", ".x.", ".xx"],
    "finger": ["...", ".x.", "..."], "toe": ["...", ".x.", "..."], "nose": [".x.", "xxx", "x.x"],
}
STAGES = ["fresh", "stale", "rotten"]
FACINGS = ["north", "east", "south", "west"]
YROT = {"north": 0, "east": 90, "south": 180, "west": 270}


def put(path, value):
    out = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def mix(a, b, k):
    return tuple(int(a[i] * (1 - k) + b[i] * k) for i in range(3))


def shade(c, k):
    return tuple(max(0, min(255, int(v * k))) for v in c)


def textures(kind, stage, frozen):
    """The lid top (12x12 at 2,2 of 16x16) and the side sheet: lid band rows 0-2 (12 wide), base band rows 4-10
    (10 wide), underside rows 12-15."""
    base, lid = CATEGORY[kind]
    if stage == "rotten":
        lid = mix(lid, OLIVE, 0.75)
    top = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    tp = top.load()
    for y in range(2, 14):
        for x in range(2, 14):
            edge = x in (2, 13) or y in (2, 13)
            tp[x, y] = OUTLINE + (255,) if edge else shade(lid, 1.0 - 0.04 * ((x + y) % 3)) + (255,)
    for gy, row in enumerate(GLYPHS[kind]):  # 3x3 glyph, each cell 2x2 px, centred on the lid
        for gx, ch in enumerate(row):
            if ch == "x":
                for dy in range(2):
                    for dx in range(2):
                        tp[5 + gx * 2 + dx, 5 + gy * 2 + dy] = GLYPH_INK + (255,)
    side = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    sp = side.load()
    for y in range(0, 3):  # lid band
        for x in range(0, 12):
            edge = y in (0, 2) or x in (0, 11)
            sp[x, y] = OUTLINE + (255,) if edge else shade(lid, 0.85) + (255,)
    for y in range(4, 11):  # base band
        for x in range(0, 10):
            edge = y in (4, 10) or x in (0, 9)
            sp[x, y] = OUTLINE + (255,) if edge else shade(base, 0.9 - 0.05 * (y % 2)) + (255,)
    for y in range(12, 16):  # underside
        for x in range(0, 10):
            sp[x, y] = shade(base, 0.7) + (255,)
    if stage == "stale":  # two-pixel amber stripe on the lid front
        for x in range(1, 11):
            for y in (1,):
                sp[x, y] = AMBER + (255,)
        for x in range(1, 11):
            sp[x, 0] = OUTLINE + (255,)
    if stage == "rotten":  # dark stripe
        for x in range(1, 11):
            sp[x, 1] = shade(OLIVE, 0.45) + (255,)
    if frozen:  # one-pixel frost rim on the lid edge, two speckles on the base
        for x in range(2, 14):
            tp[x, 2] = FROST + (255,)
            tp[x, 13] = FROST + (255,)
        for y in range(2, 14):
            tp[2, y] = FROST + (255,)
            tp[13, y] = FROST + (255,)
        for x in range(0, 12):
            sp[x, 0] = FROST + (255,)
        sp[3, 6] = FROST + (255,)
        sp[6, 8] = FROST + (255,)
    return top, side


# --- gore ON: the raw part on its tray ------------------------------------------------------------------------------
# One 16x16 texture per look in four 8x8 regions: M the part's tissue (0,0), S its second colour (8,0),
# A the accent: a vessel, a cut face, an iris, teeth (0,8), T the steel tray (8,8).
FLESH = (0xB4, 0x44, 0x3C)
DARK = (0x6E, 0x14, 0x14)
BONE = (0xE8, 0xE0, 0xCC)
SKIN = (0xD8, 0xA8, 0x90)
TUBE = (0xE8, 0xD8, 0xB8)
VESSEL = (0x5A, 0x6A, 0xA8)
GALL = (0x5A, 0x7A, 0x3A)
EYE_WHITE = (0xE8, 0xE8, 0xE8)
IRIS = (0x4A, 0x7F, 0xB0)
PUPIL = (0x10, 0x10, 0x18)
STEEL = (0x8A, 0x92, 0x9B)
STALE_CAST = (0xA8, 0x98, 0x70)
ROT_CAST = (0x5E, 0x6A, 0x38)
# kind -> (M tissue, S second, A accent kind: a colour, "cut" or "iris")
RAW = {
    "heart": (FLESH, DARK, VESSEL), "lung": ((0xD8, 0x8A, 0x8A), (0xA8, 0x5A, 0x60), TUBE),
    "kidney": ((0x8A, 0x30, 0x30), DARK, TUBE), "liver": ((0x7A, 0x2A, 0x2A), DARK, GALL),
    "stomach": ((0xC0, 0x7A, 0x6A), (0x8E, 0x50, 0x48), TUBE), "eye": (EYE_WHITE, FLESH, "iris"),
    "ear": (SKIN, DARK, "cut"), "jaw": (FLESH, SKIN, BONE), "arm": (SKIN, FLESH, "cut"),
    "hand": (SKIN, FLESH, "cut"), "leg": (SKIN, FLESH, "cut"), "foot": (SKIN, FLESH, "cut"),
    "finger": (SKIN, TUBE, "cut"), "toe": (SKIN, TUBE, "cut"), "nose": (SKIN, DARK, "cut"),
}
M, S, A, T = (0, 0), (8, 0), (0, 8), (8, 8)


def box(x0, y0, z0, x1, y1, z1, region=M, **faces):
    """An element: every face takes `region` unless named (north=A ...)."""
    return ((x0, y0, z0), (x1, y1, z1), region, faces)


# The shapes (TS4 section 5), all on the tray (y = 1) and inside the block's 10 px height.
SHAPES = {
    "heart": [box(4, 1, 5, 9, 6, 11), box(7.5, 1, 4.5, 12.5, 6.5, 10.5), box(9, 6.5, 7, 11, 9.5, 9, A)],
    "lung": [box(3, 1, 5, 7, 9, 11), box(9, 1, 5, 13, 9, 11), box(7, 6, 7, 9, 10, 9, A), box(6, 5.5, 7.5, 10, 6.5, 8.5, A)],
    "kidney": [box(5, 1, 3, 9, 5, 7), box(7, 1, 6, 11, 5.5, 10), box(5, 1, 9, 9, 4.5, 13), box(3, 1, 7.5, 7, 2.5, 8.5, A)],
    "liver": [box(3, 1, 5, 12, 4, 11), box(3, 4, 5.5, 8, 5.5, 10.5), box(11, 1, 10, 13, 3, 12.5, A)],
    "stomach": [box(5, 1, 5, 11, 7, 10), box(6, 7, 6, 8, 10, 8, A), box(11, 1, 6, 14, 3, 8, A), box(5, 3.5, 4.9, 11, 4.5, 5, S)],
    "eye": [box(5.5, 1, 5.5, 10.5, 6, 10.5, M, north=A, up=M), box(7, 2, 10.5, 9, 4, 13, S)],
    "ear": [box(6, 1, 8, 10, 6, 9), box(6.5, 6, 8, 9.5, 7, 9), box(10, 2.5, 8, 11, 6, 9),
            box(7, 2, 7.8, 9, 5, 8, S), box(6, 1, 7.9, 10, 2, 8, A)],
    "jaw": [box(3, 1, 3, 13, 3.2, 6), box(3, 1, 6, 6, 3, 12, M, south=S), box(10, 1, 6, 13, 3, 12, M, south=S)]
           + [box(x, 3.2, 3.5, x + 1, 4.4, 4.5, A) for x in (4, 6, 8, 10, 11.5)]
           + [box(x, 3, z, x + 1, 4.2, z + 1, A) for x in (4, 11) for z in (7, 9)],
    "arm": [box(6.5, 1, 4, 9.5, 4, 12, M, south=A), box(6.5, 1, 2, 9.5, 3, 4), box(9.5, 1, 2.5, 10.5, 2.5, 4)],
    "hand": [box(6, 1, 7, 10, 3, 12, M, south=A), box(10, 1, 8, 11.5, 2.5, 10)]
            + [box(x, 1, z, x + 0.8, 2.2, 7) for x, z in ((6, 4.5), (7.1, 3.5), (8.2, 4), (9.2, 5))],
    "leg": [box(6, 1, 4, 9.5, 5, 13, M, south=A), box(6, 1, 2, 12, 3.5, 4)],
    "foot": [box(6, 1, 6, 10, 3, 11, M, south=A), box(6, 3, 8, 10, 5, 11, M, up=A)]
            + [box(x, 1, z, x + 0.8, 2.5, 6) for x, z in ((6, 3.5), (7.1, 4), (8.2, 4.4), (9.2, 4.8))],
    "finger": [box(7.5, 1, 6, 8.5, 2.2, 10, M, south=A), box(7.6, 2.2, 6.2, 8.4, 2.4, 7.4, S)],
    "toe": [box(7, 1, 6.5, 9, 2.5, 9.5, M, south=A), box(7.4, 2.5, 6.8, 8.6, 2.7, 7.8, S)],
    "nose": [box(6, 1, 6, 10, 3, 10, M, down=A), box(7, 3, 7, 9, 5, 10), box(6.5, 1.5, 5.9, 7.5, 2.5, 6, S),
             box(8.5, 1.5, 5.9, 9.5, 2.5, 6, S)],
}


def faces_of(lo, hi, region, named):
    w, h, d = hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]
    sizes = {"north": (w, h), "south": (w, h), "east": (d, h), "west": (d, h), "up": (w, d), "down": (w, d)}
    out = {}
    for face, (fw, fh) in sizes.items():
        rx, ry = named.get(face, region)
        out[face] = {"texture": "#raw", "uv": [rx, ry, round(rx + min(fw, 8), 2), round(ry + min(fh, 8), 2)]}
    return out


def raw_shape(kind):
    tray = {"from": [1, 0, 1], "to": [15, 1, 15], "faces": {
        face: {"texture": "#raw", "uv": [8, 8, 16, 16] if face in ("up", "down") else [8, 8, 16, 9]}
        for face in ("north", "south", "east", "west", "up", "down")}}
    tray["faces"]["down"]["cullface"] = "down"
    elements = [tray]
    for lo, hi, region, named in SHAPES[kind]:
        elements.append({"from": list(lo), "to": list(hi), "faces": faces_of(lo, hi, region, named)})
    return {"textures": {"particle": "#raw"}, "elements": elements}


def spoil(c, stage):
    if stage == "stale":  # desaturated 35 % with a yellow-grey cast
        grey = int(0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2])
        return mix(mix(c, (grey, grey, grey), 0.35), STALE_CAST, 0.3)
    if stage == "rotten":  # green-brown
        return mix(c, ROT_CAST, 0.72)
    return c


def raw_texture(kind, stage, frozen):
    tissue, second, accent = RAW[kind]
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 255))
    px = img.load()

    def fill(origin, colour):
        ox, oy = origin
        for y in range(8):
            for x in range(8):
                k = (1.0, 0.93, 1.06, 0.97, 1.02)[(x * 3 + y * 5 + x * y) % 5]
                c = shade(colour, k)
                if x == 0 or y == 7:  # a darker rim on the left and lower edge
                    c = shade(colour, 0.8)
                px[ox + x, oy + y] = c + (255,)

    fill(M, spoil(tissue, stage))
    fill(S, spoil(second, stage))
    if accent == "cut":  # a flesh face with a bone dot in the middle of a 3x3 end
        fill(A, spoil(FLESH, stage))
        px[A[0] + 1, A[1] + 1] = spoil(BONE, stage) + (255,)
    elif accent == "iris":  # the eye's 5x5 front: white, a 3x3 iris, the pupil
        fill(A, spoil(EYE_WHITE, stage))
        for y in range(1, 4):
            for x in range(1, 4):
                px[A[0] + x, A[1] + y] = spoil(IRIS, stage) + (255,)
        px[A[0] + 2, A[1] + 2] = PUPIL + (255,)
        px[A[0], A[1] + 4] = spoil(FLESH, stage) + (255,)
    else:
        fill(A, spoil(accent, stage))
    for y in range(8):  # the tray: plain steel with a darker rim
        for x in range(8):
            edge = x in (0, 7) or y in (0, 7)
            px[T[0] + x, T[1] + y] = shade(STEEL, 0.72 if edge else 1.0) + (255,)
    if stage == "rotten":  # darker spots
        for ox, oy in (M, S, A):
            for dx, dy in ((2, 2), (5, 3), (3, 5), (6, 6)):
                r, g, b, _ = px[ox + dx, oy + dy]
                px[ox + dx, oy + dy] = shade((r, g, b), 0.55) + (255,)
    if frozen:  # frost along every region's top edge and a few crystals
        for ox, oy in (M, S, A):
            for x in range(0, 8, 2):
                px[ox + x, oy] = FROST + (255,)
            px[ox + 5, oy + 3] = FROST + (255,)
            px[ox + 2, oy + 6] = FROST + (255,)
        px[T[0] + 2, T[1] + 2] = FROST + (255,)
        px[T[0] + 5, T[1] + 5] = FROST + (255,)
    return img


def variant(stage, frozen):
    return stage + ("_f" if frozen else "")


def main():
    base_model = {
        "textures": {"particle": "#side"},
        "elements": [
            {"from": [3, 0, 3], "to": [13, 7, 13], "faces": {
                "north": {"texture": "#side", "uv": [0, 4, 10, 11]}, "south": {"texture": "#side", "uv": [0, 4, 10, 11]},
                "east": {"texture": "#side", "uv": [0, 4, 10, 11]}, "west": {"texture": "#side", "uv": [0, 4, 10, 11]},
                "down": {"texture": "#side", "uv": [0, 12, 10, 16], "cullface": "down"},
                "up": {"texture": "#side", "uv": [0, 12, 10, 16]}}},
            {"from": [2, 7, 2], "to": [14, 10, 14], "faces": {
                "north": {"texture": "#side", "uv": [0, 0, 12, 3]}, "south": {"texture": "#side", "uv": [0, 0, 12, 3]},
                "east": {"texture": "#side", "uv": [0, 0, 12, 3]}, "west": {"texture": "#side", "uv": [0, 0, 12, 3]},
                "down": {"texture": "#side", "uv": [0, 12, 12, 16]},
                "up": {"texture": "#top", "uv": [2, 2, 14, 14]}}},
        ],
    }
    put(f"assets/{NS}/models/block/placed_part_case_base.json", base_model)
    for kind in KINDS:
        put(f"assets/{NS}/models/block/placed_part_{kind}_raw.json", raw_shape(kind))
        states = {}
        for stage in STAGES:
            for frozen in (False, True):
                v = variant(stage, frozen)
                top, side = textures(kind, stage, frozen)
                tdir = os.path.join(ROOT, "assets", NS, "textures", "block")
                os.makedirs(tdir, exist_ok=True)
                top.save(os.path.join(tdir, f"placed_part_{kind}_{v}_top.png"))
                side.save(os.path.join(tdir, f"placed_part_{kind}_{v}_side.png"))
                put(f"assets/{NS}/models/block/placed_part_{kind}_{v}.json", {
                    "parent": f"{NS}:block/placed_part_case_base",
                    "textures": {"top": f"{NS}:block/placed_part_{kind}_{v}_top",
                                 "side": f"{NS}:block/placed_part_{kind}_{v}_side",
                                 "particle": f"{NS}:block/placed_part_{kind}_{v}_side"},
                })
                raw_texture(kind, stage, frozen).save(os.path.join(tdir, f"placed_part_{kind}_raw_{v}.png"))
                put(f"assets/{NS}/models/block/placed_part_{kind}_raw_{v}.json", {
                    "parent": f"{NS}:block/placed_part_{kind}_raw",
                    "textures": {"raw": f"{NS}:block/placed_part_{kind}_raw_{v}",
                                 "particle": f"{NS}:block/placed_part_{kind}_raw_{v}"},
                })
                for facing in FACINGS:
                    case = {"model": f"{NS}:block/placed_part_{kind}_{v}"}
                    raw = {"model": f"{NS}:block/placed_part_{kind}_raw_{v}"}
                    if YROT[facing]:
                        case["y"] = raw["y"] = YROT[facing]
                    states[f"facing={facing},frozen={'true' if frozen else 'false'},stage={stage}"] = {
                        "sunrise:select": {"property": f"{NS}:gore", "cases": [{"when": "on", "apply": raw}],
                                           "fallback": case}}
        put(f"assets/{NS}/blockstates/placed_part_{kind}.json", {"variants": states})
        put(f"data/{NS}/sunrise/block/placed_part_{kind}.json", {
            "template": "minecraft:snow",
            "item": False,
            "block_item": f"{NS}:part_{kind}",
            "properties": {"hardness": 0.2, "explosion_resistance": 0.5, "sounds": "minecraft:white_wool",
                           "occludes": False, "random_ticks": False, "replaceable": False,
                           "push_reaction": "IMMOVEABLE"},
            "state_properties": {
                "facing": {"type": "enum", "values": FACINGS},
                "stage": {"type": "enum", "values": STAGES},
                "frozen": {"type": "boolean"},
            },
            "default_state": {"facing": "south", "stage": "fresh", "frozen": "false"},
            "shapes": {"default": [[0.125, 0, 0.125, 0.875, 0.625, 0.875]]},
            "collision_shapes": {"default": [[0.125, 0, 0.125, 0.875, 0.625, 0.875]]},
        })
        put(f"data/{NS}/loot_table/blocks/placed_part_{kind}.json", {
            "type": "minecraft:block", "pools": [], "random_sequence": f"{NS}:blocks/placed_part_{kind}"})
        item_path = os.path.join(ROOT, "data", NS, "sunrise", "item", f"part_{kind}.json")
        with open(item_path, encoding="utf-8") as f:
            item = json.load(f)
        item["block"] = f"{NS}:placed_part_{kind}"
        item["max_stack_size"] = 1
        put(f"data/{NS}/sunrise/item/part_{kind}.json", item)
    for lang, idx in (("en_us", 0), ("de_de", 1)):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        for kind in KINDS:
            text[f"block.{NS}.placed_part_{kind}"] = NAMES[kind][idx]
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
