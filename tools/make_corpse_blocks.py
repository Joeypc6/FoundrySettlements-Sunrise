"""B-corpses blocks: the corpse marker (a covered body lying on the floor, no gore, no item: the camp lays and lifts
it) and the grave (a placeable earth mound with a wooden cross that holds one body). Writes textures, models,
blockstates, block declarations, loot, recipe and lang keys. Safe to run again. Usage: python tools/make_corpse_blocks.py"""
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


def noise(path, base, seed, spread=14):
    rnd = random.Random(seed)
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for y in range(16):
        for x in range(16):
            k = rnd.randint(-spread, spread)
            px[x, y] = tuple(max(0, min(255, c + k)) for c in base) + (255,)
    out = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    img.save(out)


def box(frm, to, tex):
    return {"from": frm, "to": to, "faces": {f: {"texture": tex} for f in ("north", "south", "east", "west", "up", "down")}}


def lang(key, en, de):
    for code, label in (("en_us", en), ("de_de", de)):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{code}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        text.setdefault(key, label)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


def main():
    noise(f"assets/{NS}/textures/block/corpse_cloth.png", (122, 112, 98), 401)
    noise(f"assets/{NS}/textures/block/corpse_skin.png", (196, 158, 128), 402, 8)
    noise(f"assets/{NS}/textures/block/grave_earth.png", (104, 78, 52), 403, 18)

    # The corpse: a covered body and a head on the floor (a low, walk-through marker; no item).
    put(f"assets/{NS}/models/block/corpse.json", {
        "textures": {"cloth": f"{NS}:block/corpse_cloth", "skin": f"{NS}:block/corpse_skin", "particle": f"{NS}:block/corpse_cloth"},
        "elements": [box([5, 0, 1], [11, 3, 12], "#cloth"), box([6, 0, 12], [10, 4, 16], "#skin")]})
    put(f"assets/{NS}/blockstates/corpse.json", {"variants": {"": {"model": f"{NS}:block/corpse"}}})
    put(f"data/{NS}/sunrise/block/corpse.json", {
        "template": "minecraft:snow", "item": False,
        "properties": {"hardness": 1.0, "explosion_resistance": 0.0, "sounds": "minecraft:white_wool", "occludes": False, "random_ticks": False},
        "shapes": {"default": [[0.3, 0, 0.06, 0.7, 0.2, 1.0]]}, "collision_shapes": {"default": []}})
    put(f"data/{NS}/loot_table/blocks/corpse.json", {"type": "minecraft:block", "pools": [], "random_sequence": f"{NS}:blocks/corpse"})

    # The grave: an earth mound with a cross; the player places it, facing sets the cross's side.
    put(f"assets/{NS}/models/block/grave.json", {
        "textures": {"earth": f"{NS}:block/grave_earth", "wood": f"{NS}:block/prison_wood", "particle": f"{NS}:block/grave_earth"},
        "elements": [box([1, 0, 3], [15, 4, 15], "#earth"), box([3, 4, 5], [13, 6, 13], "#earth"),
                     box([7, 6, 2], [9, 15, 3], "#wood"), box([4.5, 11, 2], [11.5, 13, 3], "#wood")]})
    put(f"assets/{NS}/blockstates/grave.json", {"variants": {f"facing={f}": ({"model": f"{NS}:block/grave"} | ({"y": y} if y else {})) for f, y in (("north", 0), ("east", 90), ("south", 180), ("west", 270))}})
    put(f"assets/{NS}/items/grave.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/grave"}})
    put(f"data/{NS}/sunrise/block/grave.json", {
        "template": "minecraft:white_glazed_terracotta",
        "properties": {"hardness": 0.6, "explosion_resistance": 0.6, "sounds": "minecraft:gravel", "occludes": False},
        "shapes": {"default": [[0.0625, 0, 0.0625, 0.9375, 0.375, 0.9375]]}})
    put(f"data/{NS}/loot_table/blocks/grave.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:grave"}], "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/grave"})
    put(f"data/{NS}/recipe/grave.json", {
        "type": "minecraft:crafting_shaped", "category": "decorations", "pattern": [" S ", "DDD"],
        "key": {"S": "minecraft:stick", "D": "minecraft:dirt"}, "result": {"id": f"{NS}:grave", "count": 1}})

    for key, en, de in (
        (f"block.{NS}.corpse", "Corpse", "Leichnam"),
        (f"block.{NS}.grave", "Grave", "Grab"),
        (f"thought.{NS}.observed_corpse", "Observed corpse", "Leichnam gesehen"),
        (f"thought.{NS}.observed_rotting_corpse", "Observed rotting corpse", "Verwesenden Leichnam gesehen"),
        (f"thought.{NS}.rot_stink", "Rot stink", "Verwesungsgestank"),
        (f"thought.{NS}.awful_rot_stink", "Awful rot stink", "Entsetzlicher Verwesungsgestank"),
        (f"job.{NS}.bury", "Bury a corpse", "Einen Leichnam begraben"),
        (f"job.{NS}.haul_corpse", "Carry a corpse out of the camp", "Einen Leichnam aus dem Lager tragen"),
        (f"message.{NS}.buried", "%s was laid to rest.", "%s wurde zur letzten Ruhe gebettet."),
    ):
        lang(key, en, de)


if __name__ == "__main__":
    main()
