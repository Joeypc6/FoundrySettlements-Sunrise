"""Copies MineColonies' raider assets (GPL-3.0, ldtteam) into Foundry Settlements (RAIDS R1).

- the nine raider models (`core/client/model/raiders/Model*.java`) -> `src/engine/raider_models.json`
  (barbarians and pirates use the plain humanoid, built in `engine/raider_render.rs`);
- raider, weapon and pirate armour textures, the pharaoh scepter's 3D model;
- the 15 loot tables (ancient tomes and fire arrows dropped: their weight goes to `empty`);
- the raid and raider sounds with their `sounds.json` entries;
- the 15 entity types, the new items, their client item definitions and the lang keys.

Usage: python tools/import_raiders.py [MINECOLONIES_SRC]   (safe to run again)
"""

import json
import os
import re
import shutil
import sys

from import_citizens import cubes, pose, split_top

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("MINECOLONIES_SRC", "../minecolonies")
NS = "foundry_settlements"
RES = os.path.join(SRC, "src/main/resources/assets/minecolonies")
GEN = os.path.join(SRC, "src/datagen/generated/minecolonies")
ASSETS = os.path.join(ROOT, "assets", NS)
DATA = os.path.join(ROOT, "data", NS)

MODELS = {
    "mummy": "ModelMummy",
    "archer_mummy": "ModelArcherMummy",
    "pharao": "ModelPharaoh",
    "shieldmaiden": "ModelShieldmaiden",
    "norsemen_archer": "ModelArcherNorsemen",
    "norsemen_chief": "ModelChiefNorsemen",
    "amazon_spearman": "ModelAmazonSpearman",
    "amazon": "ModelAmazon",
    "amazon_chief": "ModelAmazonChief",
}

TEXTURES = (
    ["barbarian1", "barbarianchief1", "mummy", "archer_mummy", "pharao", "norsemen_chief", "amazon", "amazon_chief", "amazon_spearman"]
    + [f"pirate{i}" for i in range(1, 9)]
    + [f"pirate_nude{i}" for i in range(1, 5)]
    + ["norsemen_shieldmaiden1", "norsemen_shieldmaiden2", "norsemen_archer1", "norsemen_archer2"]
)

# id -> (template, English, German)
RAIDERS = {
    "barbarian": ("zombie", "Barbarian", "Barbar"),
    "archerbarbarian": ("skeleton", "Archer Barbarian", "Barbarenschütze"),
    "chiefbarbarian": ("zombie", "Chief Barbarian", "Barbarenhäuptling"),
    "pirate": ("zombie", "Pirate", "Pirat"),
    "archerpirate": ("skeleton", "Archer Pirate", "Piratenschütze"),
    "chiefpirate": ("zombie", "Pirate Captain", "Piratenkapitän"),
    "mummy": ("zombie", "Mummy", "Mumie"),
    "archermummy": ("skeleton", "Archer Mummy", "Mumienschütze"),
    "pharao": ("skeleton", "Pharaoh", "Pharao"),
    "shieldmaiden": ("zombie", "Shieldmaiden", "Schildmaid"),
    "norsemenarcher": ("skeleton", "Archer Norseman", "Nordmannschütze"),
    "norsemenchief": ("zombie", "Chief Norseman", "Nordmannhäuptling"),
    "amazonspearman": ("zombie", "Amazon Spearman", "Amazonen-Speerkämpferin"),
    "amazon": ("skeleton", "Amazon", "Amazone"),
    "amazonchief": ("skeleton", "Amazon Leader", "Amazonenanführerin"),
}

# MineColonies' loot item -> Foundry's (None: dropped, its weight goes to `empty`).
LOOT_ITEMS = {
    "minecolonies:chiefsword": f"{NS}:chief_sword",
    "minecolonies:iron_scimitar": f"{NS}:scimitar",
    "minecolonies:pharaoscepter": f"{NS}:pharaoh_scepter",
    "minecolonies:spear": "minecraft:iron_spear",
    "minecolonies:ancienttome": None,
    "minecolonies:firearrow": None,
}

# The two pirate armour sets (`ItemPirateGear`): item -> (slot, armour, toughness, durability multiplier,
# equipment asset, English, German).
PIRATE_GEAR = {
    "pirate_hat": ("head", 2, 0, 33, "pirate", "Pirate Hat", "Piratenhut"),
    "pirate_top": ("chest", 6, 0, 33, "pirate", "Pirate Top", "Piratenoberteil"),
    "pirate_leggins": ("legs", 5, 0, 33, "pirate", "Pirate Leggings", "Piratenbeinlinge"),
    "pirate_boots": ("feet", 2, 0, 33, "pirate", "Pirate Boots", "Piratenstiefel"),
    "pirate_cap": ("head", 3, 2, 15, "pirate2", "Pirate Cap", "Piratenmütze"),
    "pirate_chest": ("chest", 8, 2, 15, "pirate2", "Pirate Shirt", "Piratenhemd"),
    "pirate_legs": ("legs", 6, 2, 15, "pirate2", "Pirate Pants", "Piratenhose"),
    "pirate_shoes": ("feet", 3, 2, 15, "pirate2", "Pirate Shoes", "Piratenschuhe"),
}
# `ArmorMaterial.getDurabilityForType`'s base per slot.
DURABILITY = {"head": 11, "chest": 16, "legs": 15, "feet": 13}

