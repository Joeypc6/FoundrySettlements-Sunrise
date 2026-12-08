"""ANIMALS N1: hand-shaded 16x16 textures and block models for feed_trough and feeding_spot.

Usage: python tools/make_feed_blocks.py
"""
import json
import os
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEX_DIR = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "block")
MODEL_DIR = os.path.join(ROOT, "assets", "foundry_settlements", "models", "block")

PALETTE = {
    # Warm rustic oak/spruce wood (highlight, light, base, shade, dark, outline)
    "H": (176, 134, 84),
    "L": (152, 112, 66),
    "W": (128, 92, 52),
    "S": (102, 72, 40),
    "D": (76, 52, 28),
    "O": (48, 32, 18),
    # Dark forged iron straps & nails
    "i": (96, 102, 110),
    "I": (62, 66, 74),
    "K": (38, 40, 46),
    # Golden hay & grain feed (bright highlight, sunlit, base, ochre, shadow, deep)
    "Y": (232, 204, 116),
    "G": (208, 174, 86),
    "g": (182, 148, 66),
    "a": (152, 118, 48),
    "b": (118, 88, 34),
    "e": (86, 62, 24),
    # Scattered seed/wheat accents
    "C": (244, 224, 152),
}

TEXTURES = {
    # Wooden trough exterior: iron-banded horizontal planks with top-left light and plank seams.
    "feed_trough_side": """
        OHHHHHHHHHHHHHHO
        OLiLLLLLLLLLLiLO
        OIIWWWWWWWWWWIIO
        OKISSSSSSSSSSIKO
        ODDDDDDDDDDDDDDO
        OHLLLLLLLLLLLLLO
        OLiWWLLWWWWWWiWO
        OIIWWWWWWSSWWIIO
        OKISSSSSSSSSSIKO
        ODDDDDDDDDDDDDDO
        OLLLLLLLLLLLLLLO
        OLiWWWWLLWWWWiWO
        OIIWWSSWWWWWWIIO
        OKISSSSSSSSSSIKO
        ODDDDDDDDDDDDDDO
        OOOOOOOOOOOOOOOO
    """,
    # Recessed dark wood interior planks.
    "feed_trough_inside": """
        OOOOOOOOOOOOOOOO
        ODDDDDDDDDDDDDDO
        ODSSWWWWWWSSDDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODSSWWSSSSWWSDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODSSWWWWSSSSDDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODSSWWSSSSWWSDDO
        ODSSSSSSSSSSSDDO
        ODDDDDDDDDDDDDDO
        ODDDDDDDDDDDDDDO
        OOOOOOOOOOOOOOOO
    """,
    # Golden hay and grain pile inside the trough.
    "feed_trough_feed": """
        eabbggGGggbbaaae
        abgGYYGggGYGgbba
        bgGYCGgGYYGgagab
        bgGGgGYYgGGgGgab
        agggGGgCYGgGggba
        bgGYYggGGggGYGba
        agGGggGYYgGGgGaa
        bbggGYYgCGGggbba
        abGYYggGGgGYYgba
        agGGgGYYggGGgGaa
        bggGGgCYGgGGggba
        abGYGggGGgGYGgba
        agGGgGYYgGGgGgab
        bggGYGggGYGggbab
        abbggGGGGggbbabe
        eeababbbbababeee
    """,
    # Ground feeding spot: woven straw mat framed by dark wood corner stakes and scattered grain.
    "feeding_spot_top": """
        OHObbbbbbbbbboHO
        HLObGGYYGGYYbOLH
        OObGYgCGGgGYGbOO
        bbGYgGGYYGGgYGbb
        bGYgGYGggGYGgYGb
        bYGgGGgCCgGGgGYb
        bGGGYgGYYGgYGGGb
        bYGgGGgGGgGGgGYb
        bGYgGYgCCgYGgYGb
        bGGGYgGYYGgYGGGb
        bYGgGGgGGgGGgGYb
        bGYgGYGggGYGgYGb
        bbGYgGGYYGGgYGbb
        OObGYgCGGgGYGbOO
        DSObGGYYGGYYbOSD
        ODSObbbbbbbbOSDO
    """,
    # Thin woven straw edge for the feeding spot sides.
    "feeding_spot_side": """
        bbbbbbbbbbbbbbbb
        bGGYYggGGYYggGGb
        bggGGYYggGGYYggb
        aabbggaabbggaabb
        bbbbbbbbbbbbbbbb
        bGGYYggGGYYggGGb
        bggGGYYggGGYYggb
        aabbggaabbggaabb
        bbbbbbbbbbbbbbbb
        bGGYYggGGYYggGGb
        bggGGYYggGGYYggb
        aabbggaabbggaabb
        bbbbbbbbbbbbbbbb
        bGGYYggGGYYggGGb
        bggGGYYggGGYYggb
        eeeeeeeeeeeeeeee
    """,
}


