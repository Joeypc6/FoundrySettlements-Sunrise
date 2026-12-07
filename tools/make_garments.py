"""Draws the garment item icons (AP1-AP3) and writes their item files.

24 items `foundry_settlements:<material>_<kind>` (cloth, wool, leather x thermals, shirt, trousers,
jacket, duster, parka, hat, cap): a 16x16 icon each, drawn from a small silhouette per kind in the
material's colours (no generated art), the item model and item definition, the `sunrise/item`
data (paper-based, stack 16, no armour slot: garments are worn by colonists, not by the player),
English and German names, and the creative tab entries. Re-running rewrites the same files and adds
only the lang and tab lines that are missing.

Run: python -I tools/make_garments.py
"""

import json
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "assets", "foundry_settlements")
DATA = os.path.join(ROOT, "data", "foundry_settlements")

MATERIALS = {
    # id: (base colour, English, German)
    "cloth": ((206, 196, 166), "Cloth", "Stoff"),
    "wool": ((226, 224, 214), "Wool", "Woll"),
    "leather": ((148, 96, 56), "Leather", "Leder"),
}
KINDS = {
    # id: (English, German, ascii silhouette; # fill, + trim)
    "thermals": ("Thermals", "Thermounterwäsche", [
        "................",
        "...####..####...",
        "..##########.##.",
        ".###.######.###.",
        ".###.######.###.",
        ".###.######.###.",
        "..##.######.##..",
        "..##.######.##..",
        "..##..####..##..",
        "......#..#......",
        "......#..#......",
        "......#..#......",
        "......#..#......",
        "......#..#......",
        "................",
        "................",
    ]),
    "shirt": ("Shirt", "Hemd", [
        "................",
        "................",
        "..###..##..###..",
        ".#####.##.#####.",
        ".##############.",
        ".##############.",
        "..####++++####..",
        "..##.######.##..",
        "....########....",
        "....########....",
        "....########....",
        "....########....",
        "....########....",
        "................",
        "................",
        "................",
    ]),
    "trousers": ("Trousers", "Hose", [
        "................",
        "................",
        "....########....",
        "....########....",
        "....++++++++....",
        "....########....",
        "....###..###....",
        "....###..###....",
        "....###..###....",
        "....###..###....",
        "....###..###....",
        "....###..###....",
        "....###..###....",
        "....+++..+++....",
        "................",
        "................",
    ]),
    "jacket": ("Jacket", "Jacke", [
        "................",
        "...##.####.##...",
        "..###.####.###..",
        ".####.+##+.####.",
        ".####.+##+.####.",
        ".####.+##+.####.",
        ".####.+##+.####.",
        ".###..+##+..###.",
        ".###..+##+..###.",
        ".+++..+##+..+++.",
        ".....######.....",
        ".....######.....",
        "................",
        "................",
        "................",
        "................",
    ]),
    "duster": ("Duster", "Staubmantel", [
        "................",
        "...##.####.##...",
        "..###.####.###..",
        ".####.+##+.####.",
        ".####.+##+.####.",
        ".####.+##+.####.",
        ".###..+##+..###.",
        ".###..+##+..###.",
        ".###.######.###.",
        ".+++.######.+++.",
        "....########....",
        "....##++++##....",
        "....########....",
        "....########....",
        "....+++++++++...",
        "................",
    ]),
    "parka": ("Parka", "Parka", [
        "................",
        "....########....",
        "...##++++++##...",
        "..###+####+###..",
        ".####+####+####.",
        ".####+####+####.",
        ".####+####+####.",
        ".###.+####+.###.",
        ".###.+####+.###.",
        ".###.######.###.",
        ".+++.######.+++.",
        "....########....",
        "....########....",
        "....+++++++++...",
        "................",
        "................",
    ]),
    "hat": ("Hat", "Hut", [
        "................",
        "................",
        "................",
        "......####......",
        ".....######.....",
        ".....######.....",
        ".....++++++.....",
        "..############..",
        ".##############.",
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
    ]),
    "cap": ("Cap", "Mütze", [
        "................",
        "................",
        "................",
        "................",
        ".....######.....",
        "....########....",
        "...##########...",
        "...##########...",
        "...++++++++++###",
        "..............##",
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
    ]),
}


