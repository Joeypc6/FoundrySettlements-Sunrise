"""NET7/NET10 (#485, #488): the Network Hub's hut block and blueprints and the building terminal block.

Art is recombined from repo art: the hub is the warehouse hut with its book recoloured fluix violet, the
terminal is the infrastructure cable's stone casing with a screen. The blueprints are small huts with a hip
roof (levels 1-5) in medievaloak (the fallback every style uses) and medievalspruce; the AE2 blocks keep
their cells across levels and the building terminal stands on a floor block, over which the colony network
cable is laid. Safe to run again.

Usage: python tools/make_network_hub.py   (contact sheets go to docs/art/)"""
import base64
import json
import os
import sys

from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from blueprint_cells import encode  # noqa: E402
from make_infrastructure_cable import casing, violet  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
HUB = "hut_networkhub"
TERMINAL = "building_terminal"
ID = "networkhub"
STYLES = {"medievaloak": "oak", "medievalspruce": "spruce"}
# Level: (half width, wall height).
SIZES = {1: (2, 3), 2: (2, 3), 3: (3, 4), 4: (3, 4), 5: (4, 4)}


def path(*parts):
    return os.path.join(ROOT, *parts)


def put(rel, value):
    p = path(*rel.split("/"))
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", encoding="utf-8", newline="\r\n") as f:
        f.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def read_text(rel):
    with open(path(*rel.split("/")), encoding="utf-8", newline="") as f:
        return f.read()


def write_text(rel, text):
    with open(path(*rel.split("/")), "w", encoding="utf-8", newline="") as f:
        f.write(text)


def add_line(rel, after, value):
    """Puts the string `value` into a JSON list, on the line after the string `after`, keeping the file's layout."""
    text = read_text(rel)
    if f'"{value}"' in text:
        return
    nl = "\r\n" if "\r\n" in text else "\n"
    anchor = f'"{after}"'
    at = text.index(anchor)
    start = text.rfind(nl, 0, at) + len(nl)
    indent = text[start:at]
    end = at + len(anchor)
    if text[end] == ",":
        text = text[: end + 1] + f'{nl}{indent}"{value}",' + text[end + 1:]
    else:
        text = text[:end] + f',{nl}{indent}"{value}"' + text[end:]
    write_text(rel, text)


def texture(name):
    return Image.open(path("assets", NS, "textures", "block", *f"{name}.png".split("/"))).convert("RGBA")


def save_texture(img, name):
    img.save(path("assets", NS, "textures", "block", *f"{name}.png".split("/")))


def hub_book():
    """The warehouse hut's book cover, teal turned to fluix violet; the gold corners and pages stay."""
    src = texture("minecolonies/books/booktexture_warehouse")
    out = src.copy()
    for y in range(src.height):
        for x in range(src.width):
            r, g, b, a = src.getpixel((x, y))
            if a and g > r + 20 and b > r + 10:
                out.putpixel((x, y), violet((r, g, b))[:3] + (a,))
    return out


def terminal_side():
    cable = texture("copper_cable_1x")
    sleeve, rim = cable.getpixel((4, 8)), cable.getpixel((2, 8))
    core = violet(cable.getpixel((8, 8)))
    dim = tuple(int(c * 0.6) for c in core[:3]) + (255,)
    glass = tuple(int(c * 0.22) for c in core[:3]) + (255,)
    out = casing()
    for x in range(2, 14):
        for y in range(2, 12):
            edge = x in (2, 13) or y in (2, 11)
            out.putpixel((x, y), rim if edge else glass)
    for row, end, colour in ((4, 11, core), (6, 8, dim), (8, 10, core)):
        for x in range(4, end + 1):
            out.putpixel((x, row), colour)
    for x in (4, 6, 8):
        out.putpixel((x, 13), sleeve)
    out.putpixel((11, 13), core)
    return out


def terminal_top():
    cable = texture("copper_cable_1x")
    sleeve, rim = cable.getpixel((4, 8)), cable.getpixel((2, 8))
    core = violet(cable.getpixel((8, 8)))
    out = casing()
    for x in range(5, 11):
        for y in range(5, 11):
            ring = x in (5, 10) or y in (5, 10)
            inner = x in (6, 9) or y in (6, 9)
            out.putpixel((x, y), rim if ring else sleeve if inner else core)
    return out


