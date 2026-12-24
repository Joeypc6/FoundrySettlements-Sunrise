"""Converts MineColonies' building blueprints (Structurize `.blueprint`, GPL-3.0, ldtteam) into Foundry
Settlements blueprints: every style's huts for Foundry's works, its town hall and residence, levels 1-5.

Blocks from Domum Ornamentum (the architect's cutter blocks MineColonies builds with) become the vanilla
block of their main material in the same shape (a shingle in oak planks: oak stairs; a timber frame:
Foundry's timber frame); MineColonies' own blocks become vanilla ones (a rack: a chest; a hut block: the
work's station). Each block keeps its block-state properties (facing, half, shape, ...), which the
builder sets after placing the item.

Output: `data/foundry_settlements/foundry_blueprints/<style>/<hut><level>.json`:
  {"size": [x, y, z], "anchor": [x, y, z], "palette": [[block, {props}, item], ...],
   "parts": base64 of five bytes per block: x, y, z, palette index (u16, little end)}  (parts in build order: solid blocks bottom-up, then the
   blocks that hang on others: torches, doors, carpets, ...)

Usage: python tools/import_blueprints.py [MINECOLONIES_SRC]
(it rewrites the output folder: run tools/make_prison.py after it, for Foundry's own prison)

       python tools/import_blueprints.py [MINECOLONIES_SRC] --add [style ...]
(H1/H1a: adds only the huts of NEW (below) to the output folder and its styles.json, in the given styles
or medievaloak, leaving every other file as it is)

       python tools/import_blueprints.py [MINECOLONIES_SRC] --h1-all [--keep N]
(H1-styles: adds the NEW huts of every style that has a source for them, writes each style's authors / desc /
icon / item / h1 into styles.json, copies the style icons to assets/.../textures/style/, prints raw MB per style
and the style ranking by complete hut stems. With --keep N only medievaloak and the N best styles get their huts
(the .smod size gate: the others are listed with "h1": false and fall back to medievaloak per building).)
"""

import base64
import collections
import glob
import json
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nbt  # noqa: E402
import blueprint_cells  # noqa: E402
import dining_tables  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_POS = [a for a in sys.argv[1:] if not a.startswith("--")]
SRC = _POS[0] if _POS else os.environ.get("MINECOLONIES_SRC", "../minecolonies")
BLUEPRINTS = os.path.join(SRC, "src/main/resources/blueprints/minecolonies")
OUT = os.path.join(ROOT, "data", "foundry_settlements", "foundry_blueprints")
TIMBER_FRAME = "foundry_settlements:timber_frame"

# MineColonies hut -> Foundry work (Work::name); the town hall and residence are their own.
HUTS = {
    "builder": "build", "farmer": "farm", "miner": "mine", "deliveryman": "haul", "blacksmith": "smith",
    "cook": "cook", "guardtower": "guard", "hospital": "doctor", "lumberjack": "lumber", "library": "research",
    "cowboy": "ranch", "mechanic": "operate", "townhall": "townhall", "residence": "residence",
    # The colony sim's work types (WK1), in the nearest MineColonies hut.
    "concretemixer": "firefight", "archery": "hunt", "composter": "clean", "dyer": "tailor", "sawmill": "craft",
    "stonemason": "art",
}
# H1/H1a: MineColonies' other huts, each its own building (core/building.rs EXTRA): blueprint stem -> building id.
# The building's files are `<style>/<id><level>.json`, its hut block `foundry_settlements:hut_<id>`. The work
# column a building belongs to is in core/building.rs; the blueprint of the kitchen hut is MineColonies'
# `cookery`. (`fisherman` is the new Fish work's own hut: id `fish`.)
NEW = {
    "baker": "baker", "cookery": "kitchen", "kitchen": "kitchen", "crusher": "crusher", "sifter": "sifter",
    "smeltery": "smeltery", "stonesmeltery": "stonesmeltery", "glassblower": "glassblower", "fletcher": "fletcher",
    "concretemixer": "concretemixer", "chickenherder": "chickenherder", "swineherder": "swineherder",
    "shepherd": "shepherd", "rabbithutch": "rabbithutch", "beekeeper": "beekeeper", "stable": "stable",
    "plantation": "plantation", "florist": "florist", "barracks": "barracks", "barrackstower": "barrackstower",
    "gatehouse": "gatehouse", "combatacademy": "combatacademy", "university": "university", "school": "school",
    "enchanter": "enchanter", "mysticalsite": "mysticalsite", "alchemist": "alchemist", "warehouse": "warehouse",
    "netherworker": "netherworker", "graveyard": "graveyard", "tavern": "tavern", "fisherman": "fish",
    # #688: level 1 only; tools/make_quarry.py also draws the large one and the medieval oak fallback.
    "simplequarry": "quarry", "mediumquarry": "mediumquarry",
}
# MineColonies' quarry hut blocks, which are not named blockhut<name>.
QUARRY_BLOCKS = ("minecolonies:simplequarry", "minecolonies:mediumquarry")
# MineColonies' hut blocks (blockhut<name>) of those, by building id (the anchor of a building).
BLOCK_HUTS = {"kitchen": "kitchen", "fish": "fisherman"}

