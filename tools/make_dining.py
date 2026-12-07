"""RM1-dining: the dining table block (14/16 high top on four legs), its texture, model, item, recipe,
loot table, tags, creative-tab entry and en/de names. Placeholder art drawn here, like the sculptor's
table; safe to run again. Run after tools/make_blocks.py and tools/make_sculptures.py."""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_blocks as mb  # noqa: E402
import make_sculptures as ms  # noqa: E402

NS, ROOT, box, put = mb.NS, mb.ROOT, mb.box, mb.put

TEXTURES = {
    "dining_table_top": mb.plain((156, 116, 76), 71, (0.9, 1.06)),
    "dining_table_leg": mb.plain((104, 70, 44), 72),
}
NAME = "dining_table"
BOXES = [[0, 0, 0, 16, 14, 16]]  # collides like a slab (14/16)


def main():
    for tex, draw in TEXTURES.items():
        path = os.path.join(ROOT, "assets", NS, "textures", "block", f"{tex}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        draw().save(path)
    put(f"data/{NS}/sunrise/block/{NAME}.json", {
        "template": "minecraft:white_glazed_terracotta",
        "properties": {"hardness": 2.0, "explosion_resistance": 3.0, "sounds": "minecraft:oak_planks", "ignited_by_lava": True, "occludes": False},
        "shapes": mb.turned(*BOXES),
    })
    legs = [box((x, 0, z), (x + 2, 12, z + 2), "leg") for x in (1, 13) for z in (1, 13)]
    put(f"assets/{NS}/models/block/{NAME}.json", {
        "parent": "minecraft:block/block",
        "textures": {"top": f"{NS}:block/dining_table_top", "leg": f"{NS}:block/dining_table_leg", "particle": f"{NS}:block/dining_table_top"},
        "elements": legs + [box((0, 12, 0), (16, 14, 16), "top", "top")],
    })
    put(f"assets/{NS}/blockstates/{NAME}.json",
        {"variants": {f"facing={f}": ({"model": f"{NS}:block/{NAME}", "y": 90 * q} if q else {"model": f"{NS}:block/{NAME}"}) for f, q in mb.FACINGS.items()}})
    put(f"assets/{NS}/items/{NAME}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{NAME}"}})
    put(f"data/{NS}/recipe/{NAME}.json", {
        "type": "minecraft:crafting_shaped", "category": "decorations",
        "pattern": ["PPP", "S S"], "key": {"P": "#minecraft:planks", "S": "minecraft:stick"}, "result": {"id": f"{NS}:{NAME}", "count": 1},
    })
    put(f"data/{NS}/loot_table/blocks/{NAME}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{NAME}"}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{NAME}",
    })
    ms.merged("data/minecraft/tags/block/mineable/axe.json", "values", [f"{NS}:{NAME}"])
    ms.merged(f"data/{NS}/sunrise/creative_tab/main.json", "items", [f"{NS}:{NAME}"])
    for lang, name in (("en_us", "Dining Table"), ("de_de", "Esstisch")):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        text.setdefault(f"block.{NS}.{NAME}", name)  # a new key lands at the end of the file
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
