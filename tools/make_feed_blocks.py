"""The feed trough, feeding spot and animal sleeping spot (#360): hay and mat textures, models and block shapes."""
import json
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
ASSETS = ROOT / "assets" / NS
FACINGS = ("north", "east", "south", "west")
# Dark to light.
HAY = ((126, 96, 44), (156, 122, 58), (184, 148, 74), (208, 176, 98), (228, 202, 130))
MAT = ((150, 136, 105), (166, 150, 113), (185, 168, 129), (197, 180, 140))
EDGE = ((108, 92, 68), (128, 110, 82), (151, 138, 115))
PAW = ((110, 78, 54), (134, 98, 70))

# Straws as (x, y, length, step down each cell, tone); they tile at the edges.
STRAWS = (
    (0, 1, 6, 0, 3), (8, 0, 5, 1, 1), (3, 3, 5, 0, 4), (11, 4, 6, 0, 3), (1, 5, 4, 1, 1), (6, 6, 6, 0, 3),
    (13, 7, 5, 1, 1), (0, 9, 5, 0, 4), (7, 9, 5, 1, 0), (12, 11, 6, 0, 3), (3, 11, 4, 1, 1), (5, 13, 6, 0, 4),
    (0, 14, 4, 0, 3), (11, 14, 5, 1, 0), (9, 2, 4, 0, 3), (14, 9, 4, 0, 4),
)
PAW_ROWS = {4: "......#..#......", 5: "....#.#..#.#....", 6: "....#......#....", 8: ".......##.......", 9: "......####......", 10: ".....######.....", 11: ".....##..##....."}


def hay():
    image = Image.new("RGB", (16, 16), HAY[2])
    for x, y, length, fall, tone in STRAWS:
        for step in range(length):
            image.putpixel(((x + step) % 16, (y + fall * (step // 2)) % 16), HAY[tone])
    return image


def mat():
    """A plaited straw mat in a sewn cloth edge, marked with a paw."""
    image = Image.new("RGB", (16, 16), EDGE[1])
    for y in range(16):
        for x in range(16):
            rim = min(x, y, 15 - x, 15 - y)
            if rim >= 3:
                plait = (x + (y // 2) * 2) % 4
                image.putpixel((x, y), MAT[1 if plait == 0 else 3 if plait == 2 and y % 2 == 0 else 2])
            elif rim == 2:
                image.putpixel((x, y), EDGE[0] if x == 13 or y == 13 else EDGE[1])
            elif rim == 1 and (x + y) % 3 == 0:
                image.putpixel((x, y), EDGE[2])
            if PAW_ROWS.get(y, "." * 16)[x] == "#":
                image.putpixel((x, y), PAW[0] if y in (6, 11) else PAW[1])
    return image


def box(low, high, side, **faces):
    return {"from": list(low), "to": list(high), "faces": {name: {"texture": faces.get(name, side)} for name in ("north", "south", "east", "west", "up", "down")}}


def trough():
    """A plank trough on four legs, bound with two iron straps and heaped with hay."""
    parts = [box((x, 0, z), (x + 2, 4, z + 2), "#wood") for x in (1.5, 12.5) for z in (2.5, 11.5)]
    parts += [
        box((2, 4, 3), (14, 5, 13), "#wood"),
        box((1, 4, 2), (15, 9, 3), "#wood"), box((1, 4, 13), (15, 9, 14), "#wood"),
        box((1, 4, 3), (2, 9, 13), "#wood"), box((14, 4, 3), (15, 9, 13), "#wood"),
        box((2, 5, 3), (14, 7.5, 13), "#hay"), box((4, 7.5, 5), (12, 8.5, 11), "#hay"),
    ]
    for x in (4, 11):
        parts += [box((x, 3.8, z), (x + 1, 9.2, z + 0.3), "#iron") for z in (1.7, 14)]
        parts += [box((x, 9, z), (x + 1, 9.2, z + 1), "#iron") for z in (2, 13)]
    return parts


def spot():
    """A low plank frame on the ground round a pile of hay."""
    return [
        box((1, 0, 1), (15, 2, 2), "#wood"), box((1, 0, 14), (15, 2, 15), "#wood"),
        box((1, 0, 2), (2, 2, 14), "#wood"), box((14, 0, 2), (15, 2, 14), "#wood"),
        box((2, 0, 2), (14, 1, 14), "#hay"), box((3.5, 1, 3.5), (12.5, 2, 12.5), "#hay"),
        box((5, 2, 4.5), (11, 3, 11), "#hay"), box((6, 3, 6), (9.5, 4, 9.5), "#hay"),
    ]


BLOCKS = {
    "feed_trough": (trough, {"particle": "prison_wood", "wood": "prison_wood", "iron": "prison_iron", "hay": "feeding_hay"}, ((1, 0, 2, 15, 9, 14),)),
    "feeding_spot": (spot, {"particle": "feeding_hay", "wood": "prison_wood", "hay": "feeding_hay"}, ((1, 0, 1, 15, 2, 15), (5, 2, 4.5, 11, 3, 11), (6, 3, 6, 9.5, 4, 9.5))),
    "animal_sleeping_spot": (lambda: [box((1, 0, 1), (15, 1, 15), "#mat")], {"particle": "animal_sleeping_spot", "mat": "animal_sleeping_spot"}, ((1, 0, 1, 15, 1, 15),)),
}


def turned(shape, quarters):
    """The box after `quarters` turns clockwise seen from above, as the blockstates turn the model."""
    for _ in range(quarters):
        x0, y0, z0, x1, y1, z1 = shape
        shape = (16 - z1, y0, x0, 16 - z0, y1, x1)
    return [value / 16 for value in shape]


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\r\n")


def main():
    hay().save(ASSETS / "textures/block/feeding_hay.png")
    mat().save(ASSETS / "textures/block/animal_sleeping_spot.png")
    for name, (build, textures, shapes) in BLOCKS.items():
        write_json(ASSETS / "models/block" / f"{name}.json", {
            "parent": "minecraft:block/block", "textures": {key: f"{NS}:block/{value}" for key, value in textures.items()}, "elements": build()})
        path = ROOT / "data" / NS / "sunrise/block" / f"{name}.json"
        data = json.loads(path.read_text(encoding="utf-8"))
        by_facing = {facing: [turned(shape, quarters) for shape in shapes] for quarters, facing in enumerate(FACINGS)}
        same = all(boxes == by_facing["north"] for boxes in by_facing.values())
        data["shapes"] = {"default": by_facing["north"]} if same else {"properties": ["facing"], "values": by_facing}
        write_json(path, data)
    print(f"Wrote {', '.join(BLOCKS)}")


if __name__ == "__main__":
    main()
