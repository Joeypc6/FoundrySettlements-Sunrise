"""Draw the healing herb textures at 16x16.

Run with python tools/make_healing_herb_art.py.

The shapes were redrawn from art/imagegen/healing-herb.png, generated with the
built-in ImageGen tool (zero Higgsfield credits).
"""
from pathlib import Path

from PIL import Image

TEXTURES = Path(__file__).resolve().parents[1] / "assets" / "foundry_settlements" / "textures"

# Greens from the existing corn, soybean, and strawberry textures.
CROP_PALETTE = {
    "o": (32, 82, 40),
    "s": (52, 128, 62),
    "g": (74, 152, 58),
    "l": (96, 178, 82),
    "h": (118, 192, 86),
    "b": (137, 121, 164),
    "c": (202, 192, 218),
    "p": (245, 222, 114),
    "w": (245, 239, 250),
}
SEED_PALETTE = {
    "o": (66, 44, 27),
    "s": (108, 69, 36),
    "g": (151, 103, 52),
    "l": (190, 140, 75),
    "h": (227, 182, 108),
}

STAGES = (
    (
        "......oo..",
        ".oo..olgo.",
        "olgo.osoo.",
        ".oogsoo...",
        "....os....",
    ),
    (
        ".....ooo.....",
        "....olgg.....",
        ".....ogso....",
        ".ooo..oso.oo.",
        "olhlo.osoolgo",
        "ogggosgolgggo",
        ".ooosggssooo.",
        "..olgggggso..",
        "...oooosoo...",
        "......oso....",
    ),
    (
        ".........bbb...",
        "........bwcco..",
        ".....oo..bbo...",
        "....ohlo.oso...",
        "...olgo..oso...",
        ".ooosoo.ooso...",
        "ollggso.osooo..",
        ".ooogsoosolgoo.",
        "...oogsglggso..",
        "..ollgggssooo..",
        ".olgsoosggso...",
        "..ooo..osoo....",
        ".......oso.....",
    ),
    (
        "....bbb.........",
        "...bwwwbb.......",
        "..bwwpwcob.bbb..",
        "...bcccbo.bwwwb.",
        "....bbo..bwwpcob",
        "..oooso...bccb..",
        ".ollooso.ooso...",
        "olggsoosolllgoo.",
        ".oooggssoggggsgo",
        "...oogggggsoooo.",
        "..ollgsssooo....",
        ".olggsosgllgo...",
        "olgsoo.osggggo..",
        ".ooo...ossooo...",
        ".......oso......",
        ".......oso......",
    ),
)
SEEDS = (
    ".......oo.....",
    "......ohso....",
    ".....ohlso....",
    ".....olso.....",
    "......oo......",
    "..............",
    "..oo......oo..",
    ".ohso....olho.",
    ".olgo...ohlgso",
    "..olso..ogsso.",
    "...oo....ooo..",
)


def draw(rows, palette, bottom):
    sprite = Image.new("RGBA", (16, 16))
    left = (16 - len(rows[0])) // 2
    top = bottom - len(rows)
    for y, row in enumerate(rows, top):
        if len(row) != len(rows[0]):
            raise ValueError(f"Unexpected row width at y={y}")
        for x, shade in enumerate(row, left):
            if shade != ".":
                sprite.putpixel((x, y), (*palette[shade], 255))
    return sprite


if __name__ == "__main__":
    for stage, rows in enumerate(STAGES):
        draw(rows, CROP_PALETTE, 16).save(TEXTURES / "block" / f"healing_herb_stage{stage}.png")
    draw(SEEDS, SEED_PALETTE, 14).save(TEXTURES / "item" / "healing_herb_seeds.png")
