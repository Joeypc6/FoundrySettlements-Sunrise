"""Generate 3D held/clean/ground item models, tier textures, and display_context item definitions for all 33 body parts & bionics (#247).

Reproducible:
  python tools/make_part_models.py           # PR 1: held 3D models + clean 3D models + GUI/held split
  python tools/make_part_models.py --ground  # PR 2: also generate ground gore models + blood pool texture + ground split
"""
import json
import os
import sys
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
ASSETS = os.path.join(ROOT, "assets", NS)

NATURAL = [
    "heart", "lung", "kidney", "liver", "stomach", "eye", "ear", "jaw",
    "arm", "hand", "leg", "foot", "finger", "toe", "nose",
]

# (item_id, shape_slot, tier, has_clean_gui)
PROSTHETICS = [
    ("peg_leg", "peg_leg", "wood", False),
    ("wooden_hand", "wooden_hand", "wood", False),
    ("simple_prosthetic_arm", "prosthetic_arm", "simple", True),
    ("simple_prosthetic_leg", "leg", "simple", True),
    ("cochlear_implant", "ear", "simple", True),
    ("bionic_arm", "arm", "bionic", True),
    ("bionic_leg", "leg", "bionic", True),
    ("bionic_eye", "eye", "bionic", True),
    ("bionic_ear", "ear", "bionic", True),
    ("bionic_spine", "spine", "bionic", True),
    ("bionic_heart", "heart", "bionic", True),
    ("bionic_stomach", "stomach", "bionic", True),
    ("advanced_bionic_arm", "arm", "advanced", True),
    ("advanced_bionic_leg", "leg", "advanced", True),
    ("advanced_bionic_eye", "eye", "advanced", True),
    ("relic_arm", "arm", "relic", True),
    ("relic_leg", "leg", "relic", True),
    ("relic_eye", "eye", "relic", True),
]

# 4 quadrants of a 16x16 texture: M primary (0,0), S secondary (8,0), A accent/glow (0,8), G trim (8,8)
M, S, A, G = (0, 0), (8, 0), (0, 8), (8, 8)


def box(x0, y0, z0, x1, y1, z1, region=M, **faces):
    return ((x0, y0, z0), (x1, y1, z1), region, faces)


