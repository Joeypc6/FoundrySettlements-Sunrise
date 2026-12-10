"""Redraw the oil, guano, and hive jelly icons from the ImageGen shape atlas."""
from pathlib import Path

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets/foundry_settlements/textures/item"
SHEET = Path("Z:/AE2Converter-build/tmp/art-sheets/animals-mobs-hive-sprites.png")
PROMPT = "Original 16x16-style low-resolution pixel art shape reference atlas, precisely 2 columns by 2 rows on a transparent RGBA square canvas. Center each sprite in its quarter with generous transparent gutters and no text or borders. Upper left: dented olive green jerry can with stamped panels and a stubby angled spout, with a small amber oil droplet positioned by the spout. Upper right: small brown pile of three uneven, rounded bat guano clumps, matte, with distinctly shaded lobes. Lower left: glossy amber hive jelly glob, one draped round mass with a broad upper-left honey glint, no detached specks. Lower right empty. Use 5 to 10 flat intentional colors per icon, contiguous areas of color, dark one-pixel outline in the material's own hue, upper-left highlight and lower-right shadow. No speckling, noise, gradients, antialiasing, ground, or shadows off the sprite. These are small original voxel colony survival inventory icons. Redraw native 16x16 with flat intentional palette, closed outlines, upper-left light and no speckling."
GENERATOR = "Built-in ImageGen shape reference; Higgsfield credits used: 0."

ART = {
    "volatile_oil": (
        (
            "................",
            "...kkkkk..kkk...",
            "..kggGGkkkggk...",
            "..kg...kkgkk....",
            "..kggGGkgk...a..",
            ".kggGGGGGk..aAa.",
            ".kgGssGGsk..aaa.",
            ".kgGssGGsk......",
            "..kgGGGGGsk.....",
            "..kgGGGGGsk.....",
            ".kgGGsssGsk.....",
            ".kgGGGssGsk.....",
            ".kGGGGGGssk.....",
            "..kkkkkkkk......",
            "................",
            "................",
        ),
        {
            "k": (49, 53, 32),
            "s": (86, 94, 42),
            "G": (117, 126, 55),
            "g": (159, 166, 81),
            "a": (131, 71, 27),
            "A": (240, 171, 52),
        },
    ),
    "guano": (
        (
            "................",
            "................",
            "......kkkk......",
            ".....khMMSk.....",
            "....khMMmSSk....",
            "....kMMmmSSk....",
            ".....kSSSSk.....",
            "...kkkSkkk.kk...",
            "..khMMk...khMk..",
            ".khMMmSk.khMmSk.",
            ".kMMmSSk.kMmSSk.",
            "..kSSSk...kSSk..",
            "...kkk.....kk...",
            "................",
            "................",
            "................",
        ),
        {
            "k": (58, 38, 30),
            "S": (79, 48, 32),
            "m": (101, 61, 42),
            "M": (127, 80, 57),
            "h": (157, 106, 78),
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
    peers = ["cloth_shirt", "medicine", "corn_seeds", "part_finger", "volatile_oil", "guano", "hive_jelly"]
    canvas = Image.new("RGB", (240, len(peers) * 164), (104, 104, 104))
    from PIL import ImageDraw
    for index, name in enumerate(peers):
        source = draw(name) if name in ART else Image.open(OUT / f"{name}.png").convert("RGBA")
        y = index * 164
        ImageDraw.Draw(canvas).text((8, y + 8), name, fill=(240, 240, 240))
        one = source.resize((16, 16), Image.Resampling.NEAREST)
        enlarged = source.resize((128, 128), Image.Resampling.NEAREST)
        canvas.paste(one, (24, y + 40), one)
        canvas.paste(enlarged, (96, y + 32), enlarged)
    SHEET.parent.mkdir(parents=True, exist_ok=True)
    canvas.save(SHEET)
    print(f"Wrote three 16x16 sprites and {SHEET}")


if __name__ == "__main__":
    main()