# Foundry's station block for each work (core::blueprint::station_block).
STATIONS = {
    "build": "minecraft:crafting_table", "farm": "minecraft:composter", "mine": "minecraft:stonecutter",
    "haul": "minecraft:barrel", "smith": "minecraft:blast_furnace", "cook": "minecraft:smoker",
    "guard": "minecraft:target", "doctor": "minecraft:brewing_stand", "lumber": "minecraft:fletching_table",
    "research": "minecraft:lectern", "ranch": "minecraft:hay_block", "operate": "minecraft:smithing_table",
    "firefight": "minecraft:bell", "hunt": "minecraft:campfire", "clean": "minecraft:cauldron",
    "tailor": "minecraft:loom", "craft": "minecraft:crafter", "art": "minecraft:cartography_table",
    "townhall": "minecraft:lectern", "residence": None, "fish": "minecraft:grindstone",
}
FALLBACK_STYLE = "medievaloak"

WOODS = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "bamboo", "crimson", "warped"]
STAIRS = set(WOODS) | {
    "bamboo_mosaic", "stone", "cobblestone", "mossy_cobblestone", "stone_brick", "mossy_stone_brick", "sandstone",
    "smooth_sandstone", "red_sandstone", "smooth_red_sandstone", "brick", "nether_brick", "red_nether_brick", "quartz",
    "smooth_quartz", "purpur", "prismarine", "prismarine_brick", "dark_prismarine", "granite", "polished_granite",
    "diorite", "polished_diorite", "andesite", "polished_andesite", "end_stone_brick", "blackstone",
    "polished_blackstone", "polished_blackstone_brick", "cobbled_deepslate", "polished_deepslate", "deepslate_brick",
    "deepslate_tile", "mud_brick", "tuff", "polished_tuff", "tuff_brick", "cut_copper", "exposed_cut_copper",
    "weathered_cut_copper", "oxidized_cut_copper"}
SLABS = STAIRS | {"smooth_stone", "cut_sandstone", "cut_red_sandstone"}
WALLS = {"cobblestone", "mossy_cobblestone", "brick", "prismarine", "red_sandstone", "mossy_stone_brick", "granite",
         "stone_brick", "mud_brick", "nether_brick", "andesite", "red_nether_brick", "sandstone", "end_stone_brick",
         "diorite", "blackstone", "polished_blackstone", "polished_blackstone_brick", "cobbled_deepslate",
         "polished_deepslate", "deepslate_brick", "deepslate_tile", "tuff", "polished_tuff", "tuff_brick"}
