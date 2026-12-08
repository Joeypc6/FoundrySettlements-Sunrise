"""Imports MineColonies' world-generated abandoned colonies, camps and pirate ships (GPL-3.0, ldtteam) as
Foundry Settlements structures.

Copies MineColonies' `worldgen/{structure,structure_set,template_pool,processor_list}`, its biome tags
and its structure templates (`structures/<style>/*.nbt`) into `data/foundry_settlements/`, with every
`minecolonies:` id in the `foundry_settlements` namespace, in the form the game (26.3) reads:

- Structures: MineColonies' own `minecolonies:empty_colony` type becomes vanilla's `minecraft:jigsaw`
  (the start projected to the surface, as the colony type found its start on the first free block;
  the cave-dwelling Nether colony starts at a fixed height, as a bastion does). Spawn entries' old
  `minCount`/`maxCount` become a `count` range; fields 26.3 dropped (`adapt_noise`) go.
- Biome tags: entries that don't exist in 26.3 (Forge's `#forge:*` tags, removed biomes) are dropped.
- Processor lists: rules matching MineColonies' placeholder blocks are baked into the templates
  (below) and dropped; `block_ignore` of placeholders goes (the template no longer holds them);
  block states are written as 26.3 writes them (`"id"`, `"properties"`).
- Templates: the palette only holds blocks that exist, through tools/import_blueprints.py's
  conversion (Domum Ornamentum blocks as the vanilla shape of their material, MineColonies' racks as
  chests, ...); the hut blocks become Foundry's own (`foundry_settlements:town_hall`, `hut_<work>`), which
  do nothing when a structure places them (they act on `set_placed_by`, a player placing one).
  Structurize's placeholders: `blocksubstitution`, `blocktagsubstitution` and waypoints are left out
  (the ground stays, as the processors' block_ignore did); `blocksolidsubstitution` becomes the block
  the template's processor list turned it into (dirt, sand, terracotta, ...), `blockfluidsubstitution`
  water. Jigsaws stay (their pools renamed; Desert Oasis' jigsaws that name pools MineColonies never
  made, `fundamentals/roads` and the like, lead to `desertoasis/roads`; a pool element whose template
  MineColonies doesn't ship is dropped). Block entities keep only what 26.3 reads unchanged: loot
  tables, simple chest items, spawner mobs (MineColonies' camp raiders as Foundry's 15 raider types).

Usage: python tools/import_worldgen.py [MINECOLONIES_SRC]
"""

import collections
import glob
import json
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nbt  # noqa: E402
import import_blueprints as bp  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("MINECOLONIES_SRC", "../minecolonies")
MC_DATA = os.path.join(SRC, "src/main/resources/data/minecolonies")
MC_GEN_TAGS = os.path.join(SRC, "src/datagen/generated/minecolonies/data/minecolonies/tags/worldgen/biome")
OUT = os.path.join(ROOT, "data", "foundry_settlements")
NS = "foundry_settlements"
GAME = os.path.join(bp.RESOURCES, "data/minecraft")
DATA_VERSION = 5023  # 26.3's, as its own templates carry

# Every folder this tool writes (cleared first, so a rerun leaves nothing stale).
OUT_DIRS = ["worldgen/structure", "worldgen/structure_set", "worldgen/template_pool", "worldgen/processor_list",
            "tags/worldgen/biome", "structure"]

FOUNDRY_BLOCKS = {f"{NS}:{f[:-5]}" for f in os.listdir(os.path.join(ROOT, "assets", NS, "blockstates")) if f.endswith(".json")}
BIOMES = {f"minecraft:{f[:-5]}" for f in os.listdir(os.path.join(GAME, "worldgen/biome"))}
BIOME_TAGS = {"#minecraft:" + os.path.relpath(p, os.path.join(GAME, "tags/worldgen/biome"))[:-5].replace(os.sep, "/")
              for p in glob.glob(os.path.join(GAME, "tags/worldgen/biome/**/*.json"), recursive=True)}
