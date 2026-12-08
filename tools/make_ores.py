"""Generator for #232 Foundry ores, materials, worldgen features, tags, models, 16x16 textures, and contact sheet."""
import json
import os
import random
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"


def clamp(v):
    return max(0, min(255, int(round(v))))


def shade(rgb, k):
    return (clamp(rgb[0] * k), clamp(rgb[1] * k), clamp(rgb[2] * k))


def blend(a, b, t):
    return (
        clamp(a[0] * (1 - t) + b[0] * t),
        clamp(a[1] * (1 - t) + b[1] * t),
        clamp(a[2] * (1 - t) + b[2] * t),
    )


def put_json(rel_path, data):
    path = os.path.join(ROOT, rel_path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    newline = "\n"
    if os.path.exists(path):
        with open(path, "rb") as f:
            if b"\r\n" in f.read():
                newline = "\r\n"
    with open(path, "w", encoding="utf-8", newline=newline) as f:
        f.write(json.dumps(data, indent=2) + "\n")


def save_tex(kind, name, img):
    path = os.path.join(ROOT, "assets", NS, "textures", kind, f"{name}.png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path)


ORES = [
    {
        "stone": "compacted_plasteel",
        "deepslate": "deepslate_compacted_plasteel",
        "material": "plasteel",
        "feature": "ore_compacted_plasteel",
        "hp": 8000,
        "hardness_stone": 16.0,
        "hardness_deep": 24.0,
        "resistance": 9.0,
        "tier": "needs_diamond_tool",
        "vein_size": 4,
        "veins_per_chunk": 1,
        "min_y": -64,
        "max_y": 0,
        "dist": "uniform",
        "label": "Plasteel",
    },
    {
        "stone": "silver_ore",
        "deepslate": "deepslate_silver_ore",
        "material": "silver",
        "feature": "ore_silver",
        "hp": 1500,
        "hardness_stone": 3.0,
        "hardness_deep": 4.5,
        "resistance": 3.0,
        "tier": "needs_stone_tool",
        "vein_size": 9,
        "veins_per_chunk": 7,
        "min_y": -48,
        "max_y": 48,
        "dist": "trapezoid",
        "label": "Silver",
    },
    {
        "stone": "compacted_steel",
        "deepslate": "deepslate_compacted_steel",
        "material": "steel",
        "feature": "ore_compacted_steel",
        "hp": 1500,
        "hardness_stone": 3.0,
        "hardness_deep": 4.5,
        "resistance": 3.0,
        "tier": "needs_stone_tool",
        "vein_size": 12,
        "veins_per_chunk": 10,
        "min_y": -32,
        "max_y": 96,
        "dist": "trapezoid",
        "label": "Steel",
    },
    {
        "stone": "uranium_ore",
        "deepslate": "deepslate_uranium_ore",
        "material": "uranium",
        "feature": "ore_uranium",
        "hp": 4000,
        "hardness_stone": 8.0,
        "hardness_deep": 12.0,
        "resistance": 6.0,
        "tier": "needs_iron_tool",
        "vein_size": 5,
        "veins_per_chunk": 2,
        "min_y": -64,
        "max_y": 16,
        "dist": "uniform",
        "label": "Uranium",
    },
    {
        "stone": "jade_ore",
        "deepslate": "deepslate_jade_ore",
        "material": "jade",
        "feature": "ore_jade",
        "hp": 1500,
        "hardness_stone": 3.0,
        "hardness_deep": 4.5,
        "resistance": 3.0,
        "tier": "needs_iron_tool",
        "vein_size": 6,
        "veins_per_chunk": 4,
        "min_y": -48,
        "max_y": 32,
        "dist": "trapezoid",
        "label": "Jade",
    },
]


# ---------------------------------------------------------------------------
# Original shaded stone & deepslate rock bases (zero copied vanilla pixels)
# ---------------------------------------------------------------------------

def draw_stone_base(seed):
    rnd = random.Random(seed)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    palette = [
        (114, 114, 116),
        (124, 124, 126),
        (132, 132, 134),
        (140, 140, 142),
        (106, 106, 109),
    ]
    row_bias = [rnd.uniform(0.95, 1.05) for _ in range(16)]
    for y in range(16):
        streak = rnd.choice([-1, 0, 1])
        for x in range(16):
            idx = (x // 3 + y * 2 + streak) % len(palette)
            base = palette[idx]
            jitter = rnd.uniform(0.93, 1.06) * row_bias[y]
            if (x + y * 5) % 11 == 0:
                jitter *= 0.90
            elif (x * 3 + y) % 13 == 0:
                jitter *= 1.07
            px[x, y] = shade(base, jitter)
    return img


def draw_deepslate_base(seed):
    rnd = random.Random(seed)
    img = Image.new("RGB", (16, 16))
    px = img.load()
    palette = [
        (60, 62, 70),
        (70, 72, 81),
        (80, 82, 92),
        (52, 54, 62),
        (88, 91, 102),
    ]
    for y in range(16):
        band = 0.91 if y % 4 == 0 else (1.07 if y % 4 == 2 else 1.0)
        offset = (y // 2) * 3
        for x in range(16):
            base = palette[(x // 2 + offset) % len(palette)]
            jitter = rnd.uniform(0.94, 1.06) * band
            if (x + offset) % 7 == 0 and y % 2 == 0:
                jitter *= 0.86
            px[x, y] = shade(base, jitter)
    return img


# Distinct 16x16 ore vein masks: 0=rock, 1=shadow/rim, 2=midtone, 3=bright, 4=specular
ORE_MASKS = {
    # Compacted plasteel: crisp geometric high-tech composite plates/striations
    "plasteel": [
        "0000000000000000",
        "0004332100000000",
        "0043322100000000",
        "0032211000004320",
        "0001100000043221",
        "0000000000032211",
        "0000043321001100",
        "0000433221000000",
        "0000322211000000",
        "0000011100000432",
        "0432100000004321",
        "0322100000003211",
        "0011000433210000",
        "0000004332210000",
        "0000000221100000",
        "0000000000000000",
    ],
    # Silver ore: clustered bright metallic nuggets
    "silver": [
        "0000000000000000",
        "0000000004320000",
        "0043200043221000",
        "0432210002110000",
        "0021100000000000",
        "0000000432000000",
        "0000004322100043",
        "0000003221000432",
        "0043200110000021",
        "0432210000000000",
        "0022100004320000",
        "0001000043221000",
        "0000000032210000",
        "0004320001100000",
        "0003210000000000",
        "0000000000000000",
    ],
    # Compacted steel: heavy industrial layered iron-steel seams
    "steel": [
        "0000000000000000",
        "0004321000000000",
        "0043222100004320",
        "0032221100043221",
        "0001110000032211",
        "0000000000001100",
        "0000432210000000",
        "0004322221000000",
        "0003222111000000",
        "0000111000043210",
        "0043210000432221",
        "0432221000322110",
        "0322110000011000",
        "0011000043210000",
        "0000000032210000",
        "0000000001100000",
    ],
    # Uranium ore: jagged glowing crystal veins
    "uranium": [
        "0000000000000000",
        "0000014310000000",
        "0000134210000000",
        "0000122100001310",
        "0013210000014321",
        "0143210000012210",
        "0122100000001100",
        "0011000143100000",
        "0000001343210000",
        "0000001232100000",
        "0001310111000141",
        "0014321000001342",
        "0012210000001221",
        "0001100013210110",
        "0000000143210000",
        "0000000011100000",
    ],
    # Jade ore: faceted lush gemstone seams
    "jade": [
        "0000000000000000",
        "0000432000000000",
        "0004332100000000",
        "0003322100043200",
        "0000221000433210",
        "0000010000322100",
        "0000000000011000",
        "0043200043200000",
        "0433210433210000",
        "0322100322100000",
        "0011000011000432",
        "0000000000004332",
        "0000432000003221",
        "0004332100000110",
        "0000221000000000",
        "0000000000000000",
    ],
}

# Color palettes: (rim/shadow, midtone, bright, specular)
ORE_PALETTES = {
    "plasteel": ((52, 76, 88), (118, 166, 184), (176, 224, 236), (228, 250, 255)),
    "silver": ((96, 104, 114), (168, 178, 190), (218, 226, 236), (246, 250, 255)),
    "steel": ((56, 60, 68), (104, 112, 122), (148, 158, 168), (192, 200, 208)),
    "uranium": ((34, 46, 30), (88, 152, 46), (148, 224, 62), (212, 252, 118)),
    "jade": ((22, 68, 48), (46, 144, 96), (94, 206, 144), (174, 244, 198)),
}


def draw_ore_block(material, is_deepslate, seed):
    base = draw_deepslate_base(seed) if is_deepslate else draw_stone_base(seed)
    px = base.load()
    mask = ORE_MASKS[material]
    c1, c2, c3, c4 = ORE_PALETTES[material]
    rnd = random.Random(seed + 77)
    colors = {1: c1, 2: c2, 3: c3, 4: c4}
    # Subtle dark rock recess immediately below/right of ore clusters for depth.
    for y in range(16):
        for x in range(16):
            v = int(mask[y][x])
            if v == 0:
                if (y > 0 and int(mask[y - 1][x]) >= 2) or (x > 0 and int(mask[y][x - 1]) >= 2):
                    px[x, y] = shade(px[x, y], 0.80)
            else:
                col = colors[v]
                if is_deepslate and v == 1:
                    col = shade(col, 0.86)
                px[x, y] = shade(col, rnd.uniform(0.95, 1.05))
    return base


# ---------------------------------------------------------------------------
# 16x16 RGBA Material Item Textures (original pixel art, distinct silhouettes)
# ---------------------------------------------------------------------------

def render_item_pattern(rows, cmap):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch != ".":
                rgb = cmap[ch]
                px[x, y] = (rgb[0], rgb[1], rgb[2], 255)
    return img


ITEM_SPRITES = {
    # Plasteel: sleek beveled futuristic alloy bar with bright cyan-silver sheen
    "plasteel": (
        [
            "................",
            "................",
            "........oooo....",
            "......ooHBBoo...",
            ".....oHHBBMMoo..",
            "....oHBBMMMSMo..",
            "...oHBBMMMSSMo..",
            "..oHBBMMMSSSMo..",
            "..oBMMMSSSDDSo..",
            "..oMMSSSDDDSo...",
            "..oMSSSDDDSo....",
            "..ooSDDDSoo.....",
            "...ooSSoo.......",
            ".....oo.........",
            "................",
            "................",
        ],
        {
            "o": (28, 46, 56),
            "D": (64, 102, 118),
            "S": (96, 146, 164),
            "M": (138, 192, 208),
            "B": (186, 232, 242),
            "H": (236, 252, 255),
        },
    ),
    # Silver: gleaming stacked silver coins / bullion cluster
    "silver": (
        [
            "................",
            "................",
            ".....oooooo.....",
            "...ooHHBBBBoo...",
            "..oHHBBBBMMMo...",
            "..oHBBMMMMSSo...",
            "..ooMMMMSSSoo...",
            "..oHooSSSooBo...",
            "..oHBooooBMMo...",
            "..oBBMMMMSSSo...",
            "..ooMMMMSSSoo...",
            "..oBBMMSSSSSo...",
            "...ooSSSSSoo....",
            ".....oooooo.....",
            "................",
            "................",
        ],
        {
            "o": (52, 58, 66),
            "S": (122, 132, 144),
            "M": (172, 182, 194),
            "B": (216, 224, 234),
            "H": (248, 252, 255),
        },
    ),
    # Steel: heavy industrial beveled steel bar/plate
    "steel": (
        [
            "................",
            "................",
            "................",
            ".....ooooooo....",
            "...ooHHBBBBBoo..",
            "..oHHBBMMMMMBo..",
            "..oHBBMMMSSSMo..",
            "..oBBMMSSSSSDoo.",
            "..oBMMSSSDDDSo..",
            "..oMMSSDDDDDSo..",
            "..ooSSDDDDDSoo..",
            "...ooDDDDDDoo...",
            "....oooooooo....",
            "................",
            "................",
            "................",
        ],
        {
            "o": (34, 38, 44),
            "D": (72, 78, 86),
            "S": (102, 110, 120),
            "M": (138, 148, 158),
            "B": (176, 184, 194),
            "H": (214, 222, 230),
        },
    ),
    # Uranium: heavy dark metallic fuel-pellet cluster with glowing green core
    "uranium": (
        [
            "................",
            "................",
            "......oooo......",
            "....ooDDDDoo....",
            "...oDDGGGSDDo...",
            "..oDDGHHHGSDDo..",
            "..oDGHHHHGGDDo..",
            "..oDDGGGGGGDDo..",
            "..oSDDGGGGDDS...",
            "..oSSDDDDDDSSo..",
            "..oSSDGHHGDSSo..",
            "...oSDGGGGDSo...",
            "...ooDDDDDSoo...",
            ".....oooooo.....",
            "................",
            "................",
        ],
        {
            "o": (22, 30, 22),
            "D": (48, 60, 48),
            "S": (72, 86, 70),
            "G": (108, 196, 48),
            "H": (196, 252, 92),
        },
    ),
    # Jade: faceted translucent emerald-jade gemstone
    "jade": (
        [
            "................",
            "................",
            "......oooo......",
            ".....oHBBBo.....",
            "....oHHBBBMo....",
            "...oHBBMMMMMo...",
            "..oHBBMMMSSSMo..",
            "..oBBMMMSSSDSo..",
            "..oBMMMSSSDDSo..",
            "...oMMSSSDDSo...",
            "...oMSSSDDDSo...",
            "....oSSDDDSo....",
            ".....oDDDSo.....",
            "......oooo......",
            "................",
            "................",
        ],
        {
            "o": (16, 48, 34),
            "D": (28, 96, 64),
            "S": (48, 146, 98),
            "M": (76, 186, 128),
            "B": (126, 224, 166),
            "H": (198, 252, 218),
        },
    ),
}


def generate_data_and_assets():
    stone_imgs = []
    deep_imgs = []
    item_imgs = []

    pickaxe_blocks = []
    tier_buckets = {
        "needs_stone_tool": [],
        "needs_iron_tool": [],
        "needs_diamond_tool": [],
    }
    creative_entries = []

    for idx, ore in enumerate(ORES):
        mat = ore["material"]
        stone = ore["stone"]
        deep = ore["deepslate"]
        feat = ore["feature"]

        # 1. Sunrise block definitions (stone + deepslate)
        for name, hardness, sounds in [
            (stone, ore["hardness_stone"], "minecraft:stone"),
            (deep, ore["hardness_deep"], "minecraft:deepslate"),
        ]:
            put_json(
                f"data/{NS}/sunrise/block/{name}.json",
                {
                    "template": "minecraft:stone",
                    "properties": {
                        "hardness": hardness,
                        "explosion_resistance": ore["resistance"],
                        "sounds": sounds,
                        "requires_tool": True,
                        "ignited_by_lava": False,
                    },
                },
            )
            # Loot table: exact 40 drops, no Fortune bonus
            put_json(
                f"data/{NS}/loot_table/blocks/{name}.json",
                {
                    "type": "minecraft:block",
                    "pools": [
                        {
                            "rolls": 1,
                            "entries": [
                                {
                                    "type": "minecraft:item",
                                    "name": f"{NS}:{mat}",
                                    "functions": [
                                        {
                                            "function": "minecraft:set_count",
                                            "count": 40,
                                        }
                                    ],
                                }
                            ],
                            "conditions": [
                                {
                                    "condition": "minecraft:survives_explosion",
                                }
                            ],
                        }
                    ],
                    "random_sequence": f"{NS}:blocks/{name}",
                },
            )
            # Blockstate, block model, block item def
            put_json(
                f"assets/{NS}/blockstates/{name}.json",
                {"variants": {"": {"model": f"{NS}:block/{name}"}}},
            )
            put_json(
                f"assets/{NS}/models/block/{name}.json",
                {"parent": "minecraft:block/cube_all", "textures": {"all": f"{NS}:block/{name}"}},
            )
            put_json(
                f"assets/{NS}/items/{name}.json",
                {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}},
            )
            full_id = f"{NS}:{name}"
            pickaxe_blocks.append(full_id)
            tier_buckets[ore["tier"]].append(full_id)
            creative_entries.append(full_id)

        # 2. Sunrise material item definition (vanilla max stack 64; #230 handles overrides)
        put_json(
            f"data/{NS}/sunrise/item/{mat}.json",
            {"template": "minecraft:paper", "max_stack_size": 64},
        )
        put_json(
            f"assets/{NS}/items/{mat}.json",
            {"model": {"type": "minecraft:model", "model": f"{NS}:item/{mat}"}},
        )
        put_json(
            f"assets/{NS}/models/item/{mat}.json",
            {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{mat}"}},
        )
        creative_entries.append(f"{NS}:{mat}")

        # 3. Data-driven worldgen configured feature & placed feature
        put_json(
            f"data/{NS}/worldgen/feature/{feat}.json",
            {
                "type": "minecraft:ore",
                "size": ore["vein_size"],
                "discard_chance_on_air_exposure": 0.0,
                "targets": [
                    {
                        "target": {
                            "predicate_type": "minecraft:tag_match",
                            "tag": "minecraft:stone_ore_replaceables",
                        },
                        "state": f"{NS}:{stone}",
                    },
                    {
                        "target": {
                            "predicate_type": "minecraft:tag_match",
                            "tag": "minecraft:deepslate_ore_replaceables",
                        },
                        "state": f"{NS}:{deep}",
                    },
                ],
            },
        )
        height_spec = {
            "type": f"minecraft:{ore['dist']}",
            "min_inclusive": {"absolute": ore["min_y"]},
            "max_inclusive": {"absolute": ore["max_y"]},
        }
        put_json(
            f"data/{NS}/worldgen/placed_feature/{feat}.json",
            {
                "feature": f"{NS}:{feat}",
                "placement": [
                    {"type": "minecraft:count", "count": ore["veins_per_chunk"]},
                    {"type": "minecraft:in_square"},
                    {"type": "minecraft:height_range", "height": height_spec},
                    {"type": "minecraft:biome"},
                ],
            },
        )

        # 4. Textures
        s_img = draw_ore_block(mat, False, 2320 + idx * 17)
        d_img = draw_ore_block(mat, True, 2320 + idx * 17 + 5)
        rows, cmap = ITEM_SPRITES[mat]
        i_img = render_item_pattern(rows, cmap)

        save_tex("block", stone, s_img)
        save_tex("block", deep, d_img)
        save_tex("item", mat, i_img)
        stone_imgs.append((ore["label"], s_img))
        deep_imgs.append((f"Deep {ore['label']}", d_img))
        item_imgs.append((mat.capitalize(), i_img))

    # 5. Tool tier tags (new files)
    for tag_name, values in tier_buckets.items():
        put_json(
            f"data/minecraft/tags/block/{tag_name}.json",
            {"replace": False, "values": values},
        )

    # 6. Append to pickaxe.json preserving existing entries and line endings
    pickaxe_path = os.path.join(ROOT, "data/minecraft/tags/block/mineable/pickaxe.json")
    with open(pickaxe_path, "rb") as f:
        raw = f.read()
    nl = "\r\n" if b"\r\n" in raw else "\n"
    pdata = json.loads(raw.decode("utf-8"))
    for b in pickaxe_blocks:
        if b not in pdata["values"]:
            pdata["values"].append(b)
    with open(pickaxe_path, "w", encoding="utf-8", newline=nl) as f:
        f.write(json.dumps(pdata, indent=2) + "\n")

    # 7. Append to creative_tab/main.json preserving existing entries and line endings
    tab_path = os.path.join(ROOT, f"data/{NS}/sunrise/creative_tab/main.json")
    with open(tab_path, "rb") as f:
        raw = f.read()
    nl = "\r\n" if b"\r\n" in raw else "\n"
    tdata = json.loads(raw.decode("utf-8"))
    for entry in creative_entries:
        if entry not in tdata["items"]:
            tdata["items"].append(entry)
    with open(tab_path, "w", encoding="utf-8", newline=nl) as f:
        f.write(json.dumps(tdata, indent=2) + "\n")

    # 8. Append lang keys to en_us.json and de_de.json without re-serialising existing lines
    lang_additions = {
        "en_us.json": [
            ("block.foundry_settlements.compacted_plasteel", "Compacted Plasteel"),
            ("block.foundry_settlements.deepslate_compacted_plasteel", "Deepslate Compacted Plasteel"),
            ("block.foundry_settlements.silver_ore", "Silver Ore"),
            ("block.foundry_settlements.deepslate_silver_ore", "Deepslate Silver Ore"),
            ("block.foundry_settlements.compacted_steel", "Compacted Steel"),
            ("block.foundry_settlements.deepslate_compacted_steel", "Deepslate Compacted Steel"),
            ("block.foundry_settlements.uranium_ore", "Uranium Ore"),
            ("block.foundry_settlements.deepslate_uranium_ore", "Deepslate Uranium Ore"),
            ("block.foundry_settlements.jade_ore", "Jade Ore"),
            ("block.foundry_settlements.deepslate_jade_ore", "Deepslate Jade Ore"),
            ("item.foundry_settlements.plasteel", "Plasteel"),
            ("item.foundry_settlements.silver", "Silver"),
            ("item.foundry_settlements.steel", "Steel"),
            ("item.foundry_settlements.uranium", "Uranium"),
            ("item.foundry_settlements.jade", "Jade"),
        ],
        "de_de.json": [
            ("block.foundry_settlements.compacted_plasteel", "Verdichteter Plaststahl"),
            ("block.foundry_settlements.deepslate_compacted_plasteel", "Tiefenschiefer-Verdichteter Plaststahl"),
            ("block.foundry_settlements.silver_ore", "Silbererz"),
            ("block.foundry_settlements.deepslate_silver_ore", "Tiefenschiefer-Silbererz"),
            ("block.foundry_settlements.compacted_steel", "Verdichteter Stahl"),
            ("block.foundry_settlements.deepslate_compacted_steel", "Tiefenschiefer-Verdichteter Stahl"),
            ("block.foundry_settlements.uranium_ore", "Uranerz"),
            ("block.foundry_settlements.deepslate_uranium_ore", "Tiefenschiefer-Uranerz"),
            ("block.foundry_settlements.jade_ore", "Jadeerz"),
            ("block.foundry_settlements.deepslate_jade_ore", "Tiefenschiefer-Jadeerz"),
            ("item.foundry_settlements.plasteel", "Plaststahl"),
            ("item.foundry_settlements.silver", "Silber"),
            ("item.foundry_settlements.steel", "Stahl"),
            ("item.foundry_settlements.uranium", "Uran"),
            ("item.foundry_settlements.jade", "Jadestein"),
        ],
    }
    for fname, entries in lang_additions.items():
        lpath = os.path.join(ROOT, "assets", NS, "lang", fname)
        with open(lpath, "rb") as f:
            raw = f.read()
        nl = b"\r\n" if b"\r\n" in raw else b"\n"
        existing = json.loads(raw.decode("utf-8"))
        missing = [(k, v) for k, v in entries if k not in existing]
        if missing:
            idx = raw.rfind(b"}")
            before = raw[:idx].rstrip()
            added = [f'  "{k}": "{v}"'.encode("utf-8") for k, v in missing]
            trail = nl if raw.endswith(nl) else b""
            out = before + b"," + nl + (b"," + nl).join(added) + nl + b"}" + trail
            with open(lpath, "wb") as f:
                f.write(out)

    # 9. Contact sheet (docs/art/ores-232.png)
    scale = 6
    tile = 16 * scale  # 96px
    pad = 22
    label_h = 20
    header_h = 36
    cols = len(ORES)
    rows_n = 3
    w = pad + cols * (tile + pad)
    h = header_h + pad + rows_n * (tile + label_h + pad)
    sheet = Image.new("RGB", (w, h), (26, 28, 34))
    draw = ImageDraw.Draw(sheet)
    draw.text((pad, 12), "Foundry Settlements #232 - Ore Blocks (Stone & Deepslate) & Material Items (16x16 @ 6x)", fill=(230, 234, 242))

    row_groups = [
        ("Stone Ores", stone_imgs),
        ("Deepslate Ores", deep_imgs),
        ("Material Items", item_imgs),
    ]
    for r, (_, group) in enumerate(row_groups):
        y0 = header_h + pad + r * (tile + label_h + pad)
        for c, (lbl, im) in enumerate(group):
            x0 = pad + c * (tile + pad)
            # Subtle dark slot background for transparent items
            draw.rectangle([x0 - 3, y0 - 3, x0 + tile + 2, y0 + tile + 2], fill=(42, 46, 54), outline=(74, 80, 92))
            up = im.resize((tile, tile), Image.NEAREST)
            if up.mode == "RGBA":
                sheet.paste(up, (x0, y0), up)
            else:
                sheet.paste(up, (x0, y0))
            draw.text((x0, y0 + tile + 5), lbl, fill=(210, 214, 224))

    sheet_path = os.path.join(ROOT, "docs", "art", "ores-232.png")
    os.makedirs(os.path.dirname(sheet_path), exist_ok=True)
    sheet.save(sheet_path)
    print("Generated ores, items, worldgen, tags, textures, and contact sheet:", sheet_path)


if __name__ == "__main__":
    generate_data_and_assets()