# Domum Ornamentum's own materials -> the nearest vanilla block.
DO_MATERIALS = {
    "beige_bricks": "minecraft:smooth_sandstone", "beige_stone_bricks": "minecraft:cut_sandstone",
    "cream_bricks": "minecraft:smooth_sandstone", "cream_stone_bricks": "minecraft:cut_sandstone",
    "sand_bricks": "minecraft:sandstone", "sand_stone_bricks": "minecraft:cut_sandstone",
    "brown_bricks": "minecraft:bricks", "brown_stone_bricks": "minecraft:mud_bricks",
    "roan_bricks": "minecraft:bricks", "roan_stone_bricks": "minecraft:granite",
    "dark_brick": "minecraft:deepslate_bricks", "black_brick": "minecraft:deepslate_bricks",
    "gray_brick": "minecraft:stone_bricks", "light_gray_brick": "minecraft:stone_bricks",
    "white_brick": "minecraft:smooth_quartz", "red_brick": "minecraft:bricks", "wheat": "minecraft:hay_block",
    "cactus": "minecraft:cactus", "bamboo": "minecraft:bamboo_planks",
}


def base_of(material):
    """`minecraft:oak_planks` -> `oak`, `minecraft:stone_bricks` -> `stone_brick`: the stem shapes take."""
    name = material.split(":")[1]
    for w in WOODS:
        if name in (f"{w}_planks", f"{w}_log", f"stripped_{w}_log", f"{w}_wood", f"stripped_{w}_wood", f"{w}_stem", f"{w}_hyphae"):
            return w
    if name.endswith("_bricks"):
        return name[:-1]
    if name.endswith("_tiles"):
        return name[:-1]
    if name == "bricks":
        return "brick"
    if name in ("quartz_block",):
        return "quartz"
    if name in ("purpur_block",):
        return "purpur"
    return name


def vanilla_material(m):
    """A textureData value as a vanilla block id."""
    ns, name = m.split(":")
    if ns == "minecraft":
        return m
    name = name.removesuffix("_extra")
    if name in DO_MATERIALS:
        return DO_MATERIALS[name]
    for stem in DO_MATERIALS:
        if name.startswith(stem):
            return DO_MATERIALS[stem]
    return f"minecraft:{name}"


def wood_of(material, default="oak"):
    b = base_of(material)
    return b if b in WOODS else default


def shaped(material, shape):
    """The vanilla block of `shape` (stairs, slab, wall, fence, fence_gate, door, trapdoor) in `material`."""
    b = base_of(material)
    if shape in ("fence", "fence_gate", "door", "trapdoor", "button", "pressure_plate"):
        if b in WOODS:
            return f"minecraft:{b}_{shape}"
        if shape == "fence":
            return f"minecraft:{b}_wall" if b in WALLS else "minecraft:nether_brick_fence" if "brick" in b else "minecraft:oak_fence"
        if shape in ("door", "trapdoor") and ("iron" in b or "copper" in b):
            return f"minecraft:iron_{shape}"
        return f"minecraft:spruce_{shape}" if shape != "fence_gate" else "minecraft:oak_fence_gate"
    table = {"stairs": STAIRS, "slab": SLABS, "wall": WALLS}[shape]
    if b in table:
        return f"minecraft:{b}_{shape}"
    for fam, sub in (("terracotta", "brick"), ("concrete", "stone_brick"), ("wool", "oak"), ("glass", "quartz"),
                     ("sandstone", "sandstone"), ("deepslate", "deepslate_brick"), ("stone", "stone_brick"),
                     ("copper", "cut_copper"), ("quartz", "quartz"), ("gold", "smooth_sandstone"), ("iron", "smooth_quartz")):
        if fam in b and sub in table:
            return f"minecraft:{sub}_{shape}"
    return f"minecraft:{'cobblestone' if shape == 'wall' else 'stone_brick'}_{shape}"


def keep(props, *names):
    return {k: v for k, v in props.items() if k in names}


STAIR_PROPS = ("facing", "half", "shape")
DOOR_PROPS = ("facing", "half", "hinge", "open")
TRAP_PROPS = ("facing", "half", "open")
SIDES = ("north", "south", "east", "west")

