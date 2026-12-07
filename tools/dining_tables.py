"""RM1-dining: turns the tables of MineColonies blueprints (a fence post with a plate, carpet, slab or
trapdoor on it) into Foundry's `dining_table` block, so the room scan finds them.

Pure: works on the importer's converted data, a palette (`[block, props, item]` entries) and block
entries `(x, y, z, palette index)`, and returns new ones. Called once per blueprint from
tools/import_blueprints.py."""

DINING_TABLE = "foundry_settlements:dining_table"
MAX_TABLES_PER_BLUEPRINT = 12
# Buildings people eat and live in (the name families RM1 treats as living/eating buildings).
NAME_FAMILIES = ("tavern", "restaurant", "kitchen", "cook", "home", "citizen", "townhall", "library", "school", "hospital", "barracks")


def matches_name(*names):
    """Whether a blueprint (its file stem, its building id) is one of the eating/living buildings."""
    return any(f in (n or "").lower() for n in names for f in NAME_FAMILIES)


def _short(block):
    return block.split(":")[-1]


def is_post(block):
    s = _short(block)
    return (s.endswith("_fence") or s.endswith("_wall")) and not s.endswith("_fence_gate")


def is_table_top(block, props):
    s = _short(block)
    if s.endswith("_slab"):
        return props.get("type", "bottom") == "bottom"
    return s.endswith("_pressure_plate") or s.endswith("_carpet") or s.endswith("_trapdoor")


def apply(names, palette, early, later):
    """Returns (palette, early, later, count). `names` are the blueprint's identifiers for the name test.
    A blueprint outside the name families, or with no table pattern, comes back unchanged."""
    if not matches_name(*names):
        return palette, early, later, 0
    at = {(x, y, z): i for x, y, z, i in early + later}
    found = []
    for (x, y, z) in sorted(at, key=lambda p: (p[1], p[2], p[0])):
        block, props = palette[at[(x, y, z)]][0], palette[at[(x, y, z)]][1]
        if not is_post(block):
            continue
        top = at.get((x, y + 1, z))
        if top is None or not is_table_top(palette[top][0], palette[top][1]):
            continue
        air = sum((x + dx, y, z + dz) not in at for dx, dz in ((1, 0), (-1, 0), (0, 1), (0, -1)))
        if air < 2:
            continue
        found.append((x, y, z))
        if len(found) >= MAX_TABLES_PER_BLUEPRINT:
            break
    print(f"dining tables: {names[0]}: {len(found)}")
    if not found:
        return palette, early, later, 0
    palette = [list(e) for e in palette]
    idx = next((i for i, e in enumerate(palette) if e[0] == DINING_TABLE), None)
    if idx is None:
        idx = len(palette)
        palette.append([DINING_TABLE, {}, DINING_TABLE])
    base, tops = set(found), {(x, y + 1, z) for x, y, z in found}

    def rebuild(entries):
        return [(x, y, z, idx if (x, y, z) in base else i) for x, y, z, i in entries if (x, y, z) not in tops]

    return palette, rebuild(early), rebuild(later), len(found)
