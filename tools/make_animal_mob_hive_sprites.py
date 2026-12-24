"""Draw the volatile oil, guano and hive jelly icons, one letter a pixel."""
from pathlib import Path

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets/foundry_settlements/textures/item"

ART = {
    "volatile_oil": (
        (
            "................",
            "...kkkkk........",
            "..kggGGsk...kk..",
            "..kg...Gk..kgGk.",
            "..kkkkkkkkkgGk..",
            ".kgggggGGkGkk...",
            ".kgGGGGGGskk....",
            ".kgsGGGGssk.....",
            ".kgGsGGsGsk..a..",
            ".kgGGssGGsk.aAa.",
            ".kgGGssGGsk.aAHa",
            ".kgGsGGsGsk.aAAa",
            ".kgsGGGGssk..aa.",
            ".kGssssssSk.....",
            "..kkkkkkkk......",
            "................",
        ),
        {
            "k": (41, 45, 27),
            "S": (67, 74, 34),
            "s": (86, 94, 42),
            "G": (117, 126, 55),
            "g": (159, 166, 81),
            "a": (112, 58, 22),
            "A": (214, 131, 34),
            "H": (255, 212, 112),
        },
    ),
    "guano": (
        (
            "................",
            "................",
            "................",
            "......kkkk......",
            ".....kwwhMk.....",
            "....kwhMMmSk....",
            "....khMMmmSk....",
            "...kkMmmSSkkk...",
            "..khhkkkkkhwwk..",
            ".kwwhMMSkhwhMSk.",
            ".kwhMMmSkhMMmSk.",
            ".khMMmmSkMMmmSk.",
            ".kMmmSSSkmmSSSk.",
            "..kkkkkkkkkkkk..",
            "................",
            "................",
        ),
        {
            "k": (46, 31, 25),
            "S": (79, 48, 32),
            "m": (101, 61, 42),
            "M": (127, 80, 57),
            "h": (157, 116, 88),
            "w": (212, 198, 170),
        },
    ),
    "hive_jelly": (
        (
            "................",
            "................",
            "......kkkk......",
            "....kkGggGkk....",
            "...kGHhhGGGk....",
            "..kGHhhGGGssk...",
            ".kGhhGGGGGssk...",
            ".kGGGGGGGsssk...",
            ".kGGGGGggsssk...",
            "..kGGgggsssk....",
            "..kgGGGssssk....",
            ".kGGGGssssssk...",
            ".kGGssskssssk...",
            "..kkkkk.kkkkk...",
            "................",
            "................",
        ),
        {
            "k": (103, 54, 21),
            "s": (166, 83, 20),
            "G": (211, 111, 25),
            "g": (230, 139, 38),
            "h": (248, 184, 62),
            "H": (255, 223, 129),
        },
    ),
}


def draw(key):
    rows, palette = ART[key]
    image = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        if len(row) != 16:
            raise ValueError(f"{key} row {y} is not 16 pixels")
        for x, pixel in enumerate(row):
            if pixel != ".":
                image.putpixel((x, y), (*palette[pixel], 255))
    return image


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for key in ART:
        draw(key).save(OUT / f"{key}.png")
    print(f"Wrote {len(ART)} 16x16 sprites")


if __name__ == "__main__":
    main()