FRAMED = {"framed", "one_crossed_lr", "one_crossed_rl", "double_crossed", "side_framed", "side_framed_horizontal",
          "down_gated", "up_gated", "dynamic_timberframe", "horizontal_plain"}
LIGHTS = {"fancy_light", "center_light", "crossed_light", "framed_light", "horizontal_light", "four_light"}


def convert(name, props, tex):
    """One palette entry -> (block, props) or None to skip. `tex` is the block's textureData values."""
    ns, path = name.split(":")
    main = vanilla_material(tex.get("minecraft:block/oak_planks") or next(iter(tex.values()), "minecraft:oak_planks"))
    if ns == "minecraft":
        if path in ("dirt_path", "farmland"):
            return "minecraft:dirt", {}  # placed as dirt; paths and fields are made with tools
        if any(k in path for k in ("fence", "pane", "iron_bars")) and "gate" not in path or (path.endswith("_wall") and "wall_" not in path) or path in ("redstone_wire", "tripwire"):
            props = {k: v for k, v in props.items() if k not in ("north", "south", "east", "west", "up")}  # the game connects them
        if path in ("jigsaw", "structure_block", "command_block", "chain_command_block", "repeating_command_block", "barrier", "light", "test_block", "test_instance_block",
                    "air", "cave_air", "void_air", "structure_void", "moving_piston", "piston_head", "bubble_column", "fire", "soul_fire", "water", "lava"):
            return None
        return name, props
    if ns == "structurize":
        return None  # substitution blocks: keep what the ground has
    if ns == "multipiston":
        return None
    if ns == "minecolonies":
        if path.startswith("blockhut"):
            hut = path[len("blockhut"):]
            work = HUTS.get(hut)
            station = STATIONS.get(work) if work else None
            return (station, {}) if station else None
        if path in ("blockminecoloniesrack", "blockstash"):
            return "minecraft:chest", keep(props, "facing")
        if path == "colony_wall_banner":
            return "minecraft:white_wall_banner", keep(props, "facing")
        if path == "colony_banner":
            return "minecraft:white_banner", keep(props, "rotation")
        if path == "gate_wood":
            return "minecraft:oak_door", keep(props, *DOOR_PROPS)
        if path == "gate_iron":
            return "minecraft:iron_door", keep(props, *DOOR_PROPS)
        if path == "composted_dirt":
            return "minecraft:dirt", {}
        if path == "barrel_block":
            return "minecraft:composter", {}
        return None  # decoration controllers, waypoints, graves, construction tape
    if ns == "domum_ornamentum":
        if path in ("shingle", "vanilla_stairs_compat", "dark_brick_stair"):
            mat = "minecraft:deepslate_bricks" if path == "dark_brick_stair" else main
            return shaped(mat, "stairs"), keep(props, *STAIR_PROPS)
        if path in ("shingle_slab", "shingle_flat", "shingle_flat_lower"):
            return shaped(main, "slab"), {"type": "top" if props.get("half") == "top" else "bottom"}
        if path == "vanilla_slab_compat":
            return shaped(main, "slab"), keep(props, "type")
        if path == "vanilla_wall_compat":
            return shaped(main, "wall"), {}
        if path in ("vanilla_fence_compat", "post"):
            return shaped(main, "fence"), {}
        if path == "vanilla_fence_gate_compat":
            return shaped(main, "fence_gate"), keep(props, "facing", "open", "in_wall")
        if path in ("fancy_door", "vanilla_doors_compat"):
            return shaped(main, "door"), keep(props, *DOOR_PROPS)
        if path in ("fancy_trapdoors", "vanilla_trapdoors_compat", "panel"):
            return shaped(main, "trapdoor"), keep(props, *TRAP_PROPS)
        if path in FRAMED:
            return TIMBER_FRAME, {}
        if path in ("plain", "squarepillar", "blockpillar"):
            return main, {}
        if path in ("blockpaperwall", "blocktiledpaperwall"):
            return "minecraft:glass_pane", {}
        if path.startswith("blockbarreldeco"):
            return "minecraft:barrel", {"facing": "up" if "standing" in path else props.get("facing", "north")}
        if path in LIGHTS:
            light = tex.get("minecraft:block/glowstone")
            return (vanilla_material(light) if light else "minecraft:glowstone"), {}
        if path.endswith("_floating_carpet"):
            return f"minecraft:{path[:-len('_floating_carpet')]}_carpet", {}
        if path == "architectscutter":
            return "minecraft:stonecutter", keep(props, "facing")
        if path.endswith("_extra"):
            return vanilla_material(name), {}
        return vanilla_material(name), {}
    return None


