"""Generate every material weapon from the material and weapon rows.

A row in foundry_materials and a row with a recipe_pattern in foundry_weapons are all it takes. Each pair gets its item,
recipe, weapon binding, goods row, item model and its name in the four languages. Stats and recipes follow the rows on
every run; art, bindings, goods rows and names that are there already are kept.

Steel longsword is calibrated to an iron sword: 6 total damage, 1.6 attacks/s
and 250 durability. Other damage and cooldowns use the #426 profile ratios;
material damage, cooldown and durability use the #235 material factors.
"""
import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NS = "foundry_settlements"
LOCALES = ("en_us", "de_de", "ar_sa", "tr_tr")
FACTORS = {"sharp": "melee_sharp_damage", "blunt": "melee_blunt_damage"}
# The shape a weapon without its own sprite borrows, as the Rust fallback rows do.
SHAPES = {"cut": "longsword", "stab": "spear"}


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write(path, value):
    newline = "\r\n" if path.is_file() and b"\r\n" in path.read_bytes() else "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline=newline)


def rows(folder):
    return {path.stem: read(path) for path in sorted(folder.glob("*.json"))}


def add_missing(path, entries):
    """Adds the keys an object file does not have yet."""
    document = read(path) if path.is_file() else {}
    missing = {key: value for key, value in entries.items() if key not in document}
    if missing:
        write(path, {**document, **missing})


def check_pattern(name, pattern):
    if (not isinstance(pattern, list) or not 1 <= len(pattern) <= 3
            or not all(isinstance(row, str) and len(row) == len(pattern[0]) and 1 <= len(row) <= 3 for row in pattern)
            or set(''.join(pattern)) - {'M', 'S', ' '}
            or not {'M', 'S'} <= set(''.join(pattern))
            or any(not row.strip() for row in pattern)
            or any(all(row[column] == ' ' for row in pattern) for column in range(len(pattern[0])))):
        raise SystemExit(f"Invalid recipe pattern for {name}")


def pick(kind, known, wanted):
    unknown = sorted(set(wanted or ()) - set(known))
    if unknown:
        raise SystemExit(f"No {kind} row for {', '.join(unknown)}")
    return {name: known[name] for name in (wanted or known)}


def title(name):
    return name.replace("_", " ").title()


def material_word(root, material, row, locale):
    """The material's word: its row's, else its item's name in that language, else its id."""
    if locale in row.get("names", {}):
        return row["names"][locale]
    for base in (root, ROOT):
        path = base / "assets" / NS / "lang" / f"{locale}.json"
        lang = read(path) if path.is_file() else {}
        for key in (f"material.{NS}.{material}", f"item.{NS}.{material}"):
            if key in lang:
                return lang[key]
    return title(material)


def names(root, made, locale):
    """The names of the `made` (material, weapon) pairs in `locale`."""
    words = {material: material_word(root, material, row, locale) for (material, _), (row, _) in made.items()}
    return {f"item.{NS}.{material}_{weapon}": profile.get("names", {}).get(locale, f"%s {title(weapon)}").replace("%s", words[material])
            for (material, weapon), (_, profile) in made.items()}


def add_bindings(folder, wanted):
    bound = {row["item"]: row["profile"] for rows_ in rows(folder).values() for row in rows_ if "item" in row}
    for item, profile in wanted.items():
        if bound.get(item, profile) != profile:
            raise SystemExit(f"{item} is bound to {bound[item]}, not to {profile}")
    missing = [{"item": item, "profile": profile} for item, profile in wanted.items() if item not in bound]
    if not missing:
        return
    path = folder / "art.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    text = path.read_text(encoding="utf-8").rstrip() if path.is_file() else "[]"
    kept = text[:-1].rstrip()
    added = ",\n".join(f'    {{\n        "item":  "{row["item"]}",\n        "profile":  "{row["profile"]}"\n    }}' for row in missing)
    path.write_text(f"{kept}{'' if kept == '[' else ','}\n{added}\n]\n", encoding="utf-8", newline="\n")


def item_definition(name, long):
    """The item's model; a `long` weapon shows its picture for the hand everywhere but where vanilla shows a spear's icon."""
    model = lambda path: {"type": "minecraft:model", "model": f"{NS}:item/{path}"}
    if not long:
        return {"model": model(name)}
    icon = {"when": ["gui", "ground", "fixed", "on_shelf"], "model": model(name)}
    return {"model": {"type": "minecraft:select", "property": "minecraft:display_context", "cases": [icon], "fallback": model(f"{name}_in_hand")}}


def has_texture(root, name):
    return any((base / "assets" / NS / "textures/item" / f"{name}.png").is_file() for base in (root, ROOT))


def texture(root, material, weapon, damage_type, ingredient):
    """The sprite the pair uses and the shape it is held as: its own, or the nearest drawn shape in the colours of the material's item."""
    folder = Path("assets") / NS / "textures/item"
    name = f"{material}_{weapon}"
    shape = weapon if (ROOT / folder / f"steel_{weapon}.png").is_file() else SHAPES.get(damage_type.split(":", 1)[1], "mace")
    if has_texture(root, name):
        return name, shape
    namespace, item = ingredient.split(":", 1)
    ingot = next((path for base in (root, ROOT) if (path := base / "assets" / namespace / "textures/item" / f"{item}.png").is_file()), None)
    if ingot is None:
        print(f"{name}: no sprite of {ingredient} to take colours from; it looks like the steel {shape}")
        return f"steel_{shape}", shape
    from PIL import Image
    sys.path.insert(0, str(ROOT / "tools"))
    import make_weapon_sprites as sprites
    out = root / folder / f"{name}.png"
    out.parent.mkdir(parents=True, exist_ok=True)
    sprite = sprites.weapon(shape, sprites.palette_from(Image.open(ingot)))
    sprite.save(out)
    if shape in sprites.LONG:
        sprites.in_hand(sprite, sprites.LONG[shape]).save(out.with_name(f"{name}_in_hand.png"))
    return name, shape