# 3D cuboid shapes centred around (8, y, 8), resting at y=0 (lifted off tray from make_part_blocks.py)
SHAPES = {
    "heart": [
        box(4, 0, 5, 9, 5, 11),
        box(7.5, 0, 4.5, 12.5, 5.5, 10.5),
        box(9, 5.5, 7, 11, 8.5, 9, A),
        box(5.5, 5, 7, 7.2, 7.2, 8.8, S),
    ],
    "lung": [
        box(3, 0, 5, 7, 8, 11),
        box(9, 0, 5, 13, 8, 11),
        box(7, 5, 7, 9, 9.5, 9, A),
        box(6, 4.5, 7.5, 10, 5.5, 8.5, A),
    ],
    "kidney": [
        box(5, 0, 3, 9, 4, 7),
        box(7, 0, 6, 11, 4.5, 10),
        box(5, 0, 9, 9, 3.5, 13),
        box(3, 0, 7.5, 7, 1.8, 8.8, A),
    ],
    "liver": [
        box(3, 0, 5, 12, 3.2, 11),
        box(3, 3.2, 5.5, 8, 5, 10.5),
        box(11, 0, 10, 13, 2.2, 12.5, A),
    ],
    "stomach": [
        box(5, 0, 5, 11, 6, 10),
        box(6, 6, 6, 8, 9, 8, A),
        box(11, 0, 6, 14, 2.2, 8, A),
        box(5, 2.5, 4.8, 11, 3.6, 5, S),
    ],
    "eye": [
        box(5.5, 0, 5.5, 10.5, 5, 10.5, M, north=A, up=M),
        box(7, 1.2, 10.5, 9, 3.2, 13, S),
    ],
    "ear": [
        box(6, 0, 7.5, 10, 5, 8.8),
        box(6.5, 5, 7.5, 9.5, 6.2, 8.8),
        box(10, 1.5, 7.5, 11.2, 5, 8.8),
        box(7, 1.2, 7.2, 9, 4.2, 7.5, S),
        box(6, 0, 7.3, 10, 1.2, 7.5, A),
    ],
    "jaw": [
        box(3, 0, 3, 13, 2.4, 6),
        box(3, 0, 6, 6, 2.2, 12, M, south=S),
        box(10, 0, 6, 13, 2.2, 12, M, south=S),
    ] + [box(x, 2.4, 3.5, x + 1, 3.8, 4.5, A) for x in (4, 6, 8, 10, 11.5)]
      + [box(x, 2.2, z, x + 1, 3.5, z + 1, A) for x in (4, 11) for z in (7, 9)],
    "arm": [
        box(6.5, 0, 4, 9.5, 3.2, 12.5, M, south=A),
        box(6.5, 0, 2, 9.5, 2.2, 4),
        box(9.5, 0, 2.5, 10.6, 1.8, 4),
    ],
    "hand": [
        box(6, 0, 7, 10, 2.2, 12, M, south=A),
        box(10, 0, 8, 11.5, 1.8, 10),
    ] + [box(x, 0, z, x + 0.8, 1.6, 7) for x, z in ((6, 4.5), (7.1, 3.5), (8.2, 4), (9.2, 5))],
    "leg": [
        box(6, 0, 4, 9.5, 4, 13, M, south=A),
        box(6, 0, 1.8, 12, 2.6, 4),
    ],
    "foot": [
        box(6, 0, 6, 10, 2.2, 11, M, south=A),
        box(6, 2.2, 8, 10, 4.2, 11, M, up=A),
    ] + [box(x, 0, z, x + 0.8, 1.8, 6) for x, z in ((6, 3.5), (7.1, 4), (8.2, 4.4), (9.2, 4.8))],
    "finger": [
        box(7.3, 0, 5.5, 8.7, 1.5, 10.5, M, south=A),
        box(7.4, 1.5, 5.7, 8.6, 1.8, 7.2, S),
    ],
    "toe": [
        box(6.8, 0, 6.2, 9.2, 1.8, 9.8, M, south=A),
        box(7.2, 1.8, 6.5, 8.8, 2.1, 7.7, S),
    ],
    "nose": [
        box(6, 0, 6, 10, 2.2, 10, M, down=A),
        box(7, 2.2, 7, 9, 4.4, 10),
        box(6.5, 0.6, 5.8, 7.5, 1.6, 6, S),
        box(8.5, 0.6, 5.8, 9.5, 1.6, 6, S),
    ],
    "spine": [
        box(6.5, 0, 2, 9.5, 2.5, 4, M),
        box(7, 0.4, 4, 9, 2.1, 5, S),
        box(6.2, 0, 5, 9.8, 2.8, 7.2, M),
        box(7.2, 0.6, 7.2, 8.8, 2.4, 8.2, A),
        box(6.2, 0, 8.2, 9.8, 2.8, 10.4, M),
        box(7, 0.4, 10.4, 9, 2.1, 11.4, S),
        box(6.5, 0, 11.4, 9.5, 2.5, 13.5, M),
    ],
    "peg_leg": [
        box(6.2, 0, 10.5, 9.8, 3.4, 13.5, S),
        box(7.2, 0.6, 2.5, 8.8, 2.2, 10.5, M),
        box(7, 0.4, 1.8, 9, 2.4, 2.5, A),
    ],
    "wooden_hand": [
        box(6.2, 0, 9.5, 9.8, 2.6, 12.2, S),
        box(6.4, 0, 6, 9.6, 2.2, 9.5, M),
        box(6.6, 0.2, 3.8, 7.8, 1.6, 6, M),
        box(8.2, 0.2, 4.2, 9.4, 1.6, 6, M),
    ],
    "prosthetic_arm": [
        box(6.2, 0, 10.2, 9.8, 3.2, 13, S),
        box(7.1, 0.5, 4, 8.9, 2.3, 10.2, M),
        box(6.8, 0.4, 2, 7.6, 2.0, 4, A),
        box(8.4, 0.4, 2.4, 9.2, 2.0, 4, A),
    ],
}