# Blocks that hang on, stand on or fill in after the solid shell (MineColonies places them last).
LATE = ("torch", "lantern", "door", "ladder", "button", "lever", "sign", "banner", "carpet", "pressure_plate", "rail",
        "flower", "sapling", "vine", "bed", "trapdoor", "head", "skull", "candle", "bell", "pot", "cake",
        "gate", "tripwire", "repeater", "comparator", "redstone_wire",
        "short_grass", "tall_grass", "fern", "bush", "lily", "mushroom", "dandelion", "poppy", "tulip", "orchid", "allium", "bluet", "daisy",
        "cornflower", "lilac", "rose", "peony", "wheat", "carrots", "potatoes", "beetroots", "melon_stem",
        "pumpkin_stem", "sugar_cane", "cactus", "cocoa", "campfire", "anvil", "brewing_stand", "cauldron", "lectern")

# Block -> the item that places it (None: placed by another part, or not placeable by hand).
ITEM_EXCEPTIONS = {
    "minecraft:wall_torch": "minecraft:torch", "minecraft:soul_wall_torch": "minecraft:soul_torch",
    "minecraft:redstone_wall_torch": "minecraft:redstone_torch", "minecraft:redstone_wire": "minecraft:redstone",
    "minecraft:wheat": "minecraft:wheat_seeds", "minecraft:carrots": "minecraft:carrot",
    "minecraft:potatoes": "minecraft:potato", "minecraft:beetroots": "minecraft:beetroot_seeds",
    "minecraft:tripwire": "minecraft:string", "minecraft:cocoa": "minecraft:cocoa_beans",
    "minecraft:sweet_berry_bush": "minecraft:sweet_berries", "minecraft:melon_stem": "minecraft:melon_seeds",
    "minecraft:pumpkin_stem": "minecraft:pumpkin_seeds", "minecraft:attached_melon_stem": None,
    "minecraft:attached_pumpkin_stem": None, "minecraft:farmland": "minecraft:dirt", "minecraft:dirt_path": "minecraft:dirt",
    "minecraft:frosted_ice": None, "minecraft:spawner": None, "minecraft:budding_amethyst": None,
    "minecraft:infested_stone": None, "minecraft:reinforced_deepslate": None,
}


def item_of(block, props):
    if block in ITEM_EXCEPTIONS:
        return ITEM_EXCEPTIONS[block]
    path = block.split(":")[1]
    if props.get("half") in ("upper",) or props.get("part") == "head":
        return None  # the lower half / foot places both
    if path.startswith("potted_"):
        return "minecraft:flower_pot"
    for wall, item in (("_wall_hanging_sign", "_hanging_sign"), ("_wall_sign", "_sign"), ("_wall_banner", "_banner"),
                       ("_wall_head", "_head"), ("_wall_skull", "_skull"), ("_wall_fan", "_fan")):
        if path.endswith(wall):
            return block[: -len(wall)] + item
    return block


def late(block):
    path = block.split(":")[1]
    # Posts and walls (fences, walls, panes, bars, chains) hold up what's above: built in order, not late.
    return path == "snow" or any(k in path for k in LATE)


