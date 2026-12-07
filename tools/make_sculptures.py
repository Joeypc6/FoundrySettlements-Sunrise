"""RM5: the sculptor's table and the three sculpture blocks (placeholder models and textures drawn here).

Run after tools/make_blocks.py (its main() rewrites the creative tab and the mineable tags; this script
adds its blocks back and is safe to run again). Sculptures are small / large / grand stone-grey figures
on a plinth; the material a piece was carved from is kept in the camp's records, not on the block."""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_blocks as mb  # noqa: E402

NS, ROOT, box, put = mb.NS, mb.ROOT, mb.box, mb.put

TEXTURES = {
    "sculpture_plinth": mb.plain((128, 126, 120), 61),
    "sculpture_figure": mb.plain((168, 160, 146), 62, (0.85, 1.1)),
    "sculpture_dark": mb.plain((96, 90, 84), 63),
    "sculptors_table_top": mb.plain((150, 118, 82), 64),
    "sculptors_table_wood": mb.plain((104, 70, 44), 65),
    "sculptors_table_block": mb.plain((176, 170, 160), 66, (0.9, 1.06)),
    "sculptors_table_tool": mb.plain((90, 92, 98), 67),
}

TABLE_BOXES = [[0, 0, 1, 16, 14, 15]]
SMALL_BOXES = [[4, 0, 4, 12, 12, 12]]
LARGE_BOXES = [[3, 0, 3, 13, 20, 13]]
GRAND_BOXES = [[1, 0, 1, 15, 32, 15]]


def stack(base, parts):
    return [box(*p) for p in base] + parts


BLOCKS = {
    "sculptors_table": {
        "en": "Sculptor's Table", "de": "Bildhauertisch", "tool": "axe", "hardness": 2.0, "sounds": "minecraft:oak_planks",
        "textures": {"top": "sculptors_table_top", "wood": "sculptors_table_wood", "block": "sculptors_table_block",
                     "tool": "sculptors_table_tool", "particle": "sculptors_table_wood"},
        # A plank bench with a rough block of stone on it, a chisel and a mallet beside.
        "elements": mb.legs(12) + [box((0, 12, 1), (16, 14, 15), "wood", "top"),
                                   box((3, 14, 4), (10, 21, 11), "block"),
                                   box((11.5, 14, 6), (12.5, 15, 11), "tool"), box((12, 14, 4), (14, 17, 6), "wood")],
        "shapes": mb.turned([0, 0, 1, 16, 14, 15]),
        "pattern": ["PPP", "S S"], "key": {"P": "#minecraft:planks", "S": "minecraft:stone"}, "count": 1,
    },
    "sculpture_small": {
        "en": "Small Sculpture", "de": "Kleine Skulptur", "tool": "pickaxe", "hardness": 1.5, "sounds": "minecraft:stone",
        "textures": {"plinth": "sculpture_plinth", "figure": "sculpture_figure", "dark": "sculpture_dark", "particle": "sculpture_plinth"},
        # A plinth with a small standing figure: body, head, one raised arm.
        "elements": [box((4, 0, 4), (12, 2, 12), "plinth"), box((6, 2, 6), (10, 8, 10), "figure"),
                     box((6.5, 8, 6.5), (9.5, 11, 9.5), "figure"), box((10, 6, 7), (11.5, 10, 9), "dark")],
        "shapes": mb.turned(*SMALL_BOXES),
        "pattern": ["S", "S"], "key": {"S": "minecraft:stone"}, "count": 1,
    },
    "sculpture_large": {
        "en": "Large Sculpture", "de": "Große Skulptur", "tool": "pickaxe", "hardness": 2.0, "sounds": "minecraft:stone",
        "textures": {"plinth": "sculpture_plinth", "figure": "sculpture_figure", "dark": "sculpture_dark", "particle": "sculpture_plinth"},
        # A taller figure on a stepped plinth, arms out.
        "elements": [box((3, 0, 3), (13, 3, 13), "plinth"), box((4, 3, 4), (12, 5, 12), "plinth"),
                     box((6, 5, 6), (10, 14, 10), "figure"), box((6.5, 14, 6.5), (9.5, 18, 9.5), "figure"),
                     box((2.5, 10, 7), (6, 12, 9), "figure"), box((10, 10, 7), (13.5, 12, 9), "figure"),
                     box((7, 18, 7), (9, 20, 9), "dark")],
        "shapes": mb.turned(*LARGE_BOXES),
        "pattern": ["SSS", " S ", "SSS"], "key": {"S": "minecraft:stone"}, "count": 1,
    },
    "sculpture_grand": {
        "en": "Grand Sculpture", "de": "Monumentalskulptur", "tool": "pickaxe", "hardness": 3.0, "sounds": "minecraft:stone",
        "textures": {"plinth": "sculpture_plinth", "figure": "sculpture_figure", "dark": "sculpture_dark", "particle": "sculpture_plinth"},
        # A monument two blocks tall on a wide stepped plinth: a heroic figure, a cloak and a raised torch.
        "elements": [box((1, 0, 1), (15, 4, 15), "plinth"), box((3, 4, 3), (13, 8, 13), "plinth"),
                     box((5, 8, 5), (11, 22, 11), "figure"), box((5.5, 22, 5.5), (10.5, 28, 10.5), "figure"),
                     box((1.5, 18, 6.5), (5, 21, 9.5), "figure"), box((11, 18, 6.5), (14.5, 21, 9.5), "figure"),
                     box((12.5, 21, 7.5), (14, 31, 8.5), "dark"), box((11.5, 31, 6.5), (15, 32, 10), "dark"),
                     box((4.5, 10, 10), (11.5, 20, 11.5), "dark")],
        "shapes": mb.turned(*GRAND_BOXES),
        "pattern": ["SSS", "SSS", "SSS"], "key": {"S": "minecraft:stone"}, "count": 1,
    },
}