# Extra accent/trim plates for bionic, advanced, and relic tiers
BIONIC_ACCENTS = {
    "arm": [box(6.4, 0.8, 6.2, 9.6, 2.4, 8.2, A), box(6.3, 0, 9.8, 9.7, 3.3, 10.5, G)],
    "leg": [box(5.9, 1.0, 6.5, 9.6, 3.0, 8.8, A), box(5.9, 0, 10.2, 9.6, 4.1, 11.0, G)],
    "eye": [box(5.4, 0.8, 5.4, 10.6, 4.2, 6.2, A)],
    "ear": [box(6.8, 1.6, 7.1, 9.2, 3.8, 7.6, A)],
    "heart": [box(5.6, 1.5, 4.3, 8.6, 4.0, 5.1, A), box(4.0, 0, 4.9, 12.6, 0.8, 10.6, G)],
    "stomach": [box(6.2, 1.8, 4.7, 9.8, 4.2, 5.2, A), box(4.9, 0, 4.9, 11.1, 0.8, 10.1, G)],
    "spine": [box(6.8, 2.6, 5.2, 9.2, 3.3, 10.2, A)],
}

TIER_PALETTES = {
    "wood": ((168, 123, 74), (112, 76, 44), (82, 56, 34), (192, 152, 102)),
    "simple": ((142, 144, 150), (116, 78, 46), (199, 124, 72), (106, 108, 116)),
    "bionic": ((148, 156, 166), (78, 84, 94), (79, 163, 255), (196, 204, 212)),
    "advanced": ((88, 94, 106), (52, 56, 66), (79, 163, 255), (216, 176, 74)),
    "relic": ((236, 210, 126), (176, 138, 52), (226, 212, 255), (252, 244, 206)),
}

DISPLAY_HELD = {
    "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.55, 0.55, 0.55]},
    "thirdperson_lefthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.55, 0.55, 0.55]},
    "firstperson_righthand": {"rotation": [0, 45, 0], "translation": [0, 2.0, 0], "scale": [0.6, 0.6, 0.6]},
    "firstperson_lefthand": {"rotation": [0, 225, 0], "translation": [0, 2.0, 0], "scale": [0.6, 0.6, 0.6]},
    "ground": {"rotation": [0, 0, 0], "translation": [0, 0, 0], "scale": [0.55, 0.55, 0.55]},
    "fixed": {"rotation": [0, 180, 0], "translation": [0, 2.0, 0], "scale": [0.75, 0.75, 0.75]},
    "head": {"rotation": [0, 0, 0], "translation": [0, 14, 0], "scale": [0.65, 0.65, 0.65]},
    "gui": {"rotation": [30, 225, 0], "translation": [0, 2.0, 0], "scale": [0.8, 0.8, 0.8]},
}

DISPLAY_CASE = {
    "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.42, 0.42, 0.42]},
    "thirdperson_lefthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.42, 0.42, 0.42]},
    "firstperson_righthand": {"rotation": [0, 45, 0], "translation": [0, 1.5, 0], "scale": [0.48, 0.48, 0.48]},
    "firstperson_lefthand": {"rotation": [0, 225, 0], "translation": [0, 1.5, 0], "scale": [0.48, 0.48, 0.48]},
    "ground": {"rotation": [0, 0, 0], "translation": [0, 0, 0], "scale": [0.45, 0.45, 0.45]},
    "fixed": {"rotation": [0, 180, 0], "translation": [0, 1.0, 0], "scale": [0.6, 0.6, 0.6]},
    "head": {"rotation": [0, 0, 0], "translation": [0, 14, 0], "scale": [0.55, 0.55, 0.55]},
    "gui": {"rotation": [30, 225, 0], "translation": [0, 0, 0], "scale": [0.65, 0.65, 0.65]},
}


def put_json(rel, data):
    path = os.path.join(ASSETS, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(data, indent=2) + "\n")


def shade(c, k):
    return tuple(max(0, min(255, int(v * k))) for v in c)


