"""Copies MineColonies' hut blocks (GPL-3.0, ldtteam) into Foundry Settlements: the town hall and one
hut block per work Foundry has a hut for, with their block models, textures, names and recipes.

A hut block is what a player places to found the colony (the town hall) or to start a hut; using it
opens the building's menu. The models face where the placer looked, as MineColonies' do.

Output (namespace foundry_settlements): `town_hall`, `hut_<work>` and `hut_residence` blocks:
`data/.../sunrise/block`, blockstates, block and item models, textures under
`textures/block/minecolonies/`, recipes, loot tables, the axe tag and en_us/de_de names.

Usage: python tools/import_huts.py MINECOLONIES_SRC
"""

import json
import os
import shutil
import sys

# MineColonies hut -> Foundry work (as in import_blueprints.py's HUTS).
HUTS = {
    "builder": "build", "farmer": "farm", "miner": "mine", "deliveryman": "haul", "blacksmith": "smith",
    "cook": "cook", "guardtower": "guard", "hospital": "doctor", "lumberjack": "lumber", "library": "research",
    "cowboy": "ranch", "mechanic": "operate", "concretemixer": "firefight", "archery": "hunt", "composter": "clean",
    "dyer": "tailor", "sawmill": "craft", "stonemason": "art",
    # H1/H1a: MineColonies' other huts (core/building.rs), each its own building and hut block; the
    # fisherman is the new Fish work's own hut.
    "baker": "baker", "kitchen": "kitchen", "crusher": "crusher", "sifter": "sifter", "smeltery": "smeltery",
    "stonesmeltery": "stonesmeltery", "glassblower": "glassblower", "fletcher": "fletcher",
    "chickenherder": "chickenherder", "swineherder": "swineherder", "shepherd": "shepherd",
    "rabbithutch": "rabbithutch", "beekeeper": "beekeeper", "stable": "stable", "plantation": "plantation",
    "florist": "florist", "barracks": "barracks", "barrackstower": "barrackstower", "gatehouse": "gatehouse",
    "combatacademy": "combatacademy", "university": "university", "school": "school", "enchanter": "enchanter",
    "mysticalsite": "mysticalsite", "alchemist": "alchemist", "warehouse": "warehouse",
    "netherworker": "netherworker", "graveyard": "graveyard", "tavern": "tavern", "fisherman": "fish",
}
# Hut blocks that come from a MineColonies hut another one already maps to: block name -> MineColonies hut.
ALSO = {"concretemixer": "concretemixer"}
# MineColonies' recipes missing for a hut: it takes another's.
RECIPE_FROM = {"barrackstower": "barracks"}

if len(sys.argv) < 2:
    sys.exit(__doc__)
SRC = sys.argv[1]
MC = os.path.join(SRC, "src/main/resources/assets/minecolonies")
RECIPES = os.path.join(SRC, "src/datagen/generated/minecolonies/data/minecolonies/recipes")
LANG = os.path.join(MC, "lang/manual_en_us.json")
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"

# German names (MineColonies' own translations live outside its source tree).
DE = {
    "townhall": "Rathaus", "builder": "Baumeisterhütte", "farmer": "Bauernhof", "miner": "Mine",
    "deliveryman": "Kurierhütte", "blacksmith": "Schmiedehütte", "cook": "Speisesaal", "guardtower": "Wachturm",
    "hospital": "Krankenhaus", "lumberjack": "Försterhütte", "library": "Bibliothek", "cowboy": "Viehhüterhütte",
    "mechanic": "Mechanikerhütte", "concretemixer": "Betonmischerhütte", "archery": "Schießstand",
    "composter": "Komposthütte", "dyer": "Färberhütte", "sawmill": "Sägewerk", "stonemason": "Steinmetzhütte",
    "citizen": "Wohnhaus",
    "baker": "Bäckerei", "kitchen": "Küche des Kochs", "crusher": "Brecherhütte", "sifter": "Siebhütte",
    "smeltery": "Schmelzerei", "stonesmeltery": "Steinschmelzerei", "glassblower": "Glasbläserhütte",
    "fletcher": "Pfeilmacherhütte", "chickenherder": "Hühnerhütte", "swineherder": "Schweinehirtenhütte",
    "shepherd": "Schäferhütte", "rabbithutch": "Kaninchenstall", "beekeeper": "Imkerhütte", "stable": "Stall",
    "plantation": "Plantage", "florist": "Blumenhändlerhütte", "barracks": "Kaserne", "barrackstower": "Kasernenturm",
    "gatehouse": "Torhaus", "combatacademy": "Kampfakademie", "university": "Universität", "school": "Schule",
    "enchanter": "Verzauberer", "mysticalsite": "Mystische Stätte", "alchemist": "Alchemistenhütte",
    "warehouse": "Lagerhaus", "netherworker": "Netherarbeiterhütte", "graveyard": "Friedhof", "tavern": "Taverne",
    "fisherman": "Fischerhütte",
}
# Ingredients from MineColonies' and Structurize's own items, in vanilla.
TAGS = {"forge:chests": "minecraft:chest"}
ITEMS = {"structurize:sceptergold": "minecraft:gold_ingot", "minecolonies:barrel_block": "minecraft:barrel"}


def put(path, value):
    path = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def block_name(hut):
    if hut == "townhall":
        return "town_hall"
    if hut == "citizen":
        return "hut_residence"
    if hut in ALSO:
        return f"hut_{ALSO[hut]}"
    return f"hut_{HUTS[hut]}"


