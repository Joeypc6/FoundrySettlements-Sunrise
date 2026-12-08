"""Copy the MineColonies GUI textures the Foundry windows draw into the mod's assets.

    python tools/import_window_ui.py [path-to-minecolonies-src]

The list is `TEXTURES` in src/core/ui/layout.rs (name -> size); the unit test
`every_drawn_texture_exists_on_disk` checks that each file is here at that size.
Source: MineColonies (GPL-3.0) at commit b7c26b766b914ee4bd94093e3c5f6b69732153ac.
"""
import os
import re
import shutil
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
MOD = os.path.dirname(HERE)
SRC = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("MINECOLONIES_SRC", "../minecolonies")
GUI = os.path.join(SRC, "src/main/resources/assets/minecolonies/textures/gui")
OUT = os.path.join(MOD, "assets/foundry_settlements/textures/gui/window")


def table():
    text = open(os.path.join(MOD, "src/core/ui/layout.rs"), encoding="utf-8").read()
    body = text.split("pub const TEXTURES", 1)[1].split("];", 1)[0]
    return [(m.group(1), float(m.group(2)), float(m.group(3))) for m in re.finditer(r'\("([a-z0-9_]+)", \[([\d.]+), ([\d.]+)\]\)', body)]


def find(name):
    for sub in ("", "builderhut", "modules", "research"):
        p = os.path.join(GUI, sub, name + ".png")
        if os.path.exists(p):
            return p
    raise SystemExit(f"{name}.png not found under {GUI}")


SEALS = ("home", "citizens", "permissions", "work_orders", "information", "actions")
HAMMER = ("..#####..", "#########", "##.###.##", "...###...", "...###...", "...###...", "...###...")


def work_seal():
    """red_wax_work.png: the six seals' blank wax (their per-pixel median) with a hammer on it."""
    from PIL import Image

    seals = [Image.open(os.path.join(OUT, f"red_wax_{n}.png")).convert("RGBA") for n in SEALS]
    out = Image.new("RGBA", seals[0].size)
    for y in range(out.height):
        for x in range(out.width):
            pixels = sorted((s.getpixel((x, y)) for s in seals), key=lambda p: p[0])
            out.putpixel((x, y), pixels[len(pixels) // 2])
    cells = {(x, y) for y, row in enumerate(HAMMER) for x, c in enumerate(row) if c == "#"}
    for x, y in cells:
        out.putpixel((4 + x, 4 + y), (72, 5, 5, 255))
    for x, y in cells:
        if (x, y + 1) not in cells:
            out.putpixel((4 + x, 5 + y), (196, 30, 30, 255))
    out.save(os.path.join(OUT, "red_wax_work.png"), optimize=True)


def main():
    os.makedirs(OUT, exist_ok=True)
    for name, w, h in table():
        if name == "red_wax_work":
            continue
        src = find(name)
        with open(src, "rb") as f:
            head = f.read(24)
        pw, ph = struct.unpack(">II", head[16:24])
        if (pw, ph) != (int(w), int(h)):
            raise SystemExit(f"{name}: file is {pw}x{ph}, layout.rs says {int(w)}x{int(h)}")
        shutil.copyfile(src, os.path.join(OUT, name + ".png"))
        print("copied", name)
    work_seal()


main()