def write_tier_textures():
    tdir = os.path.join(ASSETS, "textures", "item")
    os.makedirs(tdir, exist_ok=True)
    for tier, (m, s, a, g) in TIER_PALETTES.items():
        img = Image.new("RGBA", (16, 16), (0, 0, 0, 255))
        px = img.load()
        for origin, col, glowing in ((M, m, False), (S, s, False), (A, a, tier in ("bionic", "advanced", "relic")), (G, g, False)):
            ox, oy = origin
            for y in range(8):
                for x in range(8):
                    k = (1.0, 0.94, 1.05, 0.97, 1.02)[(x * 3 + y * 5 + x * y) % 5]
                    c = shade(col, k)
                    if not glowing and (x == 0 or y == 7):
                        c = shade(col, 0.8)
                    px[ox + x, oy + y] = c + (255,)
        img.save(os.path.join(tdir, f"part_3d_{tier}.png"))


def faces_of(lo, hi, region, named, tex="#part"):
    w, h, d = hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]
    sizes = {"north": (w, h), "south": (w, h), "east": (d, h), "west": (d, h), "up": (w, d), "down": (w, d)}
    out = {}
    for face, (fw, fh) in sizes.items():
        rx, ry = named.get(face, region)
        out[face] = {"texture": tex, "uv": [rx, ry, round(rx + min(fw, 8), 2), round(ry + min(fh, 8), 2)]}
    return out


def build_elements(boxes, tex="#part"):
    return [
        {"from": list(lo), "to": list(hi), "faces": faces_of(lo, hi, region, named, tex)}
        for lo, hi, region, named in boxes
    ]


def write_ground_pool_texture():
    tdir = os.path.join(ASSETS, "textures", "item")
    os.makedirs(tdir, exist_ok=True)
    grid = [
        "................",
        ".....ddd........",
        "...ddmmmdd......",
        "..dmmmmmmd..dd..",
        ".dmmhmmmmmd.dmd.",
        ".dmhhmmmmmddmd..",
        ".dmmmmmmmmmmmd..",
        "..dmmmmmmmmmd...",
        "..dmmhmmmmmmdd..",
        "...dmmmmmmmmmd..",
        "..dmmmmmmmmmd...",
        "..ddmmmmmmd.....",
        "....ddmmdd..dd..",
        "......dd...dmd..",
        "............d...",
        "................",
    ]
    pal = {"d": (78, 12, 12, 235), "m": (118, 18, 18, 245), "h": (152, 28, 26, 255)}
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y, row in enumerate(grid):
        for x, ch in enumerate(row):
            if ch in pal:
                px[x, y] = pal[ch]
    img.save(os.path.join(tdir, "part_ground_pool.png"))


def write_ground_part_textures():
    tdir = os.path.join(ASSETS, "textures", "item")
    bdir = os.path.join(ASSETS, "textures", "block")
    os.makedirs(tdir, exist_ok=True)
    for kind in NATURAL:
        src = Image.open(os.path.join(bdir, f"placed_part_{kind}_raw_fresh.png")).convert("RGBA")
        out = Image.new("RGBA", (16, 16), (0, 0, 0, 255))
        sp, op = src.load(), out.load()
        for y in range(16):
            for x in range(16):
                r, g, b, a = sp[x, y]
                # Wet darker blood tint: darken green/blue more than red and add subtle wet sheen
                wet = (x + y * 3) % 7 == 0
                nr = max(0, min(255, int(r * (0.92 if wet else 0.78) + (18 if wet else 8))))
                ng = max(0, min(255, int(g * 0.48)))
                nb = max(0, min(255, int(b * 0.48)))
                op[x, y] = (nr, ng, nb, a)
        out.save(os.path.join(tdir, f"part_{kind}_ground.png"))


