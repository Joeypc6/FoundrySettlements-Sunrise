"""The `cells` key of a Foundry blueprint: what each cell of the source box asks of the builder where no
block goes. Runs in y, z, x order, each a base-128 varint of `length << 2 | kind`, in base64:
0 keep what is there, 1 air (dug clear), 2 solid ground (filled where the site is hollow).

Usage: python tools/blueprint_cells.py [MINECOLONIES_SRC]
(adds `cells` to the committed blueprints that lack it, changing nothing else in them)
"""

import base64
import glob
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nbt  # noqa: E402

KEEP, AIR, FILL = 0, 1, 2
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "data", "foundry_settlements", "foundry_blueprints")


def kind_of(name):
    """Air, and MineColonies' markers (waypoints, tape, decoration controllers, graves), are dug clear."""
    if name in ("minecraft:air", "minecraft:cave_air", "minecraft:void_air", "minecraft:light") or name.startswith(("minecolonies:", "multipiston:")):
        return AIR
    return FILL if name == "structurize:blocksolidsubstitution" else KEEP


def encode(kinds):
    out, i = bytearray(), 0
    while i < len(kinds):
        j = i
        while j < len(kinds) and kinds[j] == kinds[i]:
            j += 1
        v = (j - i) << 2 | kinds[i]
        while v >= 0x80:
            out.append(v & 0x7F | 0x80)
            v >>= 7
        out.append(v)
        i = j
    return base64.b64encode(bytes(out)).decode()


def mask(blueprint):
    """`cells` of a Structurize blueprint as `nbt.read` gives it."""
    shorts = []
    for v in blueprint["blocks"]:
        v &= 0xFFFFFFFF
        shorts += [v >> 16, v & 0xFFFF]
    kinds = [kind_of(e["Name"]) for e in blueprint["palette"]]
    volume = blueprint["size_x"] * blueprint["size_y"] * blueprint["size_z"]
    return encode([kinds[p] for p in shorts[:volume]])


def sources(src):
    """(style, level) -> the source files of that style and level."""
    base = os.path.join(src, "src/main/resources/blueprints/minecolonies")
    found = {}
    for path in glob.glob(os.path.join(base, "*", "**", "*.blueprint"), recursive=True):
        style = os.path.relpath(path, base).split(os.sep)[0]
        m = re.match(r"(.*?)(\d)\.blueprint$", os.path.basename(path))
        if m:
            found.setdefault((style, m.group(1), m.group(2)), path)
    return found


def hut_names():
    """Foundry building id -> the MineColonies hut names it is imported from (import_blueprints.py's tables)."""
    with open(os.path.join(ROOT, "tools", "import_blueprints.py"), encoding="utf-8") as f:
        text = f.read()
    tables = {}
    exec(text[text.index("HUTS = {"):text.index("# MineColonies' hut blocks (blockhut<name>)")], tables)
    names = {}
    for hut, work in list(tables["HUTS"].items()) + list(tables["NEW"].items()):
        names.setdefault(work, []).append(hut)
    return names


def append(path, doc, cells):
    with open(path, "rb") as f:
        raw = f.read()
    end = raw.rindex(b"}")
    with open(path, "wb") as f:
        f.write(raw[:end] + b',"cells":"' + cells.encode() + b'"' + raw[end:])
    doc["cells"] = cells


def main():
    src = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("MINECOLONIES_SRC", "../minecolonies")
    files, names, read = sources(src), hut_names(), {}
    done, same, left = 0, {}, []
    for path in sorted(glob.glob(os.path.join(OUT, "*", "*.json"))):
        style = os.path.basename(os.path.dirname(path))
        m = re.match(r"(.*?)(\d)\.json$", os.path.basename(path))
        if not m:
            continue
        with open(path, encoding="utf-8") as f:
            doc = json.load(f)
        shape = (tuple(doc["size"]), tuple(doc["anchor"]), doc["parts"])
        for hut in names.get(m.group(1), []):
            source = files.get((style, hut, m.group(2)))
            if not source:
                continue
            if source not in read:
                b = nbt.read(source)
                off = b["optional_data"]["structurize"]["primary_offset"]
                read[source] = ([b["size_x"], b["size_y"], b["size_z"]], [off["x"], off["y"], off["z"]], mask(b))
            size, anchor, cells = read[source]
            if size == doc["size"] and anchor == doc["anchor"]:
                if "cells" not in doc:
                    append(path, doc, cells)
                    done += 1
                same[shape] = doc["cells"]
                break
        else:
            if "cells" not in doc:
                left.append((path, doc, shape))
    for path, doc, shape in left:
        if shape in same:  # a copy of another style's building (import_stable.py)
            append(path, doc, same[shape])
            done += 1
        else:
            print("no source:", os.path.relpath(path, OUT))
    print(f"added cells to {done} blueprints")


if __name__ == "__main__":
    main()