def read_blueprint(path):
    b = nbt.read(path)
    sx, sy, sz = b["size_x"], b["size_y"], b["size_z"]
    shorts = []
    for v in b["blocks"]:
        v &= 0xFFFFFFFF
        shorts.append(v >> 16)
        shorts.append(v & 0xFFFF)
    tex = {}
    for t in b.get("tile_entities", []):
        if "textureData" in t:
            tex[(t["x"], t["y"], t["z"])] = t["textureData"]
    off = b.get("optional_data", {}).get("structurize", {}).get("primary_offset", {"x": 0, "y": 0, "z": 0})
    return b, (sx, sy, sz), shorts, tex, [off["x"], off["y"], off["z"]]


# The building's own hut block (at its anchor) stays a hut block: Foundry's (tools/import_huts.py), which
# opens the hut's menu. Foundry's hut blocks face the other way to MineColonies' (glazed terracotta's
# placement), so the facing is turned around.
OPPOSITE = {"north": "south", "south": "north", "east": "west", "west": "east"}


def own_hut_block(work):
    return {"townhall": "foundry_settlements:town_hall", "residence": "foundry_settlements:hut_residence"}.get(work, f"foundry_settlements:hut_{work}")


# MineColonies' named graves are left empty by its builder (NamedGravePlacementHandler): the blueprint keeps
# their positions and facing (0 south, 1 west, 2 north, 3 east), and the Undertaker lays the stones.
NAMED_GRAVE = "minecolonies:blockminecoloniesnamedgrave"
FACINGS = ["south", "west", "north", "east"]