def generate(root, weapons=None, materials=None):
    data, assets = root / "data" / NS, root / "assets" / NS
    known = {name: row for name, row in rows(data / "foundry_weapons").items() if row.get("recipe_pattern")}
    for name, profile in known.items():
        check_pattern(name, profile["recipe_pattern"])
    shapes = [tuple(profile['recipe_pattern']) for profile in known.values()]
    if len(shapes) != len(set(shapes)):
        raise SystemExit("Weapon recipe patterns must be distinct")
    profiles = pick("weapon", known, weapons)
    factors = pick("material", rows(data / "foundry_materials"), materials)
    damage_types = {}
    for base in (ROOT / "data" / NS, data):
        for file in rows(base / "foundry_damage_types").values():
            damage_types.update(file)
    reference = read(ROOT / "data" / NS / "foundry_weapons/longsword.json")
    made, bindings, goods = {}, {}, {}
    for material, factor in sorted(factors.items()):
        ingredient = f"{NS}:{material}"
        if not (data / "sunrise/item" / f"{material}.json").is_file():
            if not factor.get("items"):
                raise SystemExit(f"No registered ingredient for {material}: {data / 'sunrise/item' / (material + '.json')}")
            ingredient = factor["items"][0]
        for weapon, profile in sorted(profiles.items()):
            name = f"{material}_{weapon}"
            item_id = f"{NS}:{name}"
            melee_factor = FACTORS.get(damage_types.get(profile["damage_type"], {}).get("armour"))
            if melee_factor is None:
                raise SystemExit(f"Unsupported damage type for {NS}:{weapon}: {profile['damage_type']}")
            damage = 6 * profile["damage"] / reference["damage"] * factor[melee_factor]
            speed = 1.6 * reference["cooldown_ticks"] / (profile["cooldown_ticks"] * factor["melee_cooldown"])
            durability = max(1, int(250 * factor["max_hp_factor"] + 0.5))
            modifiers = []
            for attribute, amount in (("attack_damage", damage - 1), ("attack_speed", speed - 4)):
                modifiers.append({"type": f"minecraft:{attribute}", "id": f"minecraft:base_{attribute}", "amount": round(amount, 6), "operation": "add_value", "slot": "mainhand"})
            write(data / "sunrise/item" / f"{name}.json", {"template": "minecraft:iron_sword", "components": {"minecraft:max_damage": durability, "minecraft:attribute_modifiers": modifiers, "!minecraft:repairable": {}}})
            write(data / "recipe" / f"{name}.json", {"type": "minecraft:crafting_shaped", "category": "equipment", "pattern": profile["recipe_pattern"], "key": {"M": ingredient, "S": "minecraft:stick"}, "result": {"id": item_id, "count": 1}})
            if not (assets / "models/item" / f"{name}.json").is_file():
                layer, shape = texture(root, material, weapon, profile["damage_type"], ingredient)
                # Held as the steel weapon of its shape is, with a longer picture in the hand if it has one.
                for view in ("", "_in_hand"):
                    if view and not has_texture(root, layer + view):
                        continue
                    held = read(ROOT / "assets" / NS / "models/item" / f"steel_{shape}{view}.json")
                    write(assets / "models/item" / f"{name}{view}.json", {**held, "textures": {"layer0": f"{NS}:item/{layer}{view}"}})
            if not (assets / "items" / f"{name}.json").is_file():
                write(assets / "items" / f"{name}.json", item_definition(name, (assets / "models/item" / f"{name}_in_hand.json").is_file()))
            made[material, weapon] = (factor, profile)
            bindings[item_id] = f"{NS}:{weapon}"
            goods[item_id] = {"material": f"{NS}:{material}", "units": float(''.join(profile["recipe_pattern"]).count('M'))}
    add_bindings(data / "foundry_weapon_bindings", bindings)
    add_missing(data / "foundry_goods/materials.json", goods)
    add_guard_weapons(data / "tags/item/guard_weapons.json", made)
    for locale in LOCALES:
        add_missing(assets / "lang" / f"{locale}.json", names(root, made, locale))


def add_guard_weapons(path, made):
    """A family guards prefer in steel they prefer in every material."""
    if not path.is_file():
        return
    tag = read(path)
    wanted = [f"{NS}:{material}_{weapon}" for material, weapon in made if f"{NS}:steel_{weapon}" in tag["values"]]
    missing = [item for item in wanted if item not in tag["values"]]
    if missing:
        tag["values"].extend(missing)
        write(path, tag)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--weapons", nargs="+", help="only these weapon rows (default: every row with a recipe_pattern)")
    parser.add_argument("--materials", nargs="+", help="only these material rows (default: every row)")
    args = parser.parse_args()
    generate(args.root, args.weapons, args.materials)


if __name__ == "__main__":
    main()