def sheet(images, out_name):
    """The given textures at 8x in a row."""
    big = [i.resize((i.width * 8, i.height * 8), Image.NEAREST) for i in images]
    out = Image.new("RGBA", (sum(i.width + 8 for i in big) - 8, max(i.height for i in big)), (40, 40, 40, 255))
    x = 0
    for i in big:
        out.alpha_composite(i, (x, 0))
        x += i.width + 8
    os.makedirs(path("docs", "art"), exist_ok=True)
    out.save(path("docs", "art", out_name))


def block_files():
    condition = [{"type": "neoforge:mod_loaded", "modid": "ae2"}]
    save_texture(hub_book(), "network_hub_book")
    model = json.loads(read_text(f"assets/{NS}/models/block/hut_warehouse.json"))
    model["textures"]["0"] = f"{NS}:block/network_hub_book"
    put(f"assets/{NS}/models/block/{HUB}.json", model)
    states = json.loads(read_text(f"assets/{NS}/blockstates/hut_warehouse.json"))
    for v in states["variants"].values():
        v["model"] = f"{NS}:block/{HUB}"
    put(f"assets/{NS}/blockstates/{HUB}.json", states)
    put(f"data/{NS}/sunrise/block/{HUB}.json", json.loads(read_text(f"data/{NS}/sunrise/block/hut_warehouse.json")))
    put(f"data/{NS}/recipe/{HUB}.json", {
        "neoforge:conditions": condition, "type": "minecraft:crafting_shaped", "category": "misc",
        "pattern": ["XTX", "XBX", "XXX"],
        "key": {"T": "ae2:fluix_crystal", "B": "ae2:terminal", "X": "#minecraft:planks"},
        "result": {"id": f"{NS}:{HUB}", "count": 1},
    })

    save_texture(terminal_side(), "building_terminal_side")
    save_texture(terminal_top(), "building_terminal_top")
    put(f"assets/{NS}/models/block/{TERMINAL}.json", {"parent": "minecraft:block/cube_bottom_top", "textures": {
        "side": f"{NS}:block/building_terminal_side", "top": f"{NS}:block/building_terminal_top",
        "bottom": f"{NS}:block/building_terminal_top"}})
    put(f"assets/{NS}/blockstates/{TERMINAL}.json", {"variants": {"": {"model": f"{NS}:block/{TERMINAL}"}}})
    put(f"data/{NS}/sunrise/block/{TERMINAL}.json", json.loads(read_text(f"data/{NS}/sunrise/block/infrastructure_cable.json")))
    put(f"data/{NS}/recipe/{TERMINAL}.json", {
        "neoforge:conditions": condition, "type": "minecraft:crafting_shaped", "category": "redstone",
        "pattern": ["SSS", "STS", "SCS"],
        "key": {"S": "minecraft:smooth_stone", "T": "ae2:terminal", "C": "ae2:fluix_glass_cable"},
        "result": {"id": f"{NS}:{TERMINAL}", "count": 1},
    })

    for name in (HUB, TERMINAL):
        put(f"assets/{NS}/items/{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:block/{name}"}})
        put(f"data/{NS}/loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{name}"}],
                       "condition": {"type": "minecraft:survives_explosion"}}],
            "random_sequence": f"{NS}:blocks/{name}",
        })
    add_line("data/minecraft/tags/block/mineable/axe.json", f"{NS}:hut_warehouse", f"{NS}:{HUB}")
    add_line("data/minecraft/tags/block/mineable/pickaxe.json", f"{NS}:infrastructure_cable", f"{NS}:{TERMINAL}")
    tab = f"data/{NS}/sunrise/creative_tab/main.json"
    add_line(tab, f"{NS}:hut_warehouse", f"{NS}:{HUB}")
    add_line(tab, f"{NS}:infrastructure_cable", f"{NS}:{TERMINAL}")