SOUND_FILES = [
    "raid/raid_alert", "raid/raid_alert_early", "raid/raid_won", "raid/raid_won_early",
    "raid/desert/desert_raid", "raid/desert/desert_raid_victory", "raid/desert/desert_raid_warning",
    "raid/amazon/amazon_raid",
    "mob/barbarian/say", "mob/barbarian/death", "mob/barbarian/hurt1", "mob/barbarian/hurt2", "mob/barbarian/hurt3", "mob/barbarian/hurt4",
]
# Each event's subtitle, and the subtitles' texts (ar_sa and tr_tr are kept by hand in the lang files).
SUBTITLES = {
    "raid.raid_alert": "raid_horn",
    "raid.raid_alert_early": "raid_horn",
    "raid.raid_won": "victory_fanfare",
    "raid.raid_won_early": "victory_fanfare",
    "raid.desert.desert_raid": "raid_music",
    "raid.desert.desert_raid_victory": "victory_music",
    "raid.desert.desert_raid_warning": "raid_warning",
    "raid.amazon.amazon_raid": "raid_music",
    "mob.barbarian.say": "barbarian_say",
    "mob.barbarian.hurt": "barbarian_hurt",
    "mob.barbarian.death": "barbarian_death",
}
SUBTITLE_TEXTS = {
    "raid_horn": ("Raid horn sounds", "Überfallhorn ertönt"),
    "victory_fanfare": ("Victory fanfare plays", "Siegesfanfare ertönt"),
    "raid_music": ("Raid music plays", "Überfallmusik spielt"),
    "victory_music": ("Victory music plays", "Siegesmusik spielt"),
    "raid_warning": ("Raid warning plays", "Überfallwarnung ertönt"),
    "barbarian_say": ("Barbarian grunts", "Barbar grunzt"),
    "barbarian_hurt": ("Barbarian hurts", "Barbar wird verletzt"),
    "barbarian_death": ("Barbarian dies", "Barbar stirbt"),
}
SOUND_EVENTS = [
    "raid.raid_alert", "raid.raid_alert_early", "raid.raid_won", "raid.raid_won_early",
    "raid.desert.desert_raid", "raid.desert.desert_raid_victory", "raid.desert.desert_raid_warning",
    "raid.amazon.amazon_raid",
    "mob.barbarian.say", "mob.barbarian.hurt", "mob.barbarian.death",
]


