"""DEF (#851): blocks, models, recipes, loot and shell sprites of the traps, turrets, mortar and cover.
Blocks reuse the game's and this mod's own textures; only the four shells are drawn here. Safe to run again.
Usage: python tools/make_defences.py"""
import json
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
STEEL, PLASTEEL = f"{NS}:block/steel_wall", f"{NS}:block/plasteel_wall"
MACHINE = f"{NS}:block/power_machine_steel"


def put(relative, value):
    path = os.path.join(ROOT, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def box(lo, hi, material):
    dims = {"north": (0, 1), "south": (0, 1), "east": (2, 1), "west": (2, 1), "up": (0, 2), "down": (0, 2)}
    faces = {side: {"texture": f"#{material}", "uv": [lo[u], 16 - hi[v] if v == 1 else lo[v], hi[u], 16 - lo[v] if v == 1 else hi[v]]}
             for side, (u, v) in dims.items()}
    return {"from": lo, "to": hi, "faces": faces}


def model(name, textures, elements):
    first = next(iter(textures.values()))
    put(f"assets/{NS}/models/block/{name}.json", {
        "parent": "minecraft:block/block", "textures": textures | {"particle": first}, "elements": elements})


def block(name, template, hardness, sounds, shape, solid, armed=None):
    """`armed`: the default of the block's `armed` state; None for a block without one."""
    data = {
        "template": template,
        "properties": {"hardness": hardness, "explosion_resistance": 6.0, "sounds": sounds, "occludes": False},
    }
    if armed is not None:
        data["state_properties"] = {"armed": {"type": "boolean"}}
        data["default_state"] = {"armed": "true" if armed else "false"}
    data["shapes"] = {"default": shape}
    data["collision_shapes"] = {"default": shape if solid else []}
    put(f"data/{NS}/sunrise/block/{name}.json", data)
    if armed is None:
        variants = {"": {"model": f"{NS}:block/{name}"}}
    else:
        variants = {"armed=false": {"model": f"{NS}:block/{name}"}, "armed=true": {"model": f"{NS}:block/{name}_armed"}}
    put(f"assets/{NS}/blockstates/{name}.json", {"variants": variants})
    shown = f"{name}_armed" if armed is not None else name
    put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{shown}"}})
    put(f"data/{NS}/loot_table/blocks/{name}.json", {
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                   "condition": {"type": "minecraft:survives_explosion"}}],
        "random_sequence": f"{NS}:blocks/{name}",
    })


def recipe(name, category, pattern, key, count=1):
    put(f"data/{NS}/recipe/{name}.json", {
        "type": "minecraft:crafting_shaped", "category": category, "pattern": pattern, "key": key,
        "result": {"id": f"{NS}:{name}", "count": count}})


def spikes():
    rows = {
        "wood": ("minecraft:oak_planks", 1.0, "minecraft:block/oak_planks", "minecraft:block/stripped_oak_log", "minecraft:stick", "#minecraft:planks"),
        "stone": ("minecraft:stone", 1.5, "minecraft:block/cobblestone", "minecraft:block/stone", "minecraft:flint", "minecraft:cobblestone"),
        "steel": ("minecraft:iron_block", 3.0, "minecraft:block/iron_block", STEEL, f"{NS}:steel", "minecraft:iron_ingot"),
        "plasteel": ("minecraft:iron_block", 4.0, STEEL, PLASTEEL, f"{NS}:plasteel", f"{NS}:steel"),
    }
    for metal, (template, hardness, plate, point, tip, base) in rows.items():
        name = f"{metal}_spike_trap"
        textures = {"plate": plate, "point": point}
        spots = [(x, z) for x in (2, 7, 12) for z in (2, 7, 12)]
        up = [part for x, z in spots for part in (box([x, 1, z], [x + 2, 6, z + 2], "point"), box([x + 0.5, 6, z + 0.5], [x + 1.5, 9, z + 1.5], "point"))]
        down = [box([x, 1, z], [x + 2, 1.5, z + 2], "point") for x, z in spots]
        model(f"{name}_armed", textures, [box([0, 0, 0], [16, 1, 16], "plate")] + up)
        model(name, textures, [box([0, 0, 0], [16, 1, 16], "plate")] + down)
        block(name, template, hardness, template, [[0, 0, 0, 1, 0.25, 1]], False, armed=True)
        recipe(name, "redstone", ["S S", "PPP"], {"S": tip, "P": base})