LOOT_TABLES = {"minecraft:" + os.path.relpath(p, os.path.join(GAME, "loot_table"))[:-5].replace(os.sep, "/")
               for p in glob.glob(os.path.join(GAME, "loot_table/**/*.json"), recursive=True)}
ITEMS = set(json.load(open(os.path.join(bp.RESOURCES, "items.json"), encoding="utf-8"))) if os.path.exists(os.path.join(bp.RESOURCES, "items.json")) else None

# Blocks a template needs that have no blockstate file of their own (they don't render).
TECHNICAL = {"air", "cave_air", "void_air", "structure_void", "jigsaw", "structure_block", "barrier", "light", "moving_piston"}

# MineColonies' hut blocks in the structures -> Foundry's. The huts Foundry has no work for become the
# vanilla block nearest their use.
HUT_EXTRA = {"citizen": "residence"}
HUT_STAND_INS = {"warehouse": "minecraft:chest", "tavern": "minecraft:barrel", "field": "minecraft:hay_block",
                 "postbox": "minecraft:barrel"}

# MineColonies' camp raiders (spawner mobs) -> Foundry's 15 raider types (RAIDS R9).
RAIDERS = {
    "barbarian": f"{NS}:barbarian",
    "archerbarbarian": f"{NS}:archerbarbarian",
    "chiefbarbarian": f"{NS}:chiefbarbarian",
    "pirate": f"{NS}:pirate",
    "archerpirate": f"{NS}:archerpirate",
    "chiefpirate": f"{NS}:chiefpirate",
    "mummy": f"{NS}:mummy",
    "archermummy": f"{NS}:archermummy",
    "pharao": f"{NS}:pharao",
    "shieldmaiden": f"{NS}:shieldmaiden",
    "norsemenarcher": f"{NS}:norsemenarcher",
    "norsemenchief": f"{NS}:norsemenchief",
    "amazonspearman": f"{NS}:amazonspearman",
    "amazon": f"{NS}:amazon",
    "amazonchief": f"{NS}:amazonchief",
    "drownedpirate": "minecraft:drowned",
}

# Forge's biome tags (which 26.3 lacks) as the vanilla biomes they hold.
FORGE_TAGS = {
    "#forge:is_plains": ["minecraft:plains", "minecraft:sunflower_plains", "minecraft:snowy_plains"],
    "#forge:is_desert": ["minecraft:desert"],
    "#forge:is_peak": ["minecraft:frozen_peaks", "minecraft:jagged_peaks", "minecraft:stony_peaks"],
    "#forge:is_cold": ["minecraft:snowy_plains", "minecraft:ice_spikes", "minecraft:snowy_taiga", "minecraft:grove",
                       "minecraft:snowy_slopes", "minecraft:frozen_peaks", "minecraft:jagged_peaks", "minecraft:snowy_beach",
                       "minecraft:frozen_river", "minecraft:taiga", "minecraft:old_growth_pine_taiga",
                       "minecraft:old_growth_spruce_taiga", "minecraft:windswept_hills", "minecraft:windswept_gravelly_hills",
                       "minecraft:windswept_forest"],
    "#forge:is_snowy": ["minecraft:snowy_plains", "minecraft:ice_spikes", "minecraft:snowy_taiga", "minecraft:grove",
                        "minecraft:snowy_slopes", "minecraft:frozen_peaks", "minecraft:jagged_peaks", "minecraft:snowy_beach",
                        "minecraft:frozen_river"],
    "#forge:is_dry": ["minecraft:desert", "minecraft:badlands", "minecraft:eroded_badlands", "minecraft:wooded_badlands",
                      "minecraft:savanna", "minecraft:savanna_plateau", "minecraft:windswept_savanna"],
    "#forge:is_wet/overworld": ["minecraft:swamp", "minecraft:mangrove_swamp", "minecraft:jungle", "minecraft:sparse_jungle",
                                "minecraft:bamboo_jungle", "minecraft:beach", "minecraft:river", "minecraft:lush_caves"],
    "#forge:is_swamp": ["minecraft:swamp", "minecraft:mangrove_swamp"],
}