def shade(c, k):
    return tuple(max(0, min(255, int(v * k))) for v in c) + (255,)


def icon(base, art):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    fill, trim, edge = shade(base, 1.0), shade(base, 0.78), shade(base, 0.55)
    for y, row in enumerate(art):
        for x, ch in enumerate(row):
            if ch in "#+":
                px[x, y] = fill if ch == "#" else trim
    # A darker outline around the silhouette, and a light top-left edge.
    mask = [[px[x, y][3] > 0 for x in range(16)] for y in range(16)]
    for y in range(16):
        for x in range(16):
            if not mask[y][x]:
                continue
            outside = [(x + dx, y + dy) for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))]
            if any(not (0 <= a < 16 and 0 <= b < 16) or not mask[b][a] for a, b in outside):
                px[x, y] = edge
            elif (x > 0 and not mask[y][x - 1]) or (y > 0 and not mask[y - 1][x]):
                px[x, y] = shade(base, 1.12)
    return img


def write_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf8", newline="\n") as f:
        json.dump(data, f, indent=2, ensure_ascii=False)
        f.write("\n")


def add_lines(path, lines):
    """Appends missing `"key": "value"` lines at the end of a lang file (a JSON object)."""
    with open(path, encoding="utf8") as f:
        text = f.read()
    have = json.loads(text)
    missing = {k: v for k, v in lines.items() if k not in have}
    if not missing:
        return
    body = text.rstrip()
    assert body.endswith("}")
    body = body[:-1].rstrip()
    extra = ",\n".join(f"  {json.dumps(k, ensure_ascii=False)}: {json.dumps(v, ensure_ascii=False)}" for k, v in missing.items())
    with open(path, "w", encoding="utf8", newline="\n") as f:
        f.write(body + ",\n" + extra + "\n}\n")


# Screen, status and command lines the garment wiring uses.
EXTRA_EN = {
    "status.foundry_settlements.dressing": "Changing clothes",
    "screen.foundry_settlements.click_next": "Click: next",
    "screen.foundry_settlements.garment_state": "Condition %s%%, %s",
    "screen.foundry_settlements.garment_worn_out": "Worn out",
    "screen.foundry_settlements.garment_tainted": "Tainted: worn by someone who died",
    "message.foundry_settlements.outfit_help": "Outfits: anything, worker or soldier.",
    "message.foundry_settlements.outfit_set": "%s wears %s clothes now.",
}
EXTRA_DE = {
    "status.foundry_settlements.dressing": "Zieht sich um",
    "screen.foundry_settlements.click_next": "Klick: weiter",
    "screen.foundry_settlements.garment_state": "Zustand %s%%, %s",
    "screen.foundry_settlements.garment_worn_out": "Abgetragen",
    "screen.foundry_settlements.garment_tainted": "Befleckt: von einem Toten getragen",
    "message.foundry_settlements.outfit_help": "Kleidung: anything, worker oder soldier.",
    "message.foundry_settlements.outfit_set": "%s trägt jetzt %s-Kleidung.",
}


# ---------------------------------------------------------------- player recipes (AP-player-recipes)
# Shaped crafting-table recipes for the 24 garments. Material count per kind equals the Tailor's
# wool/leather count (and cloth string / 4); cloth uses `cloth_bolt` (3 string in a row).
# Markers S/F/P only make the one-piece kinds distinguishable from vanilla recipes.
PATTERNS = {
    "thermals": (["M", "M", "M"], {}),
    "shirt": (["M", "M"], {}),
    "trousers": (["M", "S"], {"S": "minecraft:string"}),
    "jacket": (["MMM"], {}),
    "duster": (["MM", "MM"], {}),
    "parka": (["MM", "M ", "M "], {}),
    "hat": (["F", "M"], {"F": "minecraft:feather"}),
    "cap": (["P", "M"], {"P": "minecraft:paper"}),
}
MATERIAL_ITEM = {"cloth": "foundry_settlements:cloth_bolt", "wool": "minecraft:white_wool", "leather": "minecraft:leather"}
BOLT_BASE = (206, 196, 166)
BOLT_ART = [
    "................",
    "................",
    "................",
    "...##########...",
    "..############..",
    "..############..",
    "..###+####+###..",
    "..############..",
    "..############..",
    "..###+####+###..",
    "..############..",
    "..############..",
    "...##########...",
    "................",
    "................",
    "................",
]