def mines():
    rows = {
        "blast": ("minecraft:block/tnt_side", "minecraft:flint"),
        "flame": ("minecraft:block/magma", "minecraft:coal"),
        "pulse": ("minecraft:block/redstone_block", "minecraft:copper_ingot"),
        "foam": ("minecraft:block/snow", "minecraft:glass_bottle"),
    }
    for kind, (mark, part) in rows.items():
        name = f"{kind}_mine_trap"
        textures = {"case": MACHINE, "mark": mark}
        case = [box([3, 0, 3], [13, 2, 13], "case")]
        model(name, textures, case + [box([6, 2, 6], [10, 2.5, 10], "case")])
        model(f"{name}_armed", textures, case + [box([5, 2, 5], [11, 3, 11], "mark")])
        block(name, "minecraft:iron_block", 1.5, "minecraft:iron_block", [[3 / 16, 0, 3 / 16, 13 / 16, 3 / 16, 13 / 16]], False, armed=False)
        recipe(name, "redstone", [" T ", "IXI"], {"T": "minecraft:stone_pressure_plate", "I": "minecraft:iron_ingot", "X": part})


def popper():
    textures = {"case": MACHINE, "tank": "minecraft:block/red_concrete", "mark": "minecraft:block/snow"}
    case = [box([3, 0, 3], [13, 2, 13], "case"), box([4, 2, 4], [12, 9, 12], "tank"), box([6, 9, 6], [10, 11, 10], "case")]
    model("quench_popper", textures, case)
    model("quench_popper_armed", textures, case + [box([5, 11, 5], [11, 12, 11], "mark")])
    shape = [[3 / 16, 0, 3 / 16, 13 / 16, 12 / 16, 13 / 16]]
    block("quench_popper", "minecraft:iron_block", 1.5, "minecraft:iron_block", shape, True, armed=False)
    recipe("quench_popper", "redstone", ["ITI", "IBI"], {"I": "minecraft:iron_ingot", "T": "minecraft:tripwire_hook", "B": "minecraft:bucket"})


def turrets():
    base = [box([2, 0, 2], [14, 3, 14], "base"), box([6, 3, 6], [10, 9, 10], "base")]
    shape = [[2 / 16, 0, 2 / 16, 14 / 16, 3 / 16, 14 / 16], [3 / 16, 3 / 16, 3 / 16, 13 / 16, 1, 13 / 16]]
    guns = {
        "sentry_turret": ({"base": MACHINE, "gun": STEEL}, [box([4, 9, 5], [12, 14, 13], "gun"), box([7, 11, 0], [9, 13, 5], "base")]),
        "heavy_autocannon": ({"base": STEEL, "gun": MACHINE}, [box([3, 8, 4], [13, 15, 14], "gun"), box([4, 10, 0], [6, 12, 4], "base"), box([10, 10, 0], [12, 12, 4], "base")]),
        "longshot_turret": ({"base": MACHINE, "gun": PLASTEEL}, [box([5, 9, 6], [11, 14, 16], "gun"), box([7, 11, 0], [9, 13, 6], "gun"), box([7, 14, 9], [9, 16, 13], "base")]),
    }
    for name, (textures, gun) in guns.items():
        model(name, textures, base + gun)
        block(name, "minecraft:iron_block", 5.0, "minecraft:iron_block", shape, True)
    steel = f"{NS}:steel"
    recipe("sentry_turret", "redstone", ["II ", "SRS", "SWS"], {"I": "minecraft:iron_ingot", "S": steel, "R": "minecraft:redstone_block", "W": f"{NS}:copper_cable_1x"})
    recipe("heavy_autocannon", "redstone", ["II ", "SPS", "SWS"], {"I": "minecraft:iron_block", "S": steel, "P": "minecraft:piston", "W": f"{NS}:copper_cable_4x"})
    recipe("longshot_turret", "redstone", ["PPP", "SRS", "SWS"], {"P": f"{NS}:plasteel", "S": steel, "R": "minecraft:redstone_block", "W": f"{NS}:gold_cable_4x"})


def mortar():
    textures = {"base": MACHINE, "tube": STEEL}
    tube = [box([5, 2, 5], [11, 6, 11], "tube"), box([5, 6, 4], [11, 10, 10], "tube"), box([5, 10, 3], [11, 15, 9], "tube")]
    model("siege_mortar", textures, [box([1, 0, 1], [15, 2, 15], "base")] + tube + [box([3, 2, 9], [5, 8, 11], "base"), box([11, 2, 9], [13, 8, 11], "base")])
    block("siege_mortar", "minecraft:iron_block", 5.0, "minecraft:iron_block", [[1 / 16, 0, 1 / 16, 15 / 16, 2 / 16, 15 / 16], [3 / 16, 2 / 16, 3 / 16, 13 / 16, 15 / 16, 11 / 16]], True)
    recipe("siege_mortar", "redstone", ["S S", "S S", "IBI"], {"S": f"{NS}:steel", "I": "minecraft:iron_ingot", "B": "minecraft:iron_block"})