def texture(ref, copied):
    """A model's texture: MineColonies' own are copied under block/minecolonies/, vanilla ones stay."""
    if not ref.startswith("minecolonies:"):
        return ref
    path = ref.split(":", 1)[1]
    if path not in copied:
        src = os.path.join(MC, "textures", path + ".png")
        dst = os.path.join(ROOT, "assets", NS, "textures", "block", "minecolonies", path.split("/", 1)[1] + ".png")
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copyfile(src, dst)
        if os.path.exists(src + ".mcmeta"):
            shutil.copyfile(src + ".mcmeta", dst + ".mcmeta")
        copied.add(path)
    return f"{NS}:block/minecolonies/{path.split('/', 1)[1]}"


def rotate_box(box, quarter):
    """A [x0,y0,z0,x1,y1,z1] box (0-1) turned `quarter` quarter turns clockwise seen from above (as a
    blockstate's `y`)."""
    x0, y0, z0, x1, y1, z1 = box
    for _ in range(quarter % 4):
        x0, z0, x1, z1 = 1 - z1, x0, 1 - z0, x1
    return [round(v, 4) for v in (x0, y0, z0, x1, y1, z1)]


def ingredient(v):
    """A recipe key: MineColonies' item, tag or list of alternatives as one vanilla item or tag."""
    if isinstance(v, list):
        return ingredient(v[0])
    if "item" in v:
        item = ITEMS.get(v["item"], v["item"])
        if not item.startswith("minecraft:"):
            sys.exit(f"no vanilla item for {v['item']}; add it to ITEMS")
        return item
    return TAGS.get(v["tag"], "#" + v["tag"])


def recipe(hut, name):
    path = os.path.join(RECIPES, f"blockhut{RECIPE_FROM.get(hut, hut)}.json")
    with open(path, encoding="utf-8") as f:
        r = json.load(f)
    key = {k: ingredient(v) for k, v in r["key"].items()}
    return {"type": "minecraft:crafting_shaped", "category": "misc", "pattern": r["pattern"], "key": key,
            "result": {"id": f"{NS}:{name}", "count": 1}}


def main():
    with open(LANG, encoding="utf-8") as f:
        en = json.load(f)
    huts = ["townhall"] + list(HUTS) + list(ALSO) + ["citizen"]
    copied = set()
    names = {}
    for hut in huts:
        name = block_name(hut)
        with open(os.path.join(MC, "models/block", f"blockhut{hut}.json"), encoding="utf-8") as f:
            model = json.load(f)
        model["textures"] = {k: (v if v.startswith("#") else texture(v, copied)) for k, v in model.get("textures", {}).items()}
        put(f"assets/{NS}/models/block/{name}.json", model)
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
        with open(os.path.join(MC, "blockstates", f"blockhut{hut}.json"), encoding="utf-8") as f:
            variants = json.load(f)["variants"]
        # MineColonies faces the hut where the placer looks; the template block (glazed terracotta) the
        # other way, so each facing takes MineColonies' look for the opposite one.
        opposite = {"north": "south", "south": "north", "east": "west", "west": "east"}
        states = {}
        turn = {}
        for facing in ("north", "east", "south", "west"):
            v = variants[f"facing={opposite[facing]}"]
            v = dict(v[0] if isinstance(v, list) else v)
            v["model"] = f"{NS}:block/{name}"
            states[f"facing={facing}"] = v
            turn[facing] = v.get("y", 0) // 90
        put(f"assets/{NS}/blockstates/{name}.json", {"variants": states})
        # The outline: the model's elements' bounds, turned with each facing.
        elements = model.get("elements", [])
        lo = [min(e["from"][k] for e in elements) / 16 for k in range(3)] if elements else [0, 0, 0]
        hi = [max(e["to"][k] for e in elements) / 16 for k in range(3)] if elements else [1, 1, 1]
        box = [max(0.0, v) for v in lo] + [min(1.0, v) for v in hi]
        put(f"data/{NS}/sunrise/block/{name}.json", {
            "template": "minecraft:white_glazed_terracotta",
            "properties": {"hardness": 10.0, "explosion_resistance": 1200.0, "sounds": "minecraft:oak_planks",
                           "ignited_by_lava": False, "occludes": False},
            "shapes": {"properties": ["facing"], "values": {f: [rotate_box(box, q)] for f, q in turn.items()}},
        })
        put(f"data/{NS}/recipe/{name}.json", recipe(hut, name))
        put(f"data/{NS}/loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                       "condition": {"type": "minecraft:survives_explosion"}}],
            "random_sequence": f"{NS}:blocks/{name}",
        })
        names[name] = (en[f"block.minecolonies.blockhut{hut}"], DE[hut])
    # Mineable with an axe, next to the furniture's entries.
    tag = os.path.join(ROOT, "data/minecraft/tags/block/mineable/axe.json")
    with open(tag, encoding="utf-8") as f:
        axe = json.load(f)
    for name in names:
        if f"{NS}:{name}" not in axe["values"]:
            axe["values"].append(f"{NS}:{name}")
    put("data/minecraft/tags/block/mineable/axe.json", axe)
    tab = os.path.join(ROOT, f"data/{NS}/sunrise/creative_tab/main.json")
    with open(tab, encoding="utf-8") as f:
        t = json.load(f)
    t["items"] = [f"{NS}:{n}" for n in names] + [i for i in t["items"] if i.split(":")[1] not in names]
    t["icon"] = f"{NS}:town_hall"
    put(f"data/{NS}/sunrise/creative_tab/main.json", t)
    for lang, k in (("en_us", 0), ("de_de", 1)):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        for name, v in names.items():
            text[f"block.{NS}.{name}"] = v[k]
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")
    print(f"{len(names)} hut blocks, {len(copied)} textures")


if __name__ == "__main__":
    main()