# What a placeholder becomes when its template's processor list says nothing about it.
SOLID_DEFAULT = "minecraft:dirt"
FLUID_DEFAULT = "minecraft:water"
DROPPED = {"structurize:blocksubstitution", "structurize:blocktagsubstitution", "minecolonies:blockwaypoint"}
SOLID = "structurize:blocksolidsubstitution"
FLUID = "structurize:blockfluidsubstitution"

stats = collections.Counter()
POOLS = set()  # the template pools imported (paths in Foundry's namespace)


def rename(v):
    """Every `minecolonies:` id (and `#minecolonies:` tag) in `v` moved into Foundry's namespace."""
    if isinstance(v, str):
        for pre in ("minecolonies:", "#minecolonies:"):
            if v.startswith(pre):
                return v.replace("minecolonies:", NS + ":", 1)
        return v
    if isinstance(v, list):
        return type(v)(rename(e) for e in v) if not isinstance(v, (nbt.IntArray, nbt.LongArray)) else v
    if isinstance(v, dict):
        return {k: rename(e) for k, e in v.items()}
    return v


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def save(rel, value):
    path = os.path.join(OUT, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(value, f, indent=2)
        f.write("\n")


def id_path(ident):
    return ident.split(":", 1)[1]


def state_json(name, props):
    """A block state as 26.3's codec writes it."""
    name = vanilla_name(name)
    return {"id": name, "properties": props} if props else name


def vanilla_name(name):
    path = id_path(name)
    if name.startswith("minecraft:") and path not in bp.VANILLA and path not in TECHNICAL:
        return bp.real_block(path, {})[0]
    return name


# ---------------------------------------------------------------- structures, sets, tags

def convert_structure(s):
    s = rename(s)
    s.pop("adapt_noise", None)
    if s["type"] == "minecolonies:empty_colony" or s["type"] == f"{NS}:empty_colony":
        cave = s.pop("allow_cave", False)
        s["type"] = "minecraft:jigsaw"
        if cave:
            s["start_height"] = {"absolute": 33}  # as a bastion: the Nether has no surface to project to
            s.pop("project_start_to_heightmap", None)
        else:
            s["start_height"] = {"absolute": 0}
            s["project_start_to_heightmap"] = "WORLD_SURFACE_WG"
        s.setdefault("use_expansion_hack", False)
    for cat in s.get("spawn_overrides", {}).values():
        for e in cat.get("spawns", []):
            lo, hi = e.pop("minCount", None), e.pop("maxCount", None)
            if lo is not None:
                e["count"] = lo if lo == hi else {"type": "minecraft:uniform", "min_inclusive": lo, "max_inclusive": hi}
    assert 1 <= s["size"] <= 20 and 1 <= s["max_distance_from_center"] <= 128, s
    return s


def convert_biome_tag(t, own_tags):
    values = []
    for v in t.get("values", []):
        ident = v["id"] if isinstance(v, dict) else v
        ident = rename(ident)
        if ident in FORGE_TAGS:
            values += [b for b in FORGE_TAGS[ident] if b in BIOMES and b not in values]
            continue
        ok = ident in BIOMES or ident in BIOME_TAGS or ident in own_tags
        if ok:
            values.append(ident)
        else:
            stats["biome tag entry dropped: " + ident] += 1
    return {"values": list(dict.fromkeys(values))}


# ---------------------------------------------------------------- processor lists

def convert_processors(pl):
    """(the list for 26.3, {placeholder: block it becomes})."""
    subs = {}
    out = []
    for p in pl["processors"]:
        kind = p["processor_type"]
        if kind == "minecraft:rule":
            rules = []
            for r in p["rules"]:
                inp = r["input_predicate"]
                block = inp.get("block", "")
                o = r["output_state"]
                if block in (SOLID, FLUID) and inp["predicate_type"] == "minecraft:block_match":
                    subs[block] = (vanilla_name(o["Name"]), dict(o.get("Properties", {})))
                    continue
                if not block.startswith("minecraft:") and inp["predicate_type"] in ("minecraft:block_match", "minecraft:random_block_match"):
                    stats["rule dropped: " + block] += 1
                    continue
                r = dict(r)
                r["output_state"] = state_json(o["Name"], o.get("Properties", {}))
                rules.append(r)
            if rules:
                out.append({"processor_type": kind, "rules": rules})
        elif kind == "minecraft:block_ignore":
            blocks = [state_json(b["Name"], b.get("Properties", {})) for b in p["blocks"] if b["Name"].startswith("minecraft:")]
            if blocks:
                out.append({"processor_type": kind, "blocks": blocks})
        elif kind == "minecraft:block_age":
            out.append(p)
        else:
            raise ValueError(f"processor {kind}")
    return {"processors": out}, subs


# ---------------------------------------------------------------- templates

def hut_block(path, props):
    hut = path[len("blockhut"):]
    work = bp.HUTS.get(hut) or HUT_EXTRA.get(hut)
    facing = {"facing": bp.OPPOSITE.get(props.get("facing", "north"), "north")}
    if work:
        block = bp.own_hut_block(work)
        if block in FOUNDRY_BLOCKS:
            return block, facing
    if hut in HUT_STAND_INS:
        return HUT_STAND_INS[hut], {}
    stats["unknown hut: " + hut] += 1
    return "minecraft:barrel", {}


def convert_state(name, props, tex, subs):
    """A template palette state -> (block, props), or None to leave the position out."""
    ns, path = name.split(":")
    if name in DROPPED:
        return None
    if name in (SOLID, FLUID):
        return subs.get(name) or ((SOLID_DEFAULT if name == SOLID else FLUID_DEFAULT), {})
    if ns == "minecraft":
        if path in bp.VANILLA or path in TECHNICAL:
            return name, props
        return bp.real_block(path, props)
    if ns == "minecolonies" and path.startswith("blockhut"):
        return hut_block(path, props)
    props = dict(props)
    wet = props.pop("waterlogged", None)
    got = bp.convert(name, props, tex)
    if not got:
        stats["left out: " + name] += 1
        return None
    block, props = got
    if block.startswith("minecraft:") and id_path(block) not in bp.VANILLA:
        block, props = bp.real_block(id_path(block), props)
    if wet == "true" and block.startswith("minecraft:") and any(k in block for k in ("stairs", "slab", "wall", "fence", "trapdoor", "pane")):
        props = dict(props, waterlogged="true")
    return block, props


def raider(mob):
    if not mob.startswith("minecolonies:"):
        return mob
    name = id_path(mob).removeprefix("camp")
    if name in RAIDERS:
        return RAIDERS[name]
    stats["unknown raider: " + mob] += 1
    return "minecraft:zombie"


def item_ok(i):
    return isinstance(i, str) and i.startswith("minecraft:") and (ITEMS is None or i in ITEMS)


def convert_block_entity(n, block, style_roads=None):
    """The block entity data 26.3 reads unchanged, or None (the block makes its own, empty)."""
    bid = n.get("id", "")
    if bid == "minecraft:jigsaw":
        j = rename({k: v for k, v in n.items() if k != "ForgeData"})
        fs = j.get("final_state", "minecraft:air")
        if not fs.startswith("minecraft:"):
            j["final_state"] = "minecraft:air"
        # Desert Oasis' templates still name their roads by MineColonies' blueprint folders
        # (`fundamentals/roads`, ...), pools that don't exist: they lead to the style's roads.
        pool = j.get("pool", "minecraft:empty")
        if pool != "minecraft:empty" and id_path(pool) not in POOLS and id_path(pool).endswith("/roads") and style_roads:
            stats[f"jigsaw pool {pool} -> {style_roads}"] += 1
            j["pool"] = style_roads
        return j
    if bid in ("minecraft:chest", "minecraft:trapped_chest", "minecraft:barrel", "minecraft:dispenser", "minecraft:dropper") and block.startswith("minecraft:"):
        out = {}
        if n.get("LootTable") in LOOT_TABLES:
            out["LootTable"] = n["LootTable"]
            if "LootTableSeed" in n:
                out["LootTableSeed"] = n["LootTableSeed"]
        elif "LootTable" in n:
            stats["loot table dropped: " + str(n["LootTable"])] += 1
        items = [{"Slot": nbt.Byte(it["Slot"]), "id": it["id"], "count": int(it.get("Count", it.get("count", 1)))}
                 for it in n.get("Items", []) if item_ok(it.get("id"))]
        if items:
            out["Items"] = items
        if out:
            out["id"] = id_block_entity(block)
            return out
        return None
    if bid == "minecraft:mob_spawner" and block == "minecraft:spawner":
        out = {k: v for k, v in n.items() if k not in ("ForgeData", "SpawnPotentials")}
        data = out.get("SpawnData", {})
        if "entity" in data and "id" in data["entity"]:
            out["SpawnData"] = {"entity": {"id": raider(data["entity"]["id"])}}
        out["SpawnPotentials"] = []
        return out
    return None


def id_block_entity(block):
    p = id_path(block)
    return "minecraft:" + ("chest" if p == "chest" else p)


def convert_template(src, dst, subs, style_roads):
    t = nbt.read(src)
    palette, index = [], {}
    blocks = []
    tex_at = {}
    for b in t["blocks"]:
        n = b.get("nbt")
        if n and "textureData" in n:
            tex_at[tuple(b["pos"])] = n["textureData"]
    for b in t["blocks"]:
        entry = t["palette"][b["state"]]
        name, props = entry["Name"], dict(entry.get("Properties", {}))
        got = convert_state(name, props, tex_at.get(tuple(b["pos"]), {}), subs)
        if got is None:
            continue
        block, props = got
        if block.startswith(NS + ":"):
            assert block in FOUNDRY_BLOCKS, block
            stats["foundry blocks: " + block] += 1
        elif id_path(block) not in bp.VANILLA and id_path(block) not in TECHNICAL:
            raise ValueError(f"{src}: {name} -> {block}")
        key = (block, json.dumps(props, sort_keys=True))
        if key not in index:
            index[key] = len(palette)
            palette.append({"id": block, "properties": props} if props else {"id": block})
        out = {"pos": b["pos"], "state": index[key]}
        n = b.get("nbt")
        if n:
            be = convert_block_entity(n, block, style_roads)
            if be is not None:
                out["nbt"] = be
                stats["block entities kept: " + be["id"]] += 1
        blocks.append(out)
        stats["blocks"] += 1
    if t.get("entities"):
        stats["entities left out"] += len(t["entities"])
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    nbt.write(dst, {"size": t["size"], "entities": [], "blocks": blocks, "palette": palette, "DataVersion": DATA_VERSION})


# ---------------------------------------------------------------- main

def main():
    for d in OUT_DIRS:
        shutil.rmtree(os.path.join(OUT, d), ignore_errors=True)
    wg = os.path.join(MC_DATA, "worldgen")

    def files(kind):
        base = os.path.join(wg, kind)
        for p in sorted(glob.glob(os.path.join(base, "**/*.json"), recursive=True)):
            yield os.path.relpath(p, base)[:-5].replace(os.sep, "/"), load(p)

    structures = {}
    for rel, s in files("structure"):
        structures[rel] = convert_structure(s)
        save(f"worldgen/structure/{rel}.json", structures[rel])
    for rel, s in files("structure_set"):
        save(f"worldgen/structure_set/{rel}.json", rename(s))

    # Biome tags: MineColonies' datagen ones first (has_structure tags may name them).
    tags = {}
    for p in sorted(glob.glob(os.path.join(MC_GEN_TAGS, "*.json"))):
        tags[os.path.basename(p)[:-5]] = load(p)
    for p in sorted(glob.glob(os.path.join(MC_DATA, "tags/worldgen/biome/**/*.json"), recursive=True)):
        tags[os.path.relpath(p, os.path.join(MC_DATA, "tags/worldgen/biome"))[:-5].replace(os.sep, "/")] = load(p)
    own = {f"#{NS}:{k}" for k in tags}
    for rel, t in tags.items():
        save(f"tags/worldgen/biome/{rel}.json", convert_biome_tag(t, own))
    for rel, s in structures.items():
        tag = s["biomes"]
        assert tag[1:] .startswith(NS) and tag[len(NS) + 2:] in tags, tag

    lists, subs_of = {}, {}
    for rel, pl in files("processor_list"):
        lists[rel], subs_of[rel] = convert_processors(pl)
        save(f"worldgen/processor_list/{rel}.json", lists[rel])

    # Which processor list each template is placed with (its placeholders' blocks).
    template_lists = collections.defaultdict(list)
    pools = {}
    for rel, pool in files("template_pool"):
        pool = rename(pool)
        pool.pop("name", None)
        # MineColonies names one template it doesn't ship (amazon_jungle_ruined_shaft): its element goes.
        kept = []
        for e in pool["elements"]:
            loc = e["element"].get("location")
            if loc and not os.path.exists(os.path.join(MC_DATA, "structures", id_path(loc) + ".nbt")):
                stats["pool element without a template dropped: " + loc] += 1
                continue
            kept.append(e)
        pool["elements"] = kept
        for e in pool["elements"]:
            el = e["element"]
            if "location" in el:
                procs = el.get("processors")
                if isinstance(procs, str):
                    template_lists[id_path(el["location"])].append(id_path(procs))
        pools[rel] = pool
        POOLS.add(rel)
        save(f"worldgen/template_pool/{rel}.json", pool)

    missing = []
    for rel, pool in pools.items():
        for e in pool["elements"]:
            el = e["element"]
            if "location" in el and not os.path.exists(os.path.join(MC_DATA, "structures", id_path(el["location"]) + ".nbt")):
                missing.append(el["location"])
            if isinstance(el.get("processors"), str) and id_path(el["processors"]) not in lists:
                missing.append(el["processors"])
        fb = pool.get("fallback", "minecraft:empty")
        if fb != "minecraft:empty" and id_path(fb) not in pools:
            missing.append(fb)
    for s in structures.values():
        if id_path(s["start_pool"]) not in pools:
            missing.append(s["start_pool"])
    if missing:
        raise SystemExit(f"missing: {sorted(set(missing))}")

    sdir = os.path.join(MC_DATA, "structures")
    n = 0
    for p in sorted(glob.glob(os.path.join(sdir, "**/*.nbt"), recursive=True)):
        rel = os.path.relpath(p, sdir)[:-4].replace(os.sep, "/")
        subs = {}
        for lst in template_lists.get(rel, []):
            for k, v in subs_of[lst].items():
                subs.setdefault(k, v)  # the first list naming it (the template's placeholder_replacement)
        if rel not in template_lists:
            stats["templates no pool uses"] += 1
        style = rel.split("/")[0]
        roads = f"{NS}:{style}/roads" if f"{style}/roads" in pools else None
        convert_template(p, os.path.join(OUT, "structure", rel + ".nbt"), subs, roads)
        n += 1

    size = 0
    count = 0
    for d in OUT_DIRS:
        for p in glob.glob(os.path.join(OUT, d, "**/*"), recursive=True):
            if os.path.isfile(p):
                size += os.path.getsize(p)
                count += 1
    print(f"{len(structures)} structures, {len(pools)} pools, {len(lists)} processor lists, {len(tags)} biome tags, "
          f"{n} templates; {count} files, {size / 1e6:.2f} MB")
    for k, v in sorted(stats.items(), key=lambda kv: -kv[1]):
        print(v, k)


if __name__ == "__main__":
    main()
