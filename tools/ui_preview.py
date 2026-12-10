"""Draws the Foundry windows from the same textures and draw commands the game runs.

    python tools/ui_preview.py [out-dir] [commands-file-pattern]

`tools/ui_preview_cmds_b.json` (hut.png, body.png and their other tabs) comes from `dump_the_paper_windows`,
`tools/ui_preview_cmds_work.json` from `dump_the_work_window_for_the_preview`.
`tools/ui_preview_cmds.json` is what `core::ui::compose` returns for the sample windows (the unit test
`dump_the_windows_for_the_preview` writes it: `FOUNDRY_UI_DUMP=1 cargo test --lib dump_the_windows`). This script
executes those commands exactly like `engine/window.rs` executes them on the game's draw context: sprites from
assets/foundry_settlements/textures/gui/window/, filled rectangles, text, and the tooltip box. No layout lives here.
"""
import glob
import json
import os
import sys

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
MOD = os.path.dirname(HERE)
TEX = os.path.join(MOD, "assets/foundry_settlements/textures/gui/window")
OUT = sys.argv[1] if len(sys.argv) > 1 else "target/ui-preview"
SCALE = 3
# Folders holding a prepared game's assets/ (for vanilla item icons), if any: `VANILLA_ASSETS=dir;dir`.
VANILLA = [v for v in os.environ.get("VANILLA_ASSETS", "").split(";") if v]
MARGIN = 14  # screen around the window, in GUI pixels
FONTS = ["C:/Windows/Fonts/consola.ttf", "C:/Windows/Fonts/lucon.ttf", "C:/Windows/Fonts/cour.ttf", "DejaVuSansMono.ttf"]


def font(px):
    for f in FONTS:
        try:
            return ImageFont.truetype(f, px)
        except OSError:
            continue
    return ImageFont.load_default()