def write_png(name: str, grid: str) -> None:
    rows = [line.strip() for line in grid.strip().splitlines() if line.strip()]
    assert len(rows) == 16, f"{name}: expected 16 rows, got {len(rows)}"
    img = Image.new("RGBA", (16, 16))
    px = img.load()
    for y, row in enumerate(rows):
        assert len(row) == 16, f"{name} row {y}: expected 16 cols, got {len(row)}"
        for x, ch in enumerate(row):
            ch_key = ch if ch in PALETTE else ch.upper()
            r, g, b = PALETTE[ch_key]
            px[x, y] = (r, g, b, 255)
    os.makedirs(TEX_DIR, exist_ok=True)
    img.save(os.path.join(TEX_DIR, f"{name}.png"))


def box(f, t, tex, faces=None):
    all_faces = ("down", "up", "north", "south", "west", "east")
    face_map = {}
    for face in all_faces:
        if faces and face in faces:
            face_map[face] = {"texture": faces[face]}
        else:
            face_map[face] = {"texture": tex}
    return {"from": f, "to": t, "faces": face_map}


def write_models() -> None:
    trough = {
        "parent": "minecraft:block/block",
        "textures": {
            "particle": "foundry_settlements:block/feed_trough_side",
            "side": "foundry_settlements:block/feed_trough_side",
            "inside": "foundry_settlements:block/feed_trough_inside",
            "feed": "foundry_settlements:block/feed_trough_feed",
        },
        "elements": [
            # Four corner legs
            box([1, 0, 2], [3, 2, 4], "#side"),
            box([13, 0, 2], [15, 2, 4], "#side"),
            box([1, 0, 12], [3, 2, 14], "#side"),
            box([13, 0, 12], [15, 2, 14], "#side"),
            # Bottom floor
            box([1, 2, 2], [15, 3, 14], "#side", {"up": "#inside"}),
            # North and south walls
            box([1, 3, 2], [15, 8, 3.5], "#side", {"south": "#inside"}),
            box([1, 3, 12.5], [15, 8, 14], "#side", {"north": "#inside"}),
            # West and east walls
            box([1, 3, 3.5], [2.5, 8, 12.5], "#side", {"east": "#inside"}),
            box([13.5, 3, 3.5], [15, 8, 12.5], "#side", {"west": "#inside"}),
            # Golden hay/grain feed bed inside the trough
            box([2.5, 3, 3.5], [13.5, 6.5, 12.5], "#feed"),
        ],
    }

    spot = {
        "parent": "minecraft:block/block",
        "textures": {
            "particle": "foundry_settlements:block/feeding_spot_top",
            "top": "foundry_settlements:block/feeding_spot_top",
            "side": "foundry_settlements:block/feeding_spot_side",
            "wood": "foundry_settlements:block/feed_trough_side",
        },
        "elements": [
            # Woven straw mat
            box([1, 0, 1], [15, 1, 15], "#side", {"up": "#top", "down": "#top"}),
            # Four wooden corner stakes
            box([0.5, 0, 0.5], [2, 1.5, 2], "#wood"),
            box([14, 0, 0.5], [15.5, 1.5, 2], "#wood"),
            box([0.5, 0, 14], [2, 1.5, 15.5], "#wood"),
            box([14, 0, 14], [15.5, 1.5, 15.5], "#wood"),
        ],
    }

    for name, data in (("feed_trough", trough), ("feeding_spot", spot)):
        path = os.path.join(MODEL_DIR, f"{name}.json")
        with open(path, "w", encoding="utf-8", newline="\r\n") as f:
            json.dump(data, f, indent=2)
            f.write("\n")


def main() -> None:
    for name, grid in TEXTURES.items():
        write_png(name, grid)
    write_models()
    print(f"Wrote {len(TEXTURES)} textures and 2 models for feed_trough / feeding_spot.")


if __name__ == "__main__":
    main()