def write_natural_models(with_ground=False):
    for kind in NATURAL:
        tex = f"{NS}:block/placed_part_{kind}_raw_fresh"
        put_json(f"models/item/part_{kind}_3d.json", {
            "textures": {"part": tex, "particle": tex},
            "display": DISPLAY_HELD,
            "elements": build_elements(SHAPES[kind]),
        })
        # Clean 3D model: sealed specimen case (same clean art as placed_part_<kind>_fresh, zero gore)
        put_json(f"models/item/part_{kind}_3d_clean.json", {
            "parent": f"{NS}:block/placed_part_{kind}_fresh",
            "display": DISPLAY_CASE,
        })
        if with_ground:
            gtex = f"{NS}:item/part_{kind}_ground"
            pool_tex = f"{NS}:item/part_ground_pool"
            pool = {
                "from": [0.5, 0.05, 0.5],
                "to": [15.5, 0.15, 15.5],
                "faces": {
                    "up": {"texture": "#pool", "uv": [0, 0, 16, 16]},
                    "down": {"texture": "#pool", "uv": [0, 0, 16, 16]},
                },
            }
            lifted = [((lo[0], round(lo[1] + 0.15, 2), lo[2]), (hi[0], round(hi[1] + 0.15, 2), hi[2]), region, named)
                      for lo, hi, region, named in SHAPES[kind]]
            put_json(f"models/item/part_{kind}_ground.json", {
                "textures": {"part": gtex, "pool": pool_tex, "particle": gtex},
                "display": DISPLAY_HELD,
                "elements": [pool] + build_elements(lifted),
            })


def write_prosthetic_models():
    for item_id, slot, tier, _ in PROSTHETICS:
        tex = f"{NS}:item/part_3d_{tier}"
        boxes = list(SHAPES[slot])
        if tier in ("bionic", "advanced", "relic") and slot in BIONIC_ACCENTS:
            boxes.extend(BIONIC_ACCENTS[slot])
        put_json(f"models/item/{item_id}_3d.json", {
            "textures": {"part": tex, "particle": tex},
            "display": DISPLAY_HELD,
            "elements": build_elements(boxes),
        })


def gore_dispatch(gore_model, clean_model):
    return {
        "type": "minecraft:range_dispatch",
        "property": f"{NS}:gore",
        "fallback": {"type": "minecraft:model", "model": clean_model},
        "entries": [{"threshold": 0.5, "model": {"type": "minecraft:model", "model": gore_model}}],
    }


def write_item_definitions(with_ground=False):
    for kind in NATURAL:
        item_id = f"part_{kind}"
        cases = [{"when": "gui", "model": gore_dispatch(f"{NS}:item/{item_id}", f"{NS}:item/{item_id}_clean")}]
        if with_ground:
            cases.append({"when": "ground", "model": gore_dispatch(f"{NS}:item/{item_id}_ground", f"{NS}:item/{item_id}_3d_clean")})
        put_json(f"items/{item_id}.json", {
            "model": {
                "type": "minecraft:select",
                "property": "minecraft:display_context",
                "cases": cases,
                "fallback": gore_dispatch(f"{NS}:item/{item_id}_3d", f"{NS}:item/{item_id}_3d_clean"),
            }
        })
    for item_id, _slot, _tier, has_clean_gui in PROSTHETICS:
        gui_model = (
            gore_dispatch(f"{NS}:item/{item_id}", f"{NS}:item/{item_id}_clean")
            if has_clean_gui
            else {"type": "minecraft:model", "model": f"{NS}:item/{item_id}"}
        )
        put_json(f"items/{item_id}.json", {
            "model": {
                "type": "minecraft:select",
                "property": "minecraft:display_context",
                "cases": [{"when": "gui", "model": gui_model}],
                "fallback": {"type": "minecraft:model", "model": f"{NS}:item/{item_id}_3d"},
            }
        })


def main():
    with_ground = "--ground" in sys.argv
    write_tier_textures()
    if with_ground:
        write_ground_pool_texture()
        write_ground_part_textures()
    write_natural_models(with_ground=with_ground)
    write_prosthetic_models()
    write_item_definitions(with_ground=with_ground)
    print(f"wrote 3D models and item definitions for {len(NATURAL)} natural + {len(PROSTHETICS)} prosthetic parts (ground={with_ground})")


if __name__ == "__main__":
    main()
