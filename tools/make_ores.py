"""Data-driven generator for #232 Foundry ores.

Reads every ore row from `data/<ns>/foundry_ores/*.json` (no hardcoded ore list) and generates:
- Sunrise block & item definitions (`hardness` derived from `hit_points`)
- Loot tables (exact `yield`, no Fortune)
- Worldgen configured & placed features
- Minecraft pickaxe & tool-tier block tags
- Creative tab entries
- Blockstates, block models, item definitions, item models
- 16x16 vanilla-style textures from each row's `texture.pattern`, `texture.item_shape`, and `texture.palette`
- en_us & de_de lang keys
- Contact sheet at `docs/art/ores-232.png`
"""
import glob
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


def short_id(full_id):
    return full_id.split(":", 1)[1] if ":" in full_id else full_id


def ns_of(full_id):
    return full_id.split(":", 1)[0] if ":" in full_id else NS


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


def save_tex(ns, kind, name, img):
    path = os.path.join(ROOT, "assets", ns, "textures", kind, f"{name}.png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path)


# ---------------------------------------------------------------------------
# Generic stone & deepslate rock bases + reusable ore patterns & item shapes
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


# Reusable vein pattern templates keyed by `texture.pattern` (0=rock, 1..4=palette[0..3])
ORE_PATTERNS = {
    "plates": [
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
    "nuggets": [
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
    "seams": [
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
    "crystals": [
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
    "gems": [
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

# Reusable 16x16 item shape templates keyed by `texture.item_shape` (o=outline, D/S/M/B/H=palette ramp)
ITEM_SHAPES = {
    "bar_diag": [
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
    "coins": [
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
    "plate": [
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
    "core": [
        "................",
        "................",
        "......oooo......",
        "....ooDDDDoo....",
        "...oDDMMMSDDo...",
        "..oDDMBBBMSDDo..",
        "..oDMBHHHMMDDo..",
        "..oDDMMMMMMDDo..",
        "..oSDDMMMMDDS...",
        "..oSSDDDDDDSSo..",
        "..oSSDMHHMDSSo..",
        "...oSDMMMMDSo...",
        "...ooDDDDDSoo...",
        ".....oooooo.....",
        "................",
        "................",
    ],
    "gem": [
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
}


def draw_ore_block(pattern, palette, is_deepslate, seed):
    base = draw_deepslate_base(seed) if is_deepslate else draw_stone_base(seed)
    px = base.load()
    mask = ORE_PATTERNS.get(pattern, ORE_PATTERNS["seams"])
    colors = {i + 1: tuple(palette[i]) for i in range(4)}
    rnd = random.Random(seed + 77)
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


def draw_item_from_palette(shape_name, palette):
    rows = ITEM_SHAPES.get(shape_name, ITEM_SHAPES["plate"])
    c0, c1, c2, c3 = [tuple(c) for c in palette]
    cmap = {
        "o": shade(c0, 0.58),
        "D": c0,
        "S": shade(c1, 0.84),
        "M": c1,
        "B": c2,
        "H": c3,
    }
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch != ".":
                rgb = cmap[ch]
                px[x, y] = (rgb[0], rgb[1], rgb[2], 255)
    return img


def load_ore_rows():
    pattern = os.path.join(ROOT, "data", "*", "foundry_ores", "*.json")
    rows = []
    for path in sorted(glob.glob(pattern)):
        with open(path, "r", encoding="utf-8") as f:
            rows.append(json.load(f))
    return rows


def hardness_of(hp, is_deepslate):
    base = (hp / 1500.0) * 3.0
    return round(base * 1.5 if is_deepslate else base, 1)


def generate_data_and_assets():
    rows = load_ore_rows()
    put_json(f"data/{NS}/foundry_ores_bundle.json", rows)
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
    lang_additions = {"en_us.json": [], "de_de.json": []}

    tier_to_tag = {
        "stone": "needs_stone_tool",
        "iron": "needs_iron_tool",
        "diamond": "needs_diamond_tool",
        "netherite": "needs_diamond_tool",
    }

    for idx, row in enumerate(rows):
        block_ns = ns_of(row["id"])
        stone = short_id(row["id"])
        deep = short_id(row["deepslate_id"]) if row.get("deepslate_id") else None
        mat_ns = ns_of(row["drop_item"])
        mat = short_id(row["drop_item"])
        hp = row["hit_points"]
        drop_yield = row["yield"]
        res = row.get("explosion_resistance", 3.0)
        tier_tag = tier_to_tag.get(row["min_tool_tier"])
        tex = row.get("texture", {})
        pat = tex.get("pattern", "seams")
        shape = tex.get("item_shape", "plate")
        pal = tex.get("palette", [[60, 60, 60], [110, 110, 110], [160, 160, 160], [210, 210, 210]])

        variants = [(stone, False, "minecraft:stone")]
        if deep:
            variants.append((deep, True, "minecraft:deepslate"))

        for name, is_deep, sounds in variants:
            put_json(
                f"data/{block_ns}/sunrise/block/{name}.json",
                {
                    "template": "minecraft:stone",
                    "properties": {
                        "hardness": hardness_of(hp, is_deep),
                        "explosion_resistance": res,
                        "sounds": sounds,
                        "requires_tool": True,
                        "ignited_by_lava": False,
                    },
                },
            )
            put_json(
                f"data/{block_ns}/loot_table/blocks/{name}.json",
                {
                    "type": "minecraft:block",
                    "pools": [
                        {
                            "rolls": 1,
                            "entries": [
                                {
                                    "type": "minecraft:item",
                                    "name": row["drop_item"],
                                    "functions": [
                                        {
                                            "function": "minecraft:set_count",
                                            "count": drop_yield,
                                        }
                                    ],
                                }
                            ],
                            "conditions": [{"condition": "minecraft:survives_explosion"}],
                        }
                    ],
                    "random_sequence": f"{block_ns}:blocks/{name}",
                },
            )
            put_json(
                f"assets/{block_ns}/blockstates/{name}.json",
                {"variants": {"": {"model": f"{block_ns}:block/{name}"}}},
            )
            put_json(
                f"assets/{block_ns}/models/block/{name}.json",
                {"parent": "minecraft:block/cube_all", "textures": {"all": f"{block_ns}:block/{name}"}},
            )
            put_json(
                f"assets/{block_ns}/items/{name}.json",
                {"model": {"type": "minecraft:model", "model": f"{block_ns}:block/{name}"}},
            )
            full_id = f"{block_ns}:{name}"
            pickaxe_blocks.append(full_id)
            if tier_tag:
                tier_buckets[tier_tag].append(full_id)
            creative_entries.append(full_id)

        put_json(
            f"data/{mat_ns}/sunrise/item/{mat}.json",
            {"template": "minecraft:paper", "max_stack_size": 64},
        )
        put_json(
            f"assets/{mat_ns}/items/{mat}.json",
            {"model": {"type": "minecraft:model", "model": f"{mat_ns}:item/{mat}"}},
        )
        put_json(
            f"assets/{mat_ns}/models/item/{mat}.json",
            {"parent": "minecraft:item/generated", "textures": {"layer0": f"{mat_ns}:item/{mat}"}},
        )
        creative_entries.append(row["drop_item"])

        wg = row.get("worldgen")
        if wg:
            feat_ns = ns_of(wg["feature"])
            feat = short_id(wg["feature"])
            targets = [
                {
                    "target": {"predicate_type": "minecraft:tag_match", "tag": "minecraft:stone_ore_replaceables"},
                    "state": row["id"],
                }
            ]
            if row.get("deepslate_id"):
                targets.append(
                    {
                        "target": {"predicate_type": "minecraft:tag_match", "tag": "minecraft:deepslate_ore_replaceables"},
                        "state": row["deepslate_id"],
                    }
                )
            put_json(
                f"data/{feat_ns}/worldgen/feature/{feat}.json",
                {
                    "type": "minecraft:ore",
                    "size": wg["vein_size"],
                    "discard_chance_on_air_exposure": 0.0,
                    "targets": targets,
                },
            )
            put_json(
                f"data/{feat_ns}/worldgen/placed_feature/{feat}.json",
                {
                    "feature": wg["feature"],
                    "placement": [
                        {"type": "minecraft:count", "count": wg["veins_per_chunk"]},
                        {"type": "minecraft:in_square"},
                        {
                            "type": "minecraft:height_range",
                            "height": {
                                "type": f"minecraft:{wg.get('distribution', 'trapezoid')}",
                                "min_inclusive": {"absolute": wg["min_y"]},
                                "max_inclusive": {"absolute": wg["max_y"]},
                            },
                        },
                        {"type": "minecraft:biome"},
                    ],
                },
            )

        s_img = draw_ore_block(pat, pal, False, 2320 + idx * 17)
        save_tex(block_ns, "block", stone, s_img)
        lbl = row.get("lang", {}).get("en_us", {}).get("item", mat.capitalize())
        stone_imgs.append((lbl, s_img))

        if deep:
            d_img = draw_ore_block(pat, pal, True, 2320 + idx * 17 + 5)
            save_tex(block_ns, "block", deep, d_img)
            deep_imgs.append((f"Deep {lbl}", d_img))

        i_img = draw_item_from_palette(shape, pal)
        save_tex(mat_ns, "item", mat, i_img)
        item_imgs.append((lbl, i_img))

        for loc_key, fname in [("en_us", "en_us.json"), ("de_de", "de_de.json")]:
            loc = row.get("lang", {}).get(loc_key, {})
            if "block" in loc:
                lang_additions[fname].append((f"block.{block_ns}.{stone}", loc["block"]))
            if deep and "deepslate" in loc:
                lang_additions[fname].append((f"block.{block_ns}.{deep}", loc["deepslate"]))
            if "item" in loc:
                lang_additions[fname].append((f"item.{mat_ns}.{mat}", loc["item"]))

    for tag_name, values in tier_buckets.items():
        if values:
            put_json(f"data/minecraft/tags/block/{tag_name}.json", {"replace": False, "values": values})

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

    # Contact sheet
    scale = 6
    tile = 16 * scale
    pad = 22
    label_h = 20
    header_h = 36
    cols = len(rows)
    w = pad + cols * (tile + pad)
    h = header_h + pad + 3 * (tile + label_h + pad)
    sheet = Image.new("RGB", (w, h), (26, 28, 34))
    draw = ImageDraw.Draw(sheet)
    draw.text((pad, 12), "Foundry Settlements #232 - Data-Driven Ores & Material Items (16x16 @ 6x)", fill=(230, 234, 242))

    for r, group in enumerate([stone_imgs, deep_imgs, item_imgs]):
        y0 = header_h + pad + r * (tile + label_h + pad)
        for c, (lbl, im) in enumerate(group):
            x0 = pad + c * (tile + pad)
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
    print(f"Generated {len(rows)} data-driven ores and contact sheet:", sheet_path)


if __name__ == "__main__":
    generate_data_and_assets()
