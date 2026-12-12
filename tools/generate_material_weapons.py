"""Generate weapon items and recipes from the material and weapon data.

Steel longsword is calibrated to an iron sword: 6 total damage, 1.6 attacks/s
and 250 durability. Other damage and cooldowns use the #426 profile ratios;
material damage, cooldown and durability use the #235 material factors.
"""
import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NS = "foundry_settlements"
DEFAULT_WEAPONS = ("knife", "gladius", "longsword", "ikwa", "spear", "axe", "breach_axe", "club", "mace", "warhammer")
DEFAULT_MATERIALS = ("steel", "plasteel", "uranium", "jade", "gold")


def read(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError as exc:
        raise SystemExit(f"Missing input {path}; integrate #235 and #426 before generating.") from exc


def generate(root, weapons, materials):
    data = root / "data" / NS
    bindings = read(data / "foundry_weapon_bindings/art.json")
    profiles = {name: read(data / "foundry_weapons" / f"{name}.json") for name in weapons}
    for name, profile in profiles.items():
        pattern = profile.get("recipe_pattern")
        if (not isinstance(pattern, list) or not 1 <= len(pattern) <= 3
                or not all(isinstance(row, str) and len(row) == len(pattern[0]) and 1 <= len(row) <= 3 for row in pattern)
                or set(''.join(pattern)) - {'M', 'S', ' '}
                or not {'M', 'S'} <= set(''.join(pattern))
                or any(not row.strip() for row in pattern)
                or any(all(row[column] == ' ' for row in pattern) for column in range(len(pattern[0])))):
            raise SystemExit(f"Invalid recipe pattern for {name}")
    shapes = [tuple(profile['recipe_pattern']) for profile in profiles.values()]
    if len(shapes) != len(set(shapes)):
        raise SystemExit("Weapon recipe patterns must be distinct")
    factors = {name: read(data / "foundry_materials" / f"{name}.json") for name in materials}
    reference = read(data / "foundry_weapons/longsword.json")
    for material in sorted(materials):
        ingredient = f"{NS}:{material}"
        if not (data / "sunrise/item" / f"{material}.json").is_file():
            ingredient = f"minecraft:{material}_ingot"
            if material != "gold":
                raise SystemExit(f"No registered ingredient for {material}: {data / 'sunrise/item' / (material + '.json')}")
        for weapon in sorted(weapons):
            name = f"{material}_{weapon}"
            item_id, profile_id = f"{NS}:{name}", f"{NS}:{weapon}"
            if {"item": item_id, "profile": profile_id} not in bindings:
                raise SystemExit(f"Missing exact weapon binding: {item_id} -> {profile_id}")
            model = root / "assets" / NS / "items" / f"{name}.json"
            if read(model).get("model", {}).get("model") != f"{NS}:item/{name}":
                raise SystemExit(f"Unexpected item model in {model}")
            profile, factor = profiles[weapon], factors[material]
            if profile["damage_type"] not in (f"{NS}:cut", f"{NS}:stab", f"{NS}:blunt"):
                raise SystemExit(f"Unsupported damage type for {profile_id}")
            melee_factor = "melee_blunt_damage" if profile["damage_type"] == f"{NS}:blunt" else "melee_sharp_damage"
            damage = 6 * profile["damage"] / reference["damage"] * factor[melee_factor]
            speed = 1.6 * reference["cooldown_ticks"] / (profile["cooldown_ticks"] * factor["melee_cooldown"])
            durability = max(1, int(250 * factor["max_hp_factor"] + 0.5))
            modifiers = []
            for attribute, amount in (("attack_damage", damage - 1), ("attack_speed", speed - 4)):
                modifiers.append({"type": f"minecraft:{attribute}", "id": f"minecraft:base_{attribute}", "amount": round(amount, 6), "operation": "add_value", "slot": "mainhand"})
            item = {"template": "minecraft:iron_sword", "components": {"minecraft:max_damage": durability, "minecraft:attribute_modifiers": modifiers, "!minecraft:repairable": {}}}
            recipe = {"type": "minecraft:crafting_shaped", "category": "equipment", "pattern": profile["recipe_pattern"], "key": {"M": ingredient, "S": "minecraft:stick"}, "result": {"id": item_id, "count": 1}}
            for path, value in ((data / "sunrise/item" / f"{name}.json", item), (data / "recipe" / f"{name}.json", recipe)):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--weapons", nargs="+", default=DEFAULT_WEAPONS)
    parser.add_argument("--materials", nargs="+", default=DEFAULT_MATERIALS)
    args = parser.parse_args()
    generate(args.root, args.weapons, args.materials)


if __name__ == "__main__":
    main()