def merged(path, key, add):
    """Adds `add` to the end of the list `key` of the JSON file `path` (once each)."""
    full = os.path.join(ROOT, path)
    with open(full, encoding="utf-8") as f:
        data = json.load(f)
    for v in add:
        if v not in data[key]:
            data[key].append(v)
    put(path, data)


def main():
    for tex, draw in TEXTURES.items():
        path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{tex}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        draw().save(path)
    for name, b in BLOCKS.items():
        put(f"data/{NS}/sunrise/block/{name}.json", {
            "template": "minecraft:white_glazed_terracotta",
            "properties": {"hardness": b["hardness"], "explosion_resistance": 6.0, "sounds": b["sounds"],
                           "ignited_by_lava": b["tool"] == "axe", "occludes": False},
            "shapes": b["shapes"],
        })
        textures = {k: f"{NS}:block/{v}" for k, v in b["textures"].items()}
        put(f"assets/{NS}/models/block/{name}.json", {"parent": "minecraft:block/block", "textures": textures, "elements": b["elements"]})
        put(f"assets/{NS}/blockstates/{name}.json",
            {"variants": {f"facing={f}": ({"model": f"{NS}:block/{name}", "y": 90 * q} if q else {"model": f"{NS}:block/{name}"}) for f, q in mb.FACINGS.items()}})
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
        put(f"data/{NS}/recipe/{name}.json", {
            "type": "minecraft:crafting_shaped", "category": "decorations",
            "pattern": b["pattern"], "key": b["key"], "result": {"id": f"{NS}:{name}", "count": b["count"]},
        })
        put(f"data/{NS}/loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                       "condition": {"type": "minecraft:survives_explosion"}}],
            "random_sequence": f"{NS}:blocks/{name}",
        })
    ids = [f"{NS}:{n}" for n in BLOCKS]
    merged("data/minecraft/tags/block/mineable/axe.json", "values", [i for i, (n, b) in zip(ids, BLOCKS.items()) if b["tool"] == "axe"])
    merged("data/minecraft/tags/block/mineable/pickaxe.json", "values", [i for i, (n, b) in zip(ids, BLOCKS.items()) if b["tool"] == "pickaxe"])
    merged(f"data/{NS}/sunrise/creative_tab/main.json", "items", ids)
    extra = {
        "en": {"quality.awful": "awful", "quality.poor": "poor", "quality.normal": "normal", "quality.good": "good",
               "quality.excellent": "excellent", "quality.masterwork": "masterwork", "quality.legendary": "legendary"},
        "de": {"quality.awful": "miserabel", "quality.poor": "schlecht", "quality.normal": "normal", "quality.good": "gut",
               "quality.excellent": "exzellent", "quality.masterwork": "meisterhaft", "quality.legendary": "legendär"},
    }
    for lang, key in (("en_us", "en"), ("de_de", "de")):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        for name, b in BLOCKS.items():
            text[f"block.{NS}.{name}"] = b[key]
        for k, v in extra[key].items():
            text[f"{k.split('.')[0]}.{NS}.{k.split('.')[1]}"] = v
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
