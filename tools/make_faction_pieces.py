"""Generate jigsaw-free structure templates for FACTIONS-EVO S4 (`level_place_template`).

`level_place_template` runs no structure processors and no jigsaw assembly, so every
`minecraft:jigsaw` block is replaced by its `final_state` (with its jigsaw NBT removed)
and written to `data/foundry_settlements/structure/faction_pieces/`.

Usage: python tools/make_faction_pieces.py
"""

import copy
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nbt  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STRUCT_DIR = os.path.join(ROOT, "data", "foundry_settlements", "structure")
OUT_DIR = os.path.join(STRUCT_DIR, "faction_pieces")

COLONY_STYLES = [
    "medieval_birch",
    "medieval_oak",
    "medieval_spruce",
    "medieval_dark_oak",
    "asian",
    "caledonia",
    "lostmesacity",
    "desertoasis",
    "shire",
    "incan",
    "colonial",
    "warpednetherlands",
]

# Preferred source template base names per normalized colony slot.
COLONY_SLOTS = {
    "townhall": ["townhall", "townhall1"],
    "house1": ["house1", "residence1", "residenceluxuryblue1"],
    "house2": ["house2", "residence2", "residenceluxuryred1"],
    "farm": ["farm1", "farmer1", "cook1"],
    "guardtower1": ["guardtower1"],
    "guardtower2": ["guardtower2"],
    "warehouse": ["warehouse1"],
    "tavern": ["tavern1", "restaurant1"],
    "builder": ["builder1"],
}

# Raider camp and ship templates (relative to STRUCT_DIR -> normalized name under faction_pieces/camps/).
CAMP_SOURCES = {
    "barbarian_camp": "camps/small_barbarian_camp.nbt",
    "barbarian_camp_large": "camps/large_barbarian_camp.nbt",
    "desert_camp": "camps/desert_camp.nbt",
    "amazon_camp": "camps/big_amazon_pyramid.nbt",
    "pirate_ship": "ships/small_pirate_ship.nbt",
    "norse_ship": "ships/small_norse_ship.nbt",
}


def parse_block_state(spec):
    """Parse a vanilla block state string like `minecraft:ladder[facing=east]` into a 26.3 palette entry."""
    spec = (spec or "minecraft:air").strip()
    if "[" in spec and spec.endswith("]"):
        name, rest = spec[:-1].split("[", 1)
        props = {}
        for part in rest.split(","):
            if "=" in part:
                k, v = part.split("=", 1)
                props[k.strip()] = v.strip()
        if props:
            return {"id": name.strip(), "properties": props}
        return {"id": name.strip()}
    return {"id": spec}


def palette_key(entry):
    props = entry.get("properties")
    if isinstance(props, dict) and props:
        return (entry.get("id", entry.get("Name", "")), tuple(sorted(props.items())))
    return (entry.get("id", entry.get("Name", "")), ())


def strip_jigsaws(template):
    """Return a copy of `template` with every `minecraft:jigsaw` replaced by its `final_state`."""
    data = copy.deepcopy(template)
    old_palette = data.get("palette", [])
    jigsaw_indices = {
        i for i, entry in enumerate(old_palette)
        if entry.get("id") == "minecraft:jigsaw" or entry.get("Name") == "minecraft:jigsaw"
    }

    new_palette = []
    index_by_key = {}

    def intern(entry):
        key = palette_key(entry)
        idx = index_by_key.get(key)
        if idx is None:
            idx = len(new_palette)
            new_palette.append(entry)
            index_by_key[key] = idx
        return idx

    replaced = 0
    new_blocks = []
    for block in data.get("blocks", []):
        st = block.get("state", 0)
        if st in jigsaw_indices:
            final_state = block.get("nbt", {}).get("final_state", "minecraft:air")
            entry = parse_block_state(final_state)
            replaced += 1
            if entry.get("id") == "minecraft:structure_void":
                # structure_void means "leave existing world block untouched"; omit from placed blocks.
                continue
            new_block = {"pos": block["pos"], "state": intern(entry)}
            new_blocks.append(new_block)
        else:
            entry = old_palette[st]
            block["state"] = intern(entry)
            new_blocks.append(block)

    data["palette"] = new_palette
    data["blocks"] = new_blocks
    return data, replaced


def find_style_source(style, candidates):
    style_dir = os.path.join(STRUCT_DIR, style)
    for name in candidates:
        path = os.path.join(style_dir, f"{name}.nbt")
        if os.path.isfile(path):
            return path
    raise FileNotFoundError(f"No template found for style {style} among {candidates}")


def main():
    total_files = 0
    total_jigsaws = 0

    for style in COLONY_STYLES:
        out_style_dir = os.path.join(OUT_DIR, style)
        os.makedirs(out_style_dir, exist_ok=True)
        for slot, candidates in COLONY_SLOTS.items():
            src = find_style_source(style, candidates)
            cleaned, replaced = strip_jigsaws(nbt.read(src))
            dst = os.path.join(out_style_dir, f"{slot}.nbt")
            nbt.write(dst, cleaned)
            total_files += 1
            total_jigsaws += replaced

    out_camp_dir = os.path.join(OUT_DIR, "camps")
    os.makedirs(out_camp_dir, exist_ok=True)
    for name, rel_src in CAMP_SOURCES.items():
        src = os.path.join(STRUCT_DIR, rel_src)
        if not os.path.isfile(src):
            raise FileNotFoundError(f"Missing camp template: {src}")
        cleaned, replaced = strip_jigsaws(nbt.read(src))
        dst = os.path.join(out_camp_dir, f"{name}.nbt")
        nbt.write(dst, cleaned)
        total_files += 1
        total_jigsaws += replaced

    print(f"Wrote {total_files} jigsaw-free faction piece templates ({total_jigsaws} jigsaw blocks replaced).")


if __name__ == "__main__":
    main()