def recipes(ids):
    """Writes recipe/<material>_<kind>.json x24 and recipe/cloth_bolt.json; the bolt item files."""
    rdir = os.path.join(DATA, "recipe")
    for mid in MATERIALS:
        for kid, (pattern, extra) in PATTERNS.items():
            key = {"M": MATERIAL_ITEM[mid]}
            key.update(extra)
            name = f"{mid}_{kid}"
            write_json(os.path.join(rdir, f"{name}.json"), {
                "type": "minecraft:crafting_shaped",
                "category": "equipment",
                "pattern": pattern,
                "key": key,
                "result": {"id": f"foundry_settlements:{name}", "count": 1},
            })
    write_json(os.path.join(rdir, "cloth_bolt.json"), {
        "type": "minecraft:crafting_shaped",
        "category": "misc",
        "pattern": ["SSS"],
        "key": {"S": "minecraft:string"},
        "result": {"id": "foundry_settlements:cloth_bolt", "count": 1},
    })
    name = "cloth_bolt"
    ids.append(f"foundry_settlements:{name}")
    tex = os.path.join(ASSETS, "textures", "item", f"{name}.png")
    icon(BOLT_BASE, BOLT_ART).save(tex)
    write_json(os.path.join(ASSETS, "models", "item", f"{name}.json"), {"parent": "minecraft:item/generated", "textures": {"layer0": f"foundry_settlements:item/{name}"}})
    write_json(os.path.join(ASSETS, "items", f"{name}.json"), {"model": {"type": "minecraft:model", "model": f"foundry_settlements:item/{name}"}})
    write_json(os.path.join(DATA, "sunrise", "item", f"{name}.json"), {"template": "minecraft:paper", "max_stack_size": 64})


def main():
    en, de, ids = dict(EXTRA_EN), dict(EXTRA_DE), []
    for mid, (base, m_en, m_de) in MATERIALS.items():
        for kid, (k_en, k_de, art) in KINDS.items():
            name = f"{mid}_{kid}"
            ids.append(f"foundry_settlements:{name}")
            tex = os.path.join(ASSETS, "textures", "item", f"{name}.png")
            os.makedirs(os.path.dirname(tex), exist_ok=True)
            icon(base, art).save(tex)
            write_json(os.path.join(ASSETS, "models", "item", f"{name}.json"), {"parent": "minecraft:item/generated", "textures": {"layer0": f"foundry_settlements:item/{name}"}})
            write_json(os.path.join(ASSETS, "items", f"{name}.json"), {"model": {"type": "minecraft:model", "model": f"foundry_settlements:item/{name}"}})
            write_json(os.path.join(DATA, "sunrise", "item", f"{name}.json"), {"template": "minecraft:paper", "max_stack_size": 16})
            en[f"item.foundry_settlements.{name}"] = f"{m_en} {k_en}"
            de[f"item.foundry_settlements.{name}"] = f"{m_de}{k_de.lower()}"
    recipes(ids)
    en["item.foundry_settlements.cloth_bolt"] = "Bolt of Cloth"
    de["item.foundry_settlements.cloth_bolt"] = "Stoffballen"
    add_lines(os.path.join(ASSETS, "lang", "en_us.json"), en)
    add_lines(os.path.join(ASSETS, "lang", "de_de.json"), de)
    tab = os.path.join(DATA, "sunrise", "creative_tab", "main.json")
    with open(tab, encoding="utf8") as f:
        t = json.load(f)
    t["items"] += [i for i in ids if i not in t["items"]]
    write_json(tab, t)


if __name__ == "__main__":
    main()
