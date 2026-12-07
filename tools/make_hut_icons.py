"""Hand-drawn 16x16 hut-window icons: Repair (a hammer) and Remove (a red cross over a hut), MineColonies-like.

`python tools/make_hut_icons.py` writes, and adds the lang names of the items to en_us/de_de:
  assets/foundry_settlements/textures/item/hut_repair.png, hut_remove.png
  assets/foundry_settlements/models/item/hut_<x>.json, assets/foundry_settlements/items/hut_<x>.json
  data/foundry_settlements/sunrise/item/hut_<x>.json
They are menu-only items (the hut page's buttons), not in the creative tab.
Roles: h light, m mid, d dark of the head, w wood light, o wood dark, r/R red, '.' transparent. A 1 px outline is added.
"""
import json
import os
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
NL = chr(10)

REPAIR = """
................
................
....hhhhhh......
...hmmmmmmd.....
...hmmmmmmmd....
...hmmmmmmmmd...
...hddddddmd.d..
..........ow....
.........ow.....
........ow......
.......ow.......
......ow........
.....ow.........
....ow..........
....oo..........
................
"""

REMOVE = """
................
......hh........
.....hmmd.......
....hmmmmd......
...hmmmmmmd.....
..hmmmmmmmmd....
..hmmmmmmmmd....
..hmwwmmwwmd....
..hmwwmmwwmd....
..hmwwmmwwmd....
..hddddddddd....
................
................
................
................
................
"""

PAL = {
    "h": (196, 202, 210), "m": (150, 158, 170), "d": (96, 104, 118),
    "w": (214, 170, 112), "o": (140, 96, 56),
    "r": (226, 70, 60), "R": (150, 30, 30),
}


K = "screen.foundry_settlements."
# The hut page's new lines (src/core/screens.rs): Repair, Remove and the builder's building mode.
SCREEN = {
    "en_us": {
        K + "builder_mode": "Building mode",
        K + "builder_mode_now": "Now: %s",
        K + "builder_mode_auto": "Automatic",
        K + "builder_mode_manual": "Manual",
        K + "builder_mode_auto_lore": "Automatic: solid blocks first, then attached blocks, then decoration",
        K + "builder_mode_manual_lore": "Manual: the blocks in the order the building was saved",
        K + "hut_busy": "It already has an open order",
        K + "hut_repair": "Repair",
        K + "hut_repair_lore": "Puts back the blocks that differ from the building; nothing is cleared",
        K + "hut_remove": "Remove",
        K + "hut_remove_lore": "Takes the building down; half its materials come back",
        K + "hut_remove_again": "Click again to take the building down (workers are let go)",
    },
    "de_de": {
        K + "builder_mode": "Baumodus",
        K + "builder_mode_now": "Jetzt: %s",
        K + "builder_mode_auto": "Automatisch",
        K + "builder_mode_manual": "Manuell",
        K + "builder_mode_auto_lore": "Automatisch: erst feste Blöcke, dann angehängte, dann Dekoration",
        K + "builder_mode_manual_lore": "Manuell: die Blöcke in der Reihenfolge, in der das Gebäude gespeichert wurde",
        K + "hut_busy": "Es hat schon einen offenen Auftrag",
        K + "hut_repair": "Reparieren",
        K + "hut_repair_lore": "Setzt Blöcke zurück, die vom Gebäude abweichen; nichts wird abgerissen",
        K + "hut_remove": "Abreißen",
        K + "hut_remove_lore": "Reißt das Gebäude ab; die Hälfte der Materialien kommt zurück",
        K + "hut_remove_again": "Nochmal klicken, um das Gebäude abzureißen (Arbeiter werden entlassen)",
    },
}


def grid(text):
    rows = [r for r in text.strip("\n").split("\n")]
    assert len(rows) == 16 and all(len(r) == 16 for r in rows), "16x16 grid"
    return rows


def draw(rows, overlay=None):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y, r in enumerate(rows):
        for x, c in enumerate(r):
            if c != ".":
                px[x, y] = PAL[c] + (255,)
    if overlay:
        for (x, y), c in overlay.items():
            px[x, y] = PAL[c] + (255,)
    out = img.copy()
    op = out.load()
    for y in range(16):
        for x in range(16):
            if px[x, y][3] == 0 and any(
                0 <= x + dx < 16 and 0 <= y + dy < 16 and px[x + dx, y + dy][3] == 255
                for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))
            ):
                op[x, y] = (44, 40, 48, 255)
    return out


def cross():
    """A red X over the lower right of the hut (2 px thick)."""
    pts = {}
    for i in range(6):
        for x, y in ((9 + i, 8 + i), (10 + i, 8 + i), (14 - i, 8 + i), (15 - i, 8 + i)):
            pts[(x, y)] = "r"
    return pts


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf8", newline=NL) as f:
        f.write(text)


def main():
    icons = {"hut_repair": draw(grid(REPAIR)), "hut_remove": draw(grid(REMOVE), cross())}
    for key, img in icons.items():
        img.save(os.path.join(ROOT, "assets", NS, "textures", "item", key + ".png"))
        write(os.path.join(ROOT, "assets", NS, "models", "item", key + ".json"),
              json.dumps({"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{key}"}}, indent=2) + "\n")
        write(os.path.join(ROOT, "assets", NS, "items", key + ".json"),
              json.dumps({"model": {"type": "minecraft:model", "model": f"{NS}:item/{key}"}}, indent=2) + "\n")
        write(os.path.join(ROOT, "data", NS, "sunrise", "item", key + ".json"),
              json.dumps({"template": "minecraft:paper", "max_stack_size": 1}, indent=2) + "\n")
    names = {
        "en_us": {"item.foundry_settlements.hut_repair": "Repair", "item.foundry_settlements.hut_remove": "Remove", **SCREEN["en_us"]},
        "de_de": {"item.foundry_settlements.hut_repair": "Reparieren", "item.foundry_settlements.hut_remove": "Abreißen", **SCREEN["de_de"]},
    }
    for lang, add in names.items():
        add_lang(lang, add)


def add_lang(lang, add):
    path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
    with open(path, encoding="utf8") as f:
        d = json.load(f)
    d.update(add)  # existing keys keep their place, new ones go to the end
    with open(path, "w", encoding="utf8", newline=NL) as f:
        f.write(json.dumps(d, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