def write_json(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(value, f, indent=2, ensure_ascii=False)
        f.write("\n")


def read_json(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def copy(src, dst):
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    shutil.copyfile(src, dst)


def model(path):
    """A raider model's `createMesh()` over the humanoid mesh: the parts it adds or replaces, in order.
    Parent -1 is the root; a part of the humanoid mesh that a statement only hangs children on is not
    listed (its name is), so the renderer keeps the humanoid's own."""
    text = open(path, encoding="utf-8").read()
    start = text.index("createMesh()")
    end = text.index("LayerDefinition.create", start)
    body = text[text.index("{", start) + 1:end]
    body = re.sub(r"//[^\n]*", "", body)
    size = re.search(r"LayerDefinition\.create\(\s*\w+\s*,\s*(\d+)\s*,\s*(\d+)\s*\)", text)
    names = {}  # variable -> part index (-1: root)
    parts = []

    def child(parent, name):
        found = next((i for i, p in enumerate(parts) if p["parent"] == parent and p["name"] == name), None)
        if found is None:
            parts.append({"name": name, "parent": parent, "pose": None, "cubes": []})
            found = len(parts) - 1
        return found

    def resolve(expr):
        head, *chain = re.split(r"\.getChild\(", expr)
        at = -1 if head.replace(".getRoot()", "") == "meshdefinition" and head.endswith(".getRoot()") else names[head]
        for c in chain:
            at = child(at, c.strip(')"'))
        return at

    for stmt in body.split(";"):
        stmt = " ".join(stmt.split())
        if not stmt:
            continue
        m = re.fullmatch(r"(?:final )?PartDefinition (\w+) = meshdefinition\.getRoot\(\)", stmt)
        if m:
            names[m.group(1)] = -1
            continue
        if "addOrReplaceChild" not in stmt:
            m = re.fullmatch(r"(?:final )?PartDefinition (\w+) = (\w+(?:\.getRoot\(\))?(?:\.getChild\(\"\w+\"\))*)", stmt)
            if m:
                names[m.group(1)] = resolve(m.group(2))
            elif "MeshDefinition" not in stmt and "return" not in stmt:
                raise ValueError(f"{path}: {stmt[:120]}")
            continue
        m = re.match(r"(?:(?:final )?PartDefinition (\w+) = )?(\w+(?:\.getRoot\(\))?(?:\.getChild\(\"\w+\"\))*)\.addOrReplaceChild\((.*)\)$", stmt)
        if not m:
            raise ValueError(f"{path}: {stmt[:120]}")
        var, base, args = m.groups()
        parent = resolve(base)
        a = split_top(args)
        i = child(parent, a[0].strip('"'))
        parts[i].update({"pose": pose(a[2]), "cubes": cubes(a[1])})
        if var:
            names[var] = i
    return {"texture": [int(size.group(1)), int(size.group(2))], "parts": parts}


def models():
    out = {}
    for key, cls in MODELS.items():
        out[key] = model(os.path.join(SRC, "src/main/java/com/minecolonies/core/client/model/raiders", f"{cls}.java"))
    with open(os.path.join(ROOT, "src", "engine", "raider_models.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({"source": "MineColonies (ldtteam, GPL-3.0) raider models", "models": out}, f, separators=(",", ":"))
    return {k: len(v["parts"]) for k, v in out.items()}


def textures():
    for name in TEXTURES:
        copy(os.path.join(RES, "textures/entity/raiders", f"{name}.png"), os.path.join(ASSETS, "textures/entity/raiders", f"{name}.png"))
    for src, dst in [("chiefsword", "chief_sword"), ("iron_scimitar", "scimitar"), ("pharaohscepter", "pharaoh_scepter")] + [(p, p) for p in PIRATE_GEAR]:
        copy(os.path.join(RES, "textures/item", f"{src}.png"), os.path.join(ASSETS, "textures/item", f"{dst}.png"))
    for asset in ("pirate", "pirate2"):
        for layer, kind in [(1, "humanoid"), (2, "humanoid_leggings")]:
            copy(os.path.join(RES, "textures/models/armor", f"{asset}_layer_{layer}.png"), os.path.join(ASSETS, "textures/entity/equipment", kind, f"{asset}.png"))
        write_json(os.path.join(ASSETS, "equipment", f"{asset}.json"), {"layers": {k: [{"texture": f"{NS}:{asset}"}] for k in ("humanoid", "humanoid_leggings")}})


def item_files():
    sword = read_json(os.path.join(RES, "models/item/chiefsword.json"))
    sword["parent"] = "minecraft:item/handheld"
    sword["textures"] = {"layer0": f"{NS}:item/chief_sword"}
    write_json(os.path.join(ASSETS, "models/item/chief_sword.json"), sword)
    scimitar = read_json(os.path.join(RES, "models/item/iron_scimitar.json"))
    scimitar["parent"] = "minecraft:item/handheld"
    scimitar["textures"] = {"layer0": f"{NS}:item/scimitar"}
    write_json(os.path.join(ASSETS, "models/item/scimitar.json"), scimitar)
    scepter = read_json(os.path.join(RES, "models/item/pharaoscepter.json"))
    scepter["textures"] = {k: f"{NS}:item/pharaoh_scepter" for k in scepter["textures"]}
    scepter.pop("overrides", None)
    write_json(os.path.join(ASSETS, "models/item/pharaoh_scepter.json"), scepter)
    for name in PIRATE_GEAR:
        write_json(os.path.join(ASSETS, "models/item", f"{name}.json"), {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{name}"}})
    for name in ["chief_sword", "scimitar", "pharaoh_scepter", *PIRATE_GEAR]:
        write_json(os.path.join(ASSETS, "items", f"{name}.json"), {"model": {"type": "minecraft:model", "model": f"{NS}:item/{name}"}})

    # Server items. The swords keep MineColonies' tiers (diamond and iron sword), the scepter is a bow.
    items = os.path.join(DATA, "sunrise/item")
    write_json(os.path.join(items, "chief_sword.json"), {"template": "minecraft:diamond_sword"})
    write_json(os.path.join(items, "scimitar.json"), {"template": "minecraft:iron_sword"})
    write_json(os.path.join(items, "pharaoh_scepter.json"), {"template": "minecraft:bow", "components": {"minecraft:max_damage": 384}})
    for name, (slot, armour, toughness, durability, asset, _, _) in PIRATE_GEAR.items():
        modifiers = [{"type": "minecraft:armor", "amount": float(armour), "operation": "add_value", "id": f"{NS}:{name}", "slot": slot}]
        if toughness:
            modifiers.append({"type": "minecraft:armor_toughness", "amount": float(toughness), "operation": "add_value", "id": f"{NS}:{name}_toughness", "slot": slot})
        write_json(os.path.join(items, f"{name}.json"), {"template": "minecraft:paper", "max_stack_size": 1, "components": {
            "minecraft:max_damage": DURABILITY[slot] * durability,
            "minecraft:damage": 0,
            "minecraft:equippable": {"slot": slot, "asset_id": f"{NS}:{asset}", "equip_sound": "minecraft:item.armor.equip_leather"},
            "minecraft:attribute_modifiers": modifiers,
        }})


def entity_types():
    for name, (template, _, _) in RAIDERS.items():
        write_json(os.path.join(DATA, "sunrise/entity_type", f"{name}.json"), {
            "template": f"minecraft:{template}",
            "allowed_in_peaceful": False,
            "sounds": {k: f"{NS}:mob.barbarian.{v}" for k, v in [("ambient", "say"), ("hurt", "hurt"), ("death", "death")]},
        })


def loot():
    for name in RAIDERS:
        table = read_json(os.path.join(GEN, "data/minecolonies/loot_tables/entities", f"{name}.json"))
        for pool in table["pools"]:
            kept, dropped = [], 0
            for entry in pool["entries"]:
                item = entry.get("name")
                if item in LOOT_ITEMS:
                    if LOOT_ITEMS[item] is None:
                        dropped += entry.get("weight", 1)
                        continue
                    entry["name"] = LOOT_ITEMS[item]
                elif item and item.startswith("minecolonies:"):
                    gear = item.split(":", 1)[1]
                    assert gear in PIRATE_GEAR, f"{name}: unmapped loot item {item}"
                    entry["name"] = f"{NS}:{gear}"
                if "functions" in entry:
                    # 26.3 reads `modifier` and `type`; 1.21 renamed looting_enchant.
                    entry["modifier"] = []
                    for fn in entry.pop("functions"):
                        kind = fn.pop("function")
                        if kind == "minecraft:looting_enchant":
                            kind = "minecraft:enchanted_count_increase"
                            fn["enchantment"] = "minecraft:looting"
                        entry["modifier"].append({"type": kind, **fn})
                kept.append(entry)
            if dropped:
                empty = next((e for e in kept if e["type"] == "minecraft:empty"), None)
                if empty is None:
                    kept.insert(0, {"type": "minecraft:empty", "weight": dropped})
                else:
                    empty["weight"] = empty.get("weight", 1) + dropped
            pool["entries"] = kept
        table["type"] = "minecraft:entity"
        table["random_sequence"] = f"{NS}:entities/{name}"
        write_json(os.path.join(DATA, "loot_table/entities", f"{name}.json"), table)


def sounds():
    for f in SOUND_FILES:
        copy(os.path.join(RES, "sounds", f"{f}.ogg"), os.path.join(ASSETS, "sounds", f"{f}.ogg"))
    source = read_json(os.path.join(GEN, "assets/minecolonies/sounds.json"))
    path = os.path.join(ASSETS, "sounds.json")
    out = read_json(path) if os.path.exists(path) else {}
    for key in SOUND_EVENTS:
        event = source[key]
        for s in event["sounds"]:
            s["name"] = s["name"].replace("minecolonies:", f"{NS}:")
            assert s["name"].split(":", 1)[1] in SOUND_FILES, f"{key}: sound file not copied: {s['name']}"
        event["subtitle"] = f"subtitles.{NS}.{SUBTITLES[key]}"
        out[key] = event
    write_json(path, out)


def lang():
    keys = {}
    for name, (_, en, de) in RAIDERS.items():
        keys[f"entity.{NS}.{name}"] = (en, de)
    for name, (en, de) in {"chief_sword": ("Chief Sword", "Häuptlingsschwert"), "scimitar": ("Iron Scimitar", "Eisensäbel"),
                           "pharaoh_scepter": ("Pharaoh Scepter", "Pharaonenzepter")}.items():
        keys[f"item.{NS}.{name}"] = (en, de)
    for name, row in PIRATE_GEAR.items():
        keys[f"item.{NS}.{name}"] = (row[5], row[6])
    for name, row in SUBTITLE_TEXTS.items():
        keys[f"subtitles.{NS}.{name}"] = row
    for i, language in enumerate(("en_us", "de_de")):
        path = os.path.join(ASSETS, "lang", f"{language}.json")
        table = read_json(path)
        table.update({k: v[i] for k, v in keys.items()})
        write_json(path, table)


def main():
    parts = models()
    textures()
    item_files()
    entity_types()
    loot()
    sounds()
    lang()
    print(parts)


if __name__ == "__main__":
    main()