def argb(v, shade=False):
    a = (v >> 24) & 0xFF
    r, g, b = (v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF
    if shade:
        r, g, b = r // 4, g // 4, b // 4
    return (r, g, b, a)


def item_texture(name):
    namespace, _, path = name.partition(":")
    roots = [os.path.join(MOD, "assets", namespace, "textures")] + [os.path.join(v, "assets", namespace, "textures") for v in VANILLA]
    for root in roots:
        for folder, file in (("item", path), ("block", path), ("item", path + "_00"), ("block", path + "_front"), ("block", path + "_side")):
            candidate = os.path.join(root, folder, file + ".png")
            if os.path.exists(candidate):
                return candidate
    return None


def draw_window(win, font_px):
    w, h = win["size"]
    img = Image.new("RGBA", (int((w + 2 * MARGIN) * SCALE), int((h + 2 * MARGIN) * SCALE)), (38, 36, 40, 255))
    # A faint grid so the transparent corners of the sprites read as the world behind the window.
    d = ImageDraw.Draw(img)
    for gx in range(0, img.width, 16 * SCALE):
        d.line([(gx, 0), (gx, img.height)], fill=(44, 42, 47, 255))
    for gy in range(0, img.height, 16 * SCALE):
        d.line([(0, gy), (img.width, gy)], fill=(44, 42, 47, 255))
    ox = oy = MARGIN * SCALE
    f = font(font_px)
    tips = []

    def paste(tex, dst):
        x, y, tw, th = dst
        path = os.path.join(MOD, "assets/foundry_settlements/textures/gui", tex + ".png") if tex == "build_deconstruct" else os.path.join(TEX, tex + ".png")
        sprite = Image.open(path).convert("RGBA")
        sprite = sprite.resize((max(1, round(tw * SCALE)), max(1, round(th * SCALE))), Image.NEAREST)
        img.alpha_composite(sprite, (round(ox + x * SCALE), round(oy + y * SCALE)))

    def overlay(rect, colour):
        x, y, rw, rh = rect
        box = (round(ox + x * SCALE), round(oy + y * SCALE), round(ox + (x + rw) * SCALE), round(oy + (y + rh) * SCALE))
        layer = Image.new("RGBA", (max(1, box[2] - box[0]), max(1, box[3] - box[1])), colour)
        img.alpha_composite(layer, (box[0], box[1]))

    def slanted(text, end, colour):
        side = 2 * (int(d.textlength(text, font=f)) + 8 * SCALE)
        layer = Image.new("RGBA", (side, side), (0, 0, 0, 0))
        ImageDraw.Draw(layer).text((side / 2, side / 2), text, font=f, fill=argb(colour), anchor="rm")
        layer = layer.rotate(-45, resample=Image.BICUBIC)
        img.paste(layer, (round(ox + end[0] * SCALE - side / 2), round(oy + end[1] * SCALE - side / 2)), layer)

    def item(name, at, size):
        # The game draws the item's model; here the texture of that name (the mod's, or a prepared
        # vanilla one), else a lettered tile.
        x, y = at
        box = (round(ox + x * SCALE), round(oy + y * SCALE))
        px = round(size * SCALE)
        path = item_texture(name)
        if path:
            sprite = Image.open(path).convert("RGBA")
            sprite = sprite.crop((0, 0, sprite.width, sprite.width)).resize((px, px), Image.NEAREST)
            img.alpha_composite(sprite, box)
        else:
            d.rectangle([box[0] + SCALE, box[1] + SCALE, box[0] + px - SCALE, box[1] + px - SCALE], fill=(150, 125, 90, 255), outline=(60, 45, 25, 255), width=SCALE)
            d.text((box[0] + px / 2, box[1] + px / 2), name.split(":")[-1][:2], font=f, fill=(255, 255, 255, 255), anchor="mm")

    for c in win["cmds"]:
        op = c["op"]
        if op == "sprite":
            paste(c["tex"], c["dst"])
        elif op == "fill":
            overlay(c["rect"], argb(c["argb"]))
        elif op == "text":
            x, y = c["at"]
            px, py = ox + x * SCALE, oy + (y + 7) * SCALE  # the game font: top of the line at y, baseline 7 px below
            if c.get("shadow"):
                d.text((px + SCALE, py + SCALE), c["text"], font=f, fill=argb(c["argb"], True), anchor="ls")
            d.text((px, py), c["text"], font=f, fill=argb(c["argb"]), anchor="ls")
        elif op == "slanted":
            slanted(c["text"], c["end"], c["argb"])
        elif op == "item":
            item(c["item"], c["at"], c["size"])
        elif op == "tooltip":
            tips.append(c["lines"])
    for lines in tips:
        px, py = win["pointer"]
        bw = max(len(l) for l in lines) * 6 + 8
        bh = len(lines) * 10 + 6
        x = min(px + 8, w - bw)
        y = min(py - 6, h - bh)
        overlay([x, y, bw, bh], (16, 0, 16, 235))
        d.rectangle([ox + x * SCALE, oy + y * SCALE, ox + (x + bw) * SCALE, oy + (y + bh) * SCALE], outline=(80, 0, 160, 255), width=SCALE)
        for i, line in enumerate(lines):
            d.text((ox + (x + 4) * SCALE, oy + (y + 3 + i * 10 + 7) * SCALE), line, font=f, fill=(255, 255, 255, 255), anchor="ls")
    return img.convert("RGB")


def main():
    os.makedirs(OUT, exist_ok=True)
    # One file per lane of windows: ui_preview_cmds.json (town hall, prison, arrest) and ui_preview_cmds_*.json
    # (the work orders, requests, rooms and research windows are in ..._c.json).
    pattern = sys.argv[2] if len(sys.argv) > 2 else "ui_preview_cmds*.json"
    for source in sorted(glob.glob(os.path.join(HERE, pattern))):
        data = json.load(open(source, encoding="utf-8"))
        # The game font is about 6 px a character; Consolas advances 0.55 em.
        font_px = round(data.get("font_px", 6.0) * SCALE / 0.55)
        for win in data["windows"]:
            path = os.path.join(OUT, win["name"] + ".png")
            draw_window(win, font_px).save(path)
            print(path)


main()
