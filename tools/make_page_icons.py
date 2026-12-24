"""Draw the mob page icons (#388): the Animals tab's paw and the two golems of the Golems page, one letter a pixel."""
import json
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
ASSETS = ROOT / "assets" / NS

# The window icons' own ink and halo tones.
INK, SOFT, HALO = (96, 68, 41), (131, 105, 73), (158, 131, 95)
PAW = (
    "....................",
    "....................",
    "......##....##......",
    ".....####..####.....",
    ".....####..####.....",
    ".....####..####.....",
    "..##..##....##..##..",
    ".####..........####.",
    ".####...####...####.",
    ".####..######..####.",
    "..##..########..##..",
    ".....##########.....",
    "....############....",
    "....############....",
    "....############....",
    "....#####..#####....",
    ".....###....###.....",
    "....................",
    "....................",
    "....................",
)

GOLEMS = {
    "page_iron_golem": (
        (
            "................",
            "....kkkkkkkk....",
            "....khhhhlmk....",
            "....klllllmk....",
            "....kddddddk....",
            "....krrnnrrk....",
            "....kllnnmmk....",
            "....klmNNmsk....",
            "....kssNNssk....",
            ".kkkkkkkkkkkkkk.",
            "khhlmssssmmvmssk",
            "khllmmmmmmmvvmsk",
            "kllkvmmmmmmmkmsk",
            "klmkvvmmmmmskssk",
            "klmkmmmmsssskssk",
            "kkkkkkkkkkkkkkkk",
        ),
        {"k": (62, 58, 54), "d": (104, 97, 90), "s": (134, 126, 117), "m": (170, 161, 150), "l": (202, 194, 182), "h": (228, 222, 211),
         "r": (150, 34, 26), "n": (186, 150, 122), "N": (146, 110, 84), "v": (90, 122, 54)},
    ),
    "page_snow_golem": (
        (
            ".......gg.......",
            "....kkkkkkkk....",
            "...khooOooOsk...",
            "...koooOooOsk...",
            "...koeeOoeesk...",
            "...koeeOoeesk...",
            "...koooOooOsk...",
            "...koeOeeOesk...",
            "....kkkkkkkk....",
            "b..pwwwwwwip..b.",
            ".bbpwwwwwwipbb..",
            "..pwwwwcwwwiip..",
            "..pwwwwwwwwiip..",
            "..pwwwwcwwwiip..",
            "..pwwiiiiiiiip..",
            "...pppppppppp...",
        ),
        {"k": (92, 48, 14), "s": (176, 92, 24), "O": (196, 108, 30), "o": (222, 134, 40), "h": (244, 172, 78), "e": (48, 28, 14), "g": (90, 122, 54),
         "p": (104, 126, 142), "i": (178, 200, 212), "w": (238, 246, 248), "c": (58, 62, 68), "b": (106, 78, 52)},
    ),
}


def grid(rows, palette):
    image = Image.new("RGBA", (len(rows[0]), len(rows)))
    for y, row in enumerate(rows):
        assert len(row) == image.width, (y, row)
        for x, key in enumerate(row):
            if key != ".":
                image.putpixel((x, y), (*palette[key], 255))
    return image


def paw():
    """The paw in ink, lit on its upper left, with the soft halo the other window icons have."""
    size = len(PAW)
    solid = {(x, y) for y in range(size) for x in range(size) if PAW[y][x] == "#"}
    image = Image.new("RGBA", (size, size))
    for x, y in solid:
        for near in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
            if near not in solid:
                image.putpixel(near, (*HALO, 255))
    for x, y in solid:
        lit = (x - 1, y) not in solid and (x, y - 1) not in solid
        image.putpixel((x, y), (*(SOFT if lit else INK), 255))
    return image


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\n")


def main():
    paw().save(ASSETS / "textures/gui/window/animals.png")
    for name, (rows, palette) in GOLEMS.items():
        grid(rows, palette).save(ASSETS / "textures/item" / f"{name}.png")
        write_json(ASSETS / "models/item" / f"{name}.json", {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{name}"}})
        write_json(ASSETS / "items" / f"{name}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{name}"}})
    print("Wrote the paw and the two golem icons")


if __name__ == "__main__":
    main()
