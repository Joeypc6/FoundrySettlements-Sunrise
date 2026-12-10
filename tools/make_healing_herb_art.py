"""Draw the healing herb textures at 16x16.

Run with python tools/make_healing_herb_art.py.

The shapes were redrawn from art/imagegen/healing-herb.png, generated with the
built-in ImageGen tool (zero Higgsfield credits).
"""
from pathlib import Path

from PIL import Image

TEXTURES = Path(__file__).resolve().parents[1] / "assets" / "foundry_settlements" / "textures"

CROP_PALETTE = {
    "o": (36, 54, 34),
    "s": (52, 78, 40),
    "g": (74, 105, 48),
    "l": (105, 133, 58),
    "h": (144, 159, 79),
    "b": (102, 88, 54),
    "c": (156, 142, 90),
    "p": (197, 180, 121),
    "w": (228, 211, 156),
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
        ".....ohlo.",
        ".oo..olgo.",
        "ohlo.osoo.",
        "olgsoooo..",
        ".ooogso...",
        "....oso...",
    ),
    (
        ".....ooo.....",
        "....ohlgo....",
        ".....olso....",
        ".ooo..oso.oo.",
        "ohhlo.osoolgo",
        "olggoosolggso",
        ".ooosggssooo.",
        "..olggssgso..",
        "...oooosoo...",
        "......oso....",
    ),
    (
        ".........bbb...",
        "........bwpco..",
        ".....oo..bco...",
        "....ohlo.oso...",
        "...olgo..oso...",
        ".ooosoo.ooso...",
        "ohlggso.osooo..",
        ".ooosgsooohlgo.",
        "...oogsgllgso..",
        "..ohlgsgssooo..",
        ".olgsoosggso...",
        "..ooo..osoo....",
        ".......oso.....",
    ),
    (
        "....bbb.........",
        "...bwpwbb.......",
        "..bwpwpcob.bbb..",
        "...bpcboo.bpwpb.",
        "....bbo..bwppcob",
        "..oooso...bcco..",
        ".ohlooso.ooso...",
        "olggsoosoolsgoo.",
        ".ooogsgsolhgssgo",
        "...oogssggsoooo.",
        "..ohlgsssooo....",
        ".olggsosgllgo...",
        "olgsoo.osggsgo..",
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