def cover():
    bags = {"bag": "minecraft:block/sand", "dark": "minecraft:block/sandstone_bottom"}
    model("sandbag_barricade", bags, [
        box([0, 0, 1], [8, 4, 15], "bag"), box([8, 0, 1], [16, 4, 15], "dark"), box([0, 4, 2], [4, 8, 14], "dark"),
        box([4, 4, 2], [12, 8, 14], "bag"), box([12, 4, 2], [16, 8, 14], "dark"), box([1, 8, 3], [8, 12, 13], "bag"), box([8, 8, 3], [15, 12, 13], "dark")])
    block("sandbag_barricade", "minecraft:white_wool", 1.0, "minecraft:sand", [[0, 0, 1 / 16, 1, 12 / 16, 15 / 16]], True)
    recipe("sandbag_barricade", "building", ["SWS", "SSS"], {"S": "minecraft:sand", "W": "#minecraft:wool"}, 2)
    model("timber_barricade", {"plank": "minecraft:block/oak_planks", "post": "minecraft:block/oak_log"}, [
        box([1, 0, 5], [4, 14, 11], "post"), box([12, 0, 5], [15, 14, 11], "post"),
        box([0, 2, 6], [16, 6, 10], "plank"), box([0, 8, 6], [16, 12, 10], "plank")])
    block("timber_barricade", "minecraft:oak_planks", 2.0, "minecraft:oak_planks", [[0, 0, 5 / 16, 1, 14 / 16, 11 / 16]], True)
    recipe("timber_barricade", "building", ["SPS", "PPP"], {"S": "minecraft:stick", "P": "#minecraft:planks"}, 2)


def shell_sprite(name, band):
    """A stubby shell, lit from the top left, with a coloured band."""
    image = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    halves = {2: 1, 3: 2, 4: 2, 5: 3, 6: 3, 7: 3, 8: 3, 9: 3, 10: 3, 11: 3, 12: 2, 13: 3, 14: 3}
    for y, half in halves.items():
        for x in range(8 - half, 8 + half):
            colour = band if y in (6, 7) else (92, 96, 104) if y < 12 else (148, 116, 58)
            edge = x in (8 - half, 7 + half) or y in (2, 14)
            factor = 0.55 if edge else 1.3 - 0.13 * (x - 8 + half)
            image.putpixel((x, y), tuple(max(0, min(255, round(c * factor))) for c in colour) + (255,))
    path = os.path.join(ROOT, "assets", NS, "textures", "item", f"{name}.png")
    image.save(path)


def shells():
    bands = {"blast": (178, 44, 38), "flame": (226, 132, 36), "pulse": (62, 150, 214), "starfall": (232, 226, 160)}
    for kind, band in bands.items():
        name = f"{kind}_shell"
        shell_sprite(name, band)
        put(f"assets/{NS}/models/item/{name}.json", {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{name}"}})
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{name}"}})
        put(f"data/{NS}/sunrise/item/{name}.json", {"template": "minecraft:paper", "max_stack_size": 16})
    # The starfall shell is only traded for.
    for kind, charge in (("blast", "minecraft:gunpowder"), ("flame", "minecraft:fire_charge"), ("pulse", "minecraft:redstone")):
        recipe(f"{kind}_shell", "misc", [" I ", "CCC", "IGI"], {"I": "minecraft:iron_ingot", "C": charge, "G": "minecraft:gunpowder"} if kind != "blast"
               else {"I": "minecraft:iron_ingot", "C": charge, "G": "minecraft:flint"}, 2)


def damage_types():
    for name in ("spike_trap", "defence_blast", "turret_round", "turret_slug"):
        put(f"data/{NS}/damage_type/{name}.json", {"exhaustion": 0.1, "message_id": f"{NS}.{name}", "scaling": "never"})
    put("data/minecraft/tags/damage_type/bypasses_cooldown.json", {"replace": False, "values": [f"{NS}:turret_round", f"{NS}:turret_slug"]})
    put("data/minecraft/tags/damage_type/is_explosion.json", {"replace": False, "values": [f"{NS}:creeper_burst", f"{NS}:defence_blast"]})


if __name__ == "__main__":
    for part in (spikes, mines, popper, turrets, mortar, cover, shells, damage_types):
        part()