def hub(level, wood):
    """One level as {offset from the hut block: (block, props, item)}, in build order."""
    r, h = SIZES[level]
    planks, log = f"minecraft:{wood}_planks", f"minecraft:{wood}_log"
    floor = planks if level < 3 else "minecraft:stone_bricks" if level >= 4 else "minecraft:cobblestone"
    parts = {}

    def add(at, block, props=None, item=None):
        parts[at] = (block, props or {}, item or block)

    for x in range(-r, r + 1):
        for z in range(-r, r + 1):
            add((x, -1, z), floor)
    door = (0, 0, -r)
    for y in range(h):
        for x in range(-r, r + 1):
            for z in range(-r, r + 1):
                if max(abs(x), abs(z)) != r or (x, z) == (0, -r) and y < 2:
                    continue
                if abs(x) == r and abs(z) == r:
                    add((x, y, z), log, {"axis": "y"})
                elif level >= 2 and y == 1 and (z == 0 or (x == 0 and z == r)):
                    add((x, y, z), "minecraft:glass_pane")
                else:
                    add((x, y, z), "minecraft:stone_bricks" if level >= 3 and y == 0 else planks)
    add(door, f"minecraft:{wood}_door", {"facing": "south", "half": "lower", "hinge": "left", "open": "false", "powered": "false"})
    for k in range(r):
        s, y = r - k, h + k
        for i in range(-s + 1, s):
            for at, facing in (((i, y, -s), "south"), ((i, y, s), "north"), ((-s, y, i), "east"), ((s, y, i), "west")):
                add(at, f"minecraft:{wood}_stairs", {"facing": facing, "half": "bottom", "shape": "straight"})
        for at, facing, shape in (((-s, y, -s), "south", "outer_left"), ((s, y, -s), "south", "outer_right"),
                                  ((-s, y, s), "north", "outer_right"), ((s, y, s), "north", "outer_left")):
            add(at, f"minecraft:{wood}_stairs", {"facing": facing, "half": "bottom", "shape": shape})
    add((0, h + r, 0), planks)

    add((0, 0, 0), f"{NS}:{HUB}", {"facing": "north"})
    add((0, 0, 1), "ae2:controller")
    drives = [(-1, 0, 1), (-1, 1, 1), (1, 1, 1), (-2, 0, 1), (-2, 1, 1)][:level]
    for at in drives:
        add(at, "ae2:drive", {"facing": "north"})
    add((0, 1, 1), "ae2:energy_acceptor")
    add((1, 0, 1), f"{NS}:{TERMINAL}")
    add((-1, 0, -1), "minecraft:crafting_table")
    add((1, 0, -1), "minecraft:chest", {"facing": "west"})
    add((0, 2, r - 1), "minecraft:wall_torch", {"facing": "north"}, "minecraft:torch")
    add((0, 2, -r + 1), "minecraft:wall_torch", {"facing": "south"}, "minecraft:torch")
    return parts


def blueprint(level, wood):
    parts = hub(level, wood)
    r, h = SIZES[level]
    size = (2 * r + 1, h + r + 2, 2 * r + 1)
    anchor = (r, 1, r)
    palette, raw = [], bytearray()
    for (x, y, z), (block, props, item) in parts.items():
        entry = [block, props, item]
        if entry not in palette:
            palette.append(entry)
        i = palette.index(entry)
        raw += bytes((x + anchor[0], y + anchor[1], z + anchor[2], i & 0xFF, i >> 8))
    kept = set(parts)
    kept |= {(x, y + 1, z) for (x, y, z), p in parts.items() if p[0].endswith("_door")}
    kinds = [0 if y == -1 or (x, y, z) in kept else 1
             for y in range(-1, size[1] - 1) for z in range(-r, r + 1) for x in range(-r, r + 1)]
    return {"size": list(size), "anchor": list(anchor), "cells": encode(kinds), "palette": palette,
            "parts": base64.b64encode(bytes(raw)).decode()}


def blueprints():
    for style, wood in STYLES.items():
        for level in SIZES:
            out = path("data", NS, "foundry_blueprints", style, f"{ID}{level}.json")
            with open(out, "w", encoding="utf-8") as f:
                f.write(json.dumps(blueprint(level, wood), separators=(",", ":")))
    rel = f"data/{NS}/foundry_blueprints/styles.json"
    text = read_text(rel)
    nl = "\r\n" if "\r\n" in text else "\n"
    for style in STYLES:
        head = f'  "{style}": {{{nl}'
        at = text.index(head) + len(head)
        if text[at:].lstrip().startswith(f'"{ID}"'):
            continue
        levels = f",{nl}".join(f"    {level}" for level in SIZES)
        text = text[:at] + f'   "{ID}": [{nl}{levels}{nl}   ],{nl}' + text[at:]
    write_text(rel, text)


def main():
    block_files()
    blueprints()
    sheet([hub_book(), texture("minecolonies/books/booktexture_warehouse")], "network-hub-485.png")
    sheet([terminal_side(), terminal_top(), texture("infrastructure_cable")], "building-terminal-488.png")


if __name__ == "__main__":
    main()
