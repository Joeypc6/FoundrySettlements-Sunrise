"""Generate material armour items, recipes, ratings, item tags and creative entries from data.

A set (foundry_armour_sets) names a material, its vanilla points and toughness; a piece
(foundry_armour_pieces) gives the slot, recipe shape and iron durability. Durability scales by the
material's max_hp_factor; the Foundry ratings follow the material's armour factors at load time.
Item art comes first: tools/make_material_armour.py and tools/make_worn_material_armour.py.
"""
import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NS = "foundry_settlements"
SLOTS = ("head", "chest", "legs", "feet")


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write(path, value):
    newline = "\r\n" if path.is_file() and b"\r\n" in path.read_bytes() else "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8", newline=newline)


def add_values(path, key, values, fresh):
    document = read(path) if path.is_file() else fresh
    missing = [value for value in values if value not in document[key]]
    if missing or not path.is_file():
        document[key].extend(missing)
        write(path, document)


def modifier(item_id, slot, attribute, amount):
    return {"type": f"minecraft:{attribute}", "id": f"{item_id}_{attribute}", "amount": amount,
            "operation": "add_value", "slot": slot}


def generate(root):
    data = root / "data" / NS
    pieces = {path.stem: read(path) for path in sorted((data / "foundry_armour_pieces").glob("*.json"))}
    pieces = dict(sorted(pieces.items(), key=lambda piece: SLOTS.index(piece[1]["slot"])))
    sets = {path.stem: read(path) for path in sorted((data / "foundry_armour_sets").glob("*.json"))}
    sets = dict(sorted(sets.items(), key=lambda armour: armour[1]["rank"]))
    rows, tags, made = {}, {}, []
    for set_name, armour in sets.items():
        namespace, material_name = armour["material"].split(":", 1)
        material_path = root / "data" / namespace / "foundry_materials" / f"{material_name}.json"
        if not material_path.is_file():
            raise SystemExit(f"Armour set {set_name} names a material without a row: {material_path}")
        material = read(material_path)
        ingredient = (material.get("items") or [armour["material"]])[0]
        for piece_name, piece in pieces.items():
            name = f"{set_name}_{piece_name}"
            item_id = f"{NS}:{name}"
            if not (root / "assets" / NS / "items" / f"{name}.json").is_file():
                raise SystemExit(f"Missing item art for {name}; run tools/make_material_armour.py first")
            slot = piece["slot"]
            modifiers = [modifier(item_id, slot, "armor", float(armour["points"][piece_name]))]
            if armour["toughness"] > 0:
                modifiers.append(modifier(item_id, slot, "armor_toughness", armour["toughness"]))
            item = {"template": piece["template"], "components": {
                "minecraft:max_damage": max(1, int(piece["durability"] * material["max_hp_factor"] + 0.5)),
                "minecraft:equippable": {"slot": slot, "asset_id": item_id, "equip_sound": "minecraft:item.armor.equip_iron"},
                "minecraft:attribute_modifiers": modifiers,
                "minecraft:repairable": {"items": ingredient}}}
            recipe = {"type": "minecraft:crafting_shaped", "category": "equipment", "pattern": piece["pattern"],
                      "key": {"M": ingredient}, "result": {"id": item_id, "count": 1}}
            write(data / "sunrise/item" / f"{name}.json", item)
            write(data / "recipe" / f"{name}.json", recipe)
            rows[item_id] = {"material": armour["material"], "base": piece["base"], "rank": armour["rank"],
                             "coverage": piece["coverage"]}
            tags.setdefault(piece["tag"], []).append(item_id)
            made.append(item_id)
    write(data / "foundry_armour/materials.json", rows)
    for tag, values in tags.items():
        namespace, path = tag.split(":", 1)
        add_values(root / "data" / namespace / "tags/item" / f"{path}.json", "values", values, {"values": []})
    add_values(data / "sunrise/creative_tab/main.json", "items", made, {"items": []})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    generate(parser.parse_args().root)


if __name__ == "__main__":
    main()
