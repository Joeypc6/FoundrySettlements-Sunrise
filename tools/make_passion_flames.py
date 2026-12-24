"""Flame icons for the skill passions (#510): one flame for interested, two for burning, and a tiny one
for the Work grid's cells."""
import os

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WINDOW = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "gui", "window")
SHEET = os.path.join(ROOT, "docs", "art", "passion-flames-510.png")
COLOURS = {"o": (122, 32, 14, 255), "r": (240, 106, 22, 255), "y": (255, 190, 48, 255), "w": (255, 240, 176, 255)}

FLAME = ["...o...",
         "..oro..",
         "..oro.o",
         ".orroro",
         ".orrrro",
         "orryrro",
         "orywyro",
         ".oywyo.",
         "..ooo.."]
BEHIND = ["..o..",
          ".oro.",
          ".orro",
          "orrro",
          "oryro",
          "oywyo",
          ".ooo."]
TINY = ["..o.",
        ".oo.",
        ".oro",
        "orro",
        "oyyo",
        ".oo."]


def draw(rows):
    image = Image.new("RGBA", (len(rows[0]), len(rows)), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        for x, key in enumerate(row):
            if key != ".":
                image.putpixel((x, y), COLOURS[key])
    return image


def main():
    one = draw(FLAME)
    two = Image.new("RGBA", (11, 9), (0, 0, 0, 0))
    two.alpha_composite(draw(BEHIND), (0, 2))
    two.alpha_composite(one, (4, 0))
    icons = {"flame": one, "flame_burning": two, "flame_small": draw(TINY)}
    for name, image in icons.items():
        image.save(os.path.join(WINDOW, name + ".png"), optimize=True)
    # Beside two of the window's own icons, on the paper colour.
    peers = [Image.open(os.path.join(WINDOW, n + ".png")).convert("RGBA") for n in ("happy_icon", "icon_check")]
    sheet = Image.new("RGBA", (560, 176), (222, 205, 165, 255))
    text = ImageDraw.Draw(sheet)
    x = 16
    for label, image in [*icons.items(), ("happy_icon", peers[0]), ("icon_check", peers[1])]:
        big = image.resize((image.width * 8, image.height * 8), Image.NEAREST)
        sheet.alpha_composite(big, (x, 16))
        text.text((x, 152), label, fill=(30, 30, 30, 255))
        x += max(big.width, 72) + 16
    os.makedirs(os.path.dirname(SHEET), exist_ok=True)
    sheet.crop((0, 0, x, 176)).save(SHEET, optimize=True)


if __name__ == "__main__":
    main()