def grave_spots(b, size, shorts):
    sx, sy, sz = size
    spots = []
    for i, p in enumerate(shorts[: sx * sy * sz]):
        entry = b["palette"][p]
        if entry["Name"] == NAMED_GRAVE:
            facing = FACINGS.index(entry.get("Properties", {}).get("facing", "north"))
            spots.append([i % sx, i // (sz * sx), i // sx % sz, facing])
    return spots


def convert_blueprint(path, stats, work=None):
    b, (sx, sy, sz), shorts, tex, anchor = read_blueprint(path)
    palette, index = [], {}
    early, later = [], []
    for y in range(sy):
        for z in range(sz):
            for x in range(sx):
                i = y * sz * sx + z * sx + x
                if i >= len(shorts):
                    continue
                entry = b["palette"][shorts[i]]
                name, props = entry["Name"], dict(entry.get("Properties", {}))
                props.pop("waterlogged", None)
                if work and [x, y, z] == anchor and (name.startswith("minecolonies:blockhut") or name in QUARRY_BLOCKS):
                    hut = own_hut_block(work)
                    hp = {"facing": OPPOSITE.get(props.get("facing", "north"), "north")}
                    key = (hut, json.dumps(hp, sort_keys=True), hut)
                    if key not in index:
                        index[key] = len(palette)
                        palette.append([hut, hp, hut])
                    early.append((x, y, z, index[key]))
                    stats["hut blocks"] += 1
                    continue
                got = convert(name, props, tex.get((x, y, z), {}))
                if not got:
                    stats["skipped:" + name] += 1
                    continue
                block, props = got
                if block.startswith("minecraft:") and block[10:] not in VANILLA:
                    stats["unknown:" + block] += 1
                    block, props = real_block(block[10:], props)
                item = item_of(block, props)
                if item is None:
                    stats["no item:" + block] += 1
                    continue
                key = (block, json.dumps(props, sort_keys=True), item)
                if key not in index:
                    index[key] = len(palette)
                    palette.append([block, props, item])
                (later if late(block) else early).append((x, y, z, index[key]))
                stats["blocks"] += 1
    palette, early, later, tables = dining_tables.apply((os.path.basename(path), work), palette, early, later)
    stats["dining tables"] += tables  # RM1-dining: prints per name family in the summary
    raw = bytearray()
    for x, y, z, i in early + later:
        raw += bytes([x, y, z]) + i.to_bytes(2, "little")
    parts = base64.b64encode(bytes(raw)).decode()
    out = {"size": [sx, sy, sz], "anchor": anchor, "palette": palette, "parts": parts}
    spots = grave_spots(b, (sx, sy, sz), shorts)
    if spots:
        out["graves"] = spots
    out["cells"] = blueprint_cells.mask(b)
    return out


# Every vanilla block id, from the game's own blockstates (jigsaws, markers and made-up ids never reach a building).
RESOURCES = os.environ.get("SUNRISE_RESOURCES", "")
VANILLA = {f[:-5] for f in os.listdir(os.path.join(RESOURCES, "assets/minecraft/blockstates")) if f.endswith(".json")}


RENAMED = {"grass": "short_grass", "chain": "iron_chain", "green_cobblestone": "mossy_cobblestone"}
COLOURS = ("light_blue", "light_gray", "white", "orange", "magenta", "yellow", "lime", "pink", "gray", "cyan", "purple", "blue", "brown", "green", "red", "black")


def real_block(path, props):
    """A block id that isn't one (old names, Domum Ornamentum's dyed materials) as the nearest vanilla block."""
    if path in RENAMED:
        return "minecraft:" + RENAMED[path], props
    base = path
    for c in COLOURS:
        if base.startswith(c + "_"):
            base = base[len(c) + 1:]
            break
    for b in (base, base + "s"):
        if b in VANILLA:
            return "minecraft:" + b, {}
    return "minecraft:stone_bricks", {}


def style_stems(style):
    """The distinct hut stems (base HUTS + NEW) of `style` that have all levels 1-5 in the source."""
    n = 0
    for hut in list(HUTS) + list(NEW):
        if all(glob.glob(os.path.join(BLUEPRINTS, style, "**", f"{hut}{lv}.blueprint"), recursive=True) for lv in range(1, 6)):
            n += 1
    return n


def h1_all():
    keep = int(sys.argv[sys.argv.index("--keep") + 1]) if "--keep" in sys.argv else None
    all_styles = sorted(s for s in os.listdir(BLUEPRINTS) if os.path.isdir(os.path.join(BLUEPRINTS, s)) and s != "template")
    ranking = sorted(((style_stems(s), s) for s in all_styles if s != FALLBACK_STYLE), key=lambda t: (-t[0], t[1]))
    print("style ranking (complete hut stems among base + NEW):")
    for n, s in ranking:
        print(f"  {n:3d} {s}")
    print(f"  {style_stems(FALLBACK_STYLE):3d} {FALLBACK_STYLE} (always)")
    chosen = set(all_styles) if keep is None else {FALLBACK_STYLE} | {s for _, s in ranking[:keep]}
    with open(os.path.join(OUT, "styles.json"), encoding="utf-8") as f:
        doc = json.load(f)
    index = doc["styles"]
    stats = collections.Counter()
    icon_dir = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "style")
    os.makedirs(icon_dir, exist_ok=True)
    mb = {}
    for style in all_styles:
        index.setdefault(style, {})
        written = 0
        blocks = collections.Counter()
        if style in chosen and style != FALLBACK_STYLE:
            for hut, work in NEW.items():
                for level in range(1, 6):
                    found = glob.glob(os.path.join(BLUEPRINTS, style, "**", f"{hut}{level}.blueprint"), recursive=True)
                    if not found:
                        continue
                    bp = convert_blueprint(found[0], stats, work)
                    out = os.path.join(OUT, style, f"{work}{level}.json")
                    os.makedirs(os.path.dirname(out), exist_ok=True)
                    text = json.dumps(bp, separators=(",", ":"))
                    written += len(text)
                    with open(out, "w", encoding="utf-8", newline="\n") as f:
                        f.write(text)
                    index[style].setdefault(work, [])
                    if level not in index[style][work]:
                        index[style][work].append(level)
        elif style != FALLBACK_STYLE:
            # dropped by the size gate: no NEW file ships, the base 20 stay
            for work in NEW.values():
                index[style].pop(work, None)
                for level in range(1, 6):
                    p = os.path.join(OUT, style, f"{work}{level}.json")
                    if os.path.exists(p):
                        os.remove(p)
        mb[style] = written
        # The style's most frequent non-air, non-Foundry block as its menu item: read from every file it has.
        for work, levels in index[style].items():
            if not isinstance(levels, list):
                continue
            for level in levels:
                p = os.path.join(OUT, style, f"{work}{level}.json")
                if not os.path.exists(p):
                    continue
                with open(p, encoding="utf-8") as f:
                    bp = json.load(f)
                raw = base64.b64decode(bp["parts"])
                per = collections.Counter(int.from_bytes(raw[i + 3:i + 5], "little") for i in range(0, len(raw), 5))
                for idx, n in per.items():
                    name, _props, item = bp["palette"][idx]
                    if name.startswith("minecraft:") and not name.endswith("air") and item and name[10:] in VANILLA:
                        blocks[(name, item)] += n
        pack = json.load(open(os.path.join(BLUEPRINTS, style, "pack.json"), encoding="utf-8"))
        index[style]["authors"] = pack["authors"]
        index[style]["desc"] = pack["desc"]
        index[style]["name"] = pack["name"]
        index[style]["icon"] = f"style/{style}.png"
        index[style]["item"] = blocks.most_common(1)[0][0][1] if blocks else "minecraft:oak_planks"
        index[style]["h1"] = style in chosen
        shutil.copyfile(os.path.join(BLUEPRINTS, style, pack["icon"]), os.path.join(icon_dir, f"{style}.png"))
    doc["styles"] = {s: index[s] for s in sorted(index)}
    with open(os.path.join(OUT, "styles.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(doc, f, indent=1)
    print("raw MB per style (new H1 files):")
    for s in all_styles:
        print(f"  {mb[s] / 1e6:6.2f} {s}{'' if s in chosen else '  (dropped)'}")
    print(f"total new raw MB {sum(mb.values()) / 1e6:.1f}, {stats['blocks']} blocks")
    for k, v in stats.most_common(40):
        if k not in ("blocks", "hut blocks"):
            print(v, k)


def main():
    if "--h1-all" in sys.argv:
        return h1_all()
    argv = [a for a in sys.argv[1:] if a != "--add"]
    add = "--add" in sys.argv
    stats = collections.Counter()
    styles = sorted(s for s in os.listdir(BLUEPRINTS) if os.path.isdir(os.path.join(BLUEPRINTS, s)) and s != "template")
    index = {}
    if add:
        styles = [s for s in argv[1:] if s in styles] or [FALLBACK_STYLE]
        with open(os.path.join(OUT, "styles.json"), encoding="utf-8") as f:
            index = json.load(f)["styles"]
    else:
        shutil.rmtree(OUT, ignore_errors=True)
    total = 0
    for style in styles:
        index.setdefault(style, {})
        # The concrete mixer is both Foundry's firefighting hut (an older id) and a craft hut of its own.
        for hut, work in (list(NEW.items()) if add else list(HUTS.items()) + list(NEW.items())):
            index[style].setdefault(work, [])
            for level in range(1, 6):
                found = glob.glob(os.path.join(BLUEPRINTS, style, "**", f"{hut}{level}.blueprint"), recursive=True)
                if not found:
                    continue
                bp = convert_blueprint(found[0], stats, work)
                out = os.path.join(OUT, style, f"{work}{level}.json")
                os.makedirs(os.path.dirname(out), exist_ok=True)
                text = json.dumps(bp, separators=(",", ":"))
                total += len(text)
                with open(out, "w", encoding="utf-8", newline="\n") as f:
                    f.write(text)
                if level not in index[style][work]:
                    index[style][work].append(level)
    index = {s: {b: lv for b, lv in bs.items() if lv} for s, bs in index.items()}
    with open(os.path.join(OUT, "styles.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({"source": "MineColonies (ldtteam, GPL-3.0) blueprints", "fallback": FALLBACK_STYLE, "styles": index}, f, indent=1)
    print(f"{len(styles)} styles, {total / 1e6:.1f} MB, {stats['blocks']} blocks, {stats['hut blocks']} hut blocks")
    for k, v in stats.most_common(40):
        if k != "blocks":
            print(v, k)


if __name__ == "__main__":
    main()
